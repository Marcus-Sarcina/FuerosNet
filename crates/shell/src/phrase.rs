//! **An identity as words, and the words back as an identity**
//! (`light-client-requirements.md` §9): shared across Android, Desktop, and
//! any future shell so BIP-39 phrase validation and HKDF-SHA256 seed
//! derivation live in one place.
//!
//! **The phrase is BIP-39's shape**: 32 bytes of entropy, an 8-bit checksum
//! from its SHA-256, and 24 eleven-bit words from the standard 2048-word
//! English list. The two 32-byte kernel seeds (64 bytes total) derive from
//! that 32-byte master via RFC 5869 HKDF-SHA256 with empty salt and info
//! `fueros identity seeds v1`.

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Words in a recovery phrase.
pub const WORDS: usize = 24;
/// Bytes of entropy encoded by a phrase.
pub const ENTROPY_BYTES: usize = 32;
/// Length of the BIP-39 English wordlist.
pub const LIST_LEN: usize = 2048;
/// Bytes of derived kernel seeds (Ed25519 || ML-DSA-65).
pub const SEED_BYTES: usize = 64;
/// Maximum byte length of a default alias (`wire-format.md` §7.11).
pub const ALIAS_BYTES: usize = 64;

/// Fixed HKDF info label for kernel seed derivation; changing it derives a
/// different identity from the same phrase.
const SEEDS_INFO: &[u8] = b"fueros identity seeds v1";

/// The standard BIP-39 English wordlist (2048 sorted words).
const WORDLIST: &str = include_str!("../../mobile/android/app/src/main/assets/bip39/english.txt");

fn wordlist() -> Vec<&'static str> {
    WORDLIST
        .lines()
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Pure RFC 2104 HMAC-SHA256 over `sha2`, zeroizing key pads on drop.
fn hmac_sha256(key: &[u8], data: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut k_block = Zeroizing::new([0u8; 64]);
    if key.len() > 64 {
        let h = Sha256::digest(key);
        k_block[..32].copy_from_slice(&h);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = Zeroizing::new([0x36u8; 64]);
    let mut opad = Zeroizing::new([0x5cu8; 64]);
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(*ipad);
    inner.update(data);
    let inner_digest = Zeroizing::new(inner.finalize());

    let mut outer = Sha256::new();
    outer.update(*opad);
    outer.update(*inner_digest);
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&outer.finalize());
    out
}

/// Derive the 64-byte kernel seed pair from a 32-byte master via RFC 5869
/// HKDF-SHA256 (empty salt, info [`SEEDS_INFO`]).
pub fn derive_seeds(master: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    if master.len() != ENTROPY_BYTES {
        return Err(format!("a master is {ENTROPY_BYTES} bytes"));
    }
    let salt = [0u8; 32];
    let prk = hmac_sha256(&salt, master);
    let mut t1_in = Vec::with_capacity(SEEDS_INFO.len() + 1);
    t1_in.extend_from_slice(SEEDS_INFO);
    t1_in.push(1);
    let t1 = hmac_sha256(&*prk, &t1_in);

    let mut t2_in = Vec::with_capacity(32 + SEEDS_INFO.len() + 1);
    t2_in.extend_from_slice(&*t1);
    t2_in.extend_from_slice(SEEDS_INFO);
    t2_in.push(2);
    let t2 = hmac_sha256(&*prk, &t2_in);

    let mut out = Zeroizing::new(Vec::with_capacity(SEED_BYTES));
    out.extend_from_slice(&*t1);
    out.extend_from_slice(&*t2);
    Ok(out)
}

/// Encode 32 bytes of entropy as 24 BIP-39 English words.
#[cfg_attr(feature = "ffi", uniffi::export(name = "phrase_words"))]
pub fn words_for(entropy: Vec<u8>) -> Vec<String> {
    if entropy.len() != ENTROPY_BYTES {
        return Vec::new();
    }
    let words = wordlist();
    let check = Sha256::digest(&entropy)[0];
    let mut bits = Zeroizing::new(Vec::with_capacity(264));
    for &b in &entropy {
        for k in (0..8).rev() {
            bits.push((b >> k) & 1 == 1);
        }
    }
    for k in (0..8).rev() {
        bits.push((check >> k) & 1 == 1);
    }
    (0..WORDS)
        .map(|i| {
            let idx = (0..11).fold(0usize, |acc, k| (acc << 1) | usize::from(bits[i * 11 + k]));
            words[idx].to_string()
        })
        .collect()
}

