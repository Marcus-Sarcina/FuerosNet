//! The profiles a node holds and serves (`wire-format.md` §7.11;
//! `infra-client-requirements.md` §6.2): one per (subject, subnet, kind),
//! the latest by publication time, taken only from the subject it names
//! and served to anyone who asks.  Opaque to what the node does with it:
//! bytes a subject signed, never rendered, matched or indexed by alias.

use crate::{Keyhash, Txid};
use rhtn_archive::profile::{FAIL_UNKNOWN, Profile, ProfileReply, ProfileRequest};
use rhtn_crypto::verify::Lookup;
use std::collections::BTreeMap;

/// What one profile is filed under.
pub type Triple = (Keyhash, Txid, u64);

/// The store, kept on disk where it was opened at a directory.
#[derive(Debug, Default, Clone)]
pub struct ProfileStore {
    held: BTreeMap<Triple, Vec<u8>>,
    dir: Option<std::path::PathBuf>,
}

impl ProfileStore {
    /// Hold a profile a subject publishes: it must verify under the
    /// subject it names, and it replaces what is held for its triple only
    /// where it was published later.  The subject it names is the
    /// caller's to check against the session (`submissions`).
    pub fn publish<L: Lookup + ?Sized>(&mut self, ids: &L, bytes: &[u8]) -> Result<Triple, String> {
        let p = Profile::parse(bytes)?;
        if p.verify(ids).is_err() {
            return Err("profile signature fails".into());
        }
        if let Some(ek) = &p.encryption_key {
            let verified = rhtn_crypto::verify::encryption_key(ids, ek)
                .map_err(|_| "profile encryption key signature fails")?;
            if verified.keyhash != p.subject {
                return Err("profile encryption key names another subject".into());
            }
        }
        let triple = (p.subject, p.subnet, p.kind);
        if let Some(held) = self.held.get(&triple)
            && let Ok(h) = Profile::parse(held)
            && h.published_at >= p.published_at
        {
            return Err("not later than the profile held".into());
        }
        if let Some(dir) = &self.dir {
            let d = subject_dir(dir, &p.subject);
            std::fs::create_dir_all(&d)
                .and_then(|_| std::fs::write(d.join(file_name(&p.subnet, p.kind)), bytes))
                .map_err(|e| e.to_string())?;
        }
        self.held.insert(triple, bytes.to_vec());
        Ok(triple)
    }

    /// Cache a `KIND_OWN` display profile fetched from another node for
    /// `expected_subject` (`wire-format.md` §7.11): enforces `KIND_OWN`,
    /// checks the subject matches `expected_subject`, rejects any attached
    /// encryption key, verifies the hybrid signature under `ids`, and keeps
    /// it only if strictly newer than what is already held for that triple.
    pub fn cache_own_profile<L: Lookup + ?Sized>(
        &mut self,
        ids: &L,
        expected_subject: &Keyhash,
        bytes: &[u8],
    ) -> Result<Triple, String> {
        let p = Profile::parse(bytes)?;
        if p.kind != rhtn_archive::profile::KIND_OWN {
            return Err("cached profile must be KIND_OWN".into());
        }
        if p.subject != *expected_subject {
            return Err("profile subject does not match requested member".into());
        }
        if p.encryption_key.is_some() {
            return Err("KIND_OWN display profile must not carry an encryption key".into());
        }
        self.publish(ids, bytes)
    }

    /// Distinct subnet identifiers currently represented in held profiles.
    pub fn subnets(&self) -> Vec<Txid> {
        let mut out: std::collections::BTreeSet<Txid> = std::collections::BTreeSet::new();
        for &(_, subnet, _) in self.held.keys() {
            out.insert(subnet);
        }
        out.into_iter().collect()
    }

    /// The profile held for a triple.
    pub fn get(&self, subject: &Keyhash, subnet: &Txid, kind: u64) -> Option<&Vec<u8>> {
        self.held.get(&(*subject, *subnet, kind))
    }

    /// **Published display alias for `subject`** (`wire-format.md` §7.11):
    /// reads only `KIND_OWN` profiles (never subnet or encryption-key objects),
    /// preferring `preferred_subnet` when held and otherwise taking the most
    /// recently published non-empty alias. Display only, never matched.
    pub fn alias_for(&self, subject: &Keyhash, preferred_subnet: Option<&Txid>) -> Option<String> {
        if let Some(subnet) = preferred_subnet
            && let Some(bytes) = self.get(subject, subnet, rhtn_archive::profile::KIND_OWN)
            && let Ok(p) = Profile::parse(bytes)
            && !p.alias.is_empty()
        {
            return Some(p.alias);
        }
        let mut best: Option<(u64, String)> = None;
        for ((s, _, kind), bytes) in &self.held {
            if s != subject || *kind != rhtn_archive::profile::KIND_OWN {
                continue;
            }
            if let Ok(p) = Profile::parse(bytes)
                && !p.alias.is_empty()
                && best.as_ref().is_none_or(|(ts, _)| p.published_at >= *ts)
            {
                best = Some((p.published_at, p.alias));
            }
        }
        best.map(|(_, alias)| alias)
    }

    /// Answer a fetch: the reply bytes, or nothing where the body is not
    /// a request.  Who asked is not recorded
    /// (`infra-client-requirements.md` §6.2).
    pub fn answer(&self, body: &[u8]) -> Option<Vec<u8>> {
        let r = ProfileRequest::decode(body).ok()?;
        let profile = self.get(&r.subject, &r.subnet, r.kind).cloned();
        Some(
            ProfileReply {
                nonce: r.nonce,
                code: profile.is_none().then_some(FAIL_UNKNOWN),
                profile,
            }
            .encode(),
        )
    }

    /// How many are held.
    pub fn len(&self) -> usize {
        self.held.len()
    }

    /// Whether none are.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Write every profile held under `dir`.
    pub fn save(&self, dir: &std::path::Path) -> std::io::Result<()> {
        for ((subject, subnet, kind), bytes) in &self.held {
            let d = subject_dir(dir, subject);
            std::fs::create_dir_all(&d)?;
            std::fs::write(d.join(file_name(subnet, *kind)), bytes)?;
        }
        Ok(())
    }

    /// The store kept at `dir`: what is there is loaded, and from here on
    /// a profile is written as it is taken.
    pub fn at(dir: &std::path::Path) -> std::io::Result<ProfileStore> {
        let mut s = ProfileStore::load(dir)?;
        s.dir = Some(dir.to_path_buf());
        Ok(s)
    }

    /// A store restored from `dir`.  What no longer parses is skipped.
    pub fn load(dir: &std::path::Path) -> std::io::Result<ProfileStore> {
        let mut s = ProfileStore::default();
        let root = dir.join("profiles");
        let Ok(subjects) = std::fs::read_dir(&root) else {
            return Ok(s);
        };
        for sd in subjects.flatten() {
            let Ok(files) = std::fs::read_dir(sd.path()) else {
                continue;
            };
            for f in files.flatten() {
                let Ok(bytes) = std::fs::read(f.path()) else {
                    continue;
                };
                if let Ok(p) = Profile::parse(&bytes) {
                    s.held.insert((p.subject, p.subnet, p.kind), bytes);
                }
            }
        }
        Ok(s)
    }
}

fn subject_dir(dir: &std::path::Path, subject: &Keyhash) -> std::path::PathBuf {
    dir.join("profiles").join(hex(subject))
}

fn file_name(subnet: &Txid, kind: u64) -> String {
    format!("{}-{kind}", hex(subnet))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
