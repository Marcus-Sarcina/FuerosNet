//! Node-hosted custom emoji and stickers (small WebP ≤ 64 KiB, Request Type 18):
//! stored per node under `<dir>/<shortcode>.webp`, validated on ingest, and
//! served to attached horizon members on demand.

use rhtn_archive::emoji::{EmojiMeta, EmojiReply, EmojiRequest, FAIL_UNKNOWN};
use rhtn_codec::bounds::{EMOJI_IMAGE_BYTES, EMOJI_LIST_ENTRIES, EMOJI_NAME_BYTES};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One validated custom emoji/sticker stored on a node.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    sha256: [u8; 32],
    webp: Vec<u8>,
}

/// Directory-backed store of node-local custom WebP emoji and stickers.
#[derive(Debug, Default, Clone)]
pub struct EmojiStore {
    held: BTreeMap<String, Entry>,
    dir: Option<PathBuf>,
}

/// Validate a shortcode (`[a-z0-9_-]{2..32}`).
pub fn valid_name(name: &str) -> bool {
    let b = name.as_bytes();
    (2..=EMOJI_NAME_BYTES).contains(&b.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// Validate that `bytes` is a non-empty WebP image within [`EMOJI_IMAGE_BYTES`].
pub fn valid_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && bytes.len() <= EMOJI_IMAGE_BYTES
        && &bytes[0..4] == b"RIFF"
        && &bytes[8..12] == b"WEBP"
}

impl EmojiStore {
    /// Load every valid `<name>.webp` under `base/emoji`, creating it on writes.
    pub fn at(base: &Path) -> std::io::Result<Self> {
        let dir = base.join("emoji");
        let mut store = Self {
            held: BTreeMap::new(),
            dir: Some(dir.clone()),
        };
        if !dir.exists() {
            return Ok(store);
        }
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("webp") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !valid_name(stem) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&path)
                && valid_webp(&bytes)
                && store.held.len() < EMOJI_LIST_ENTRIES
            {
                let sha256: [u8; 32] = Sha256::digest(&bytes).into();
                store.held.insert(
                    stem.to_string(),
                    Entry {
                        sha256,
                        webp: bytes,
                    },
                );
            }
        }
        Ok(store)
    }

    /// Add or replace a custom WebP emoji/sticker by shortcode.
    pub fn put(&mut self, name: &str, webp: Vec<u8>) -> Result<EmojiMeta, String> {
        if !valid_name(name) {
            return Err("shortcode must be 2–32 lowercase letters, digits, _ or -".into());
        }
        if !valid_webp(&webp) {
            return Err(format!(
                "image must be a valid WebP of at most {EMOJI_IMAGE_BYTES} bytes"
            ));
        }
        if !self.held.contains_key(name) && self.held.len() >= EMOJI_LIST_ENTRIES {
            return Err(format!(
                "node already hosts the maximum {EMOJI_LIST_ENTRIES} custom emoji"
            ));
        }
        let sha256: [u8; 32] = Sha256::digest(&webp).into();
        let size = webp.len() as u64;
        if let Some(ref dir) = self.dir {
            std::fs::create_dir_all(dir)
                .and_then(|_| std::fs::write(dir.join(format!("{name}.webp")), &webp))
                .map_err(|e| e.to_string())?;
        }
        self.held.insert(name.to_string(), Entry { sha256, webp });
        Ok(EmojiMeta {
            name: name.to_string(),
            sha256,
            size,
        })
    }

    /// Remove a hosted custom emoji/sticker by shortcode.
    pub fn remove(&mut self, name: &str) -> Result<bool, String> {
        if !valid_name(name) {
            return Err("invalid shortcode".into());
        }
        let existed = self.held.remove(name).is_some();
        if existed && let Some(ref dir) = self.dir {
            let p = dir.join(format!("{name}.webp"));
            if p.exists() {
                std::fs::remove_file(p).map_err(|e| e.to_string())?;
            }
        }
        Ok(existed)
    }

    /// Metadata list of all custom emoji/stickers hosted on this node.
    #[must_use]
    pub fn list(&self) -> Vec<EmojiMeta> {
        self.held
            .iter()
            .map(|(name, e)| EmojiMeta {
                name: name.clone(),
                sha256: e.sha256,
                size: e.webp.len() as u64,
            })
            .collect()
    }

    /// Raw WebP bytes for one shortcode.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.held.get(name).map(|e| e.webp.as_slice())
    }

    /// Answer an `EmojiRequest` (Request Type 18).
    #[must_use]
    pub fn answer(&self, body: &[u8]) -> Option<Vec<u8>> {
        let req = EmojiRequest::decode(body).ok()?;
        let reply = match req.name {
            None => EmojiReply {
                nonce: req.nonce,
                list: self.list(),
                webp: None,
                code: None,
            },
            Some(name) => match self.get(&name) {
                Some(bytes) => EmojiReply {
                    nonce: req.nonce,
                    list: Vec::new(),
                    webp: Some(bytes.to_vec()),
                    code: None,
                },
                None => EmojiReply {
                    nonce: req.nonce,
                    list: Vec::new(),
                    webp: None,
                    code: Some(FAIL_UNKNOWN),
                },
            },
        };
        Some(reply.encode())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_webp() -> Vec<u8> {
        let mut b = b"RIFF\x10\x00\x00\x00WEBPVP8 ".to_vec();
        b.extend_from_slice(&[0u8; 8]);
        b
    }

    #[test]
    fn put_list_fetch_and_remove_work() {
        let mut s = EmojiStore::default();
        let meta = s.put("crown", sample_webp()).expect("valid webp");
        assert_eq!(meta.name, "crown");
        assert_eq!(s.list().len(), 1);
        let list_reply = EmojiReply::decode(
            &s.answer(
                &EmojiRequest {
                    nonce: [1; 16],
                    name: None,
                }
                .encode(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(list_reply.list, vec![meta]);
        let fetch_reply = EmojiReply::decode(
            &s.answer(
                &EmojiRequest {
                    nonce: [2; 16],
                    name: Some("crown".into()),
                }
                .encode(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(fetch_reply.webp, Some(sample_webp()));
        assert!(s.remove("crown").unwrap());
        assert!(s.list().is_empty());
    }
}