/// Decode a typed 24-word BIP-39 phrase into its 32-byte master entropy.
pub fn entropy_of(typed: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let words = wordlist();
    let given: Vec<String> = typed.split_whitespace().map(|w| w.to_lowercase()).collect();
    if given.len() != WORDS {
        return Err(format!(
            "a phrase is {WORDS} words; that is {}",
            given.len()
        ));
    }
    let mut idx = Vec::with_capacity(WORDS);
    let mut unknown = Vec::new();
    for (i, w) in given.iter().enumerate() {
        match words.binary_search(&w.as_str()) {
            Ok(n) => idx.push(n as u32),
            Err(_) => unknown.push(format!("{}: {w}", i + 1)),
        }
    }
    if !unknown.is_empty() {
        return Err(format!("not on the list \u{2014} {}", unknown.join(", ")));
    }
    let mut bits = Zeroizing::new(Vec::with_capacity(264));
    for n in &idx {
        for k in (0..11).rev() {
            bits.push((n >> k) & 1 == 1);
        }
    }
    let byte = |at: usize| (0..8).fold(0u8, |b, k| (b << 1) | u8::from(bits[at + k]));
    let master = Zeroizing::new((0..ENTROPY_BYTES).map(|i| byte(i * 8)).collect::<Vec<u8>>());
    if Sha256::digest(&*master)[0] != byte(256) {
        return Err("the words do not check: one of them is wrong, or two are swapped".into());
    }
    Ok(master)
}

/// Decode a typed 24-word phrase directly into the 64-byte kernel seed pair.
pub fn from_words(typed: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let master = entropy_of(typed)?;
    derive_seeds(&master)
}

/// Exported HKDF-SHA256 seed derivation for shells holding 32 bytes of master
/// entropy (`Identity.seeds`).
#[cfg_attr(feature = "ffi", uniffi::export(name = "phrase_seeds"))]
pub fn seeds_export(master: Vec<u8>) -> Vec<u8> {
    derive_seeds(&master)
        .map(|z| z.to_vec())
        .unwrap_or_default()
}

/// Why a default alias is refused, or `None` when valid.
#[cfg_attr(feature = "ffi", uniffi::export(name = "phrase_alias_refusal"))]
pub fn alias_refusal(name: String) -> Option<String> {
    let t = name.trim();
    if t.is_empty() {
        return Some("A name, so people have something to call you.".into());
    }
    let bytes = t.len();
    if bytes > ALIAS_BYTES {
        return Some(format!(
            "A name is at most {ALIAS_BYTES} bytes; that is {bytes}."
        ));
    }
    None
}

/// Format 24 words numbered, three to a line.
#[cfg_attr(feature = "ffi", uniffi::export(name = "phrase_laid_out"))]
pub fn laid_out(words: Vec<String>) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        let sep = if i % 3 == 2 { '\n' } else { ' ' };
        out.push_str(&format!("{:>2} {:<10}{sep}", i + 1, w));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_phrase() -> String {
        let mut w = vec!["abandon"; 23];
        w.push("art");
        w.join(" ")
    }

    #[test]
    fn wordlist_is_standard_and_sorted() {
        let w = wordlist();
        assert_eq!(w.len(), LIST_LEN);
        assert!(w.windows(2).all(|p| p[0] < p[1]));
    }

    #[test]
    fn seeds_match_rfc5869_known_answer_and_round_trip() {
        let master: Vec<u8> = (0..32).collect();
        let derived = derive_seeds(&master).unwrap();
        let hex: String = derived.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "5ce51bf7091a7288ab3642a5ba655c147a531a87bab674b62e448ca8bb4df15a\
             f5b3e2b796ee3793b021b9e591840a45a7c7aecc0fb67a9065cb790a4d1c7d08"
        );
        let words = words_for(master.clone());
        assert_eq!(words.len(), WORDS);
        assert_eq!(*entropy_of(&words.join(" ")).unwrap(), master);
        assert_eq!(
            *from_words(&zero_phrase()).unwrap(),
            *derive_seeds(&[0u8; 32]).unwrap()
        );
    }

    #[test]
    fn alias_and_phrase_errors_name_the_fault() {
        assert!(alias_refusal("   ".into()).is_some());
        assert!(alias_refusal("a".repeat(65)).is_some());
        assert_eq!(alias_refusal("Alice".into()), None);
        assert!(
            from_words("abandon abandon")
                .unwrap_err()
                .contains("24 words")
        );
        assert!(
            from_words(&format!("{} notaword", vec!["abandon"; 23].join(" ")))
                .unwrap_err()
                .contains("24: notaword")
        );
    }
}
