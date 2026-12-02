//! **An identity as words, and the words back as entropy**
//! (`light-client-requirements.md` §9): shared across Android, Desktop, and
//! any future shell so BIP-39 phrase validation, layout, and alias checks
//! live in one place. Key derivation itself lives in `rhtn-crypto::kdf`
//! (exported through `rhtn-ffi::derive_identity_seeds`) so no cryptography
//! is duplicated above the kernel.
//!
//! **The phrase is BIP-39's shape**: 32 bytes of entropy, an 8-bit checksum
//! from its SHA-256, and 24 eleven-bit words from the standard 2048-word
//! English list.

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Words in a recovery phrase.
pub const WORDS: usize = 24;
/// Bytes of entropy encoded by a phrase.
pub const ENTROPY_BYTES: usize = 32;
/// Length of the BIP-39 English wordlist.
pub const LIST_LEN: usize = 2048;
/// Maximum byte length of a default alias (`wire-format.md` §7.11).
pub const ALIAS_BYTES: usize = 64;

/// The standard BIP-39 English wordlist (2048 sorted words).
const WORDLIST: &str = include_str!("../../mobile/android/app/src/main/assets/bip39/english.txt");

fn wordlist() -> Vec<&'static str> {
    WORDLIST
        .lines()
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .collect()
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
    fn bip39_words_round_trip() {
        let master: Vec<u8> = (0..32).collect();
        let words = words_for(master.clone());
        assert_eq!(words.len(), WORDS);
        assert_eq!(*entropy_of(&words.join(" ")).unwrap(), master);
        assert_eq!(*entropy_of(&zero_phrase()).unwrap(), vec![0u8; 32]);
    }

    #[test]
    fn alias_and_phrase_errors_name_the_fault() {
        assert!(alias_refusal("   ".into()).is_some());
        assert!(alias_refusal("a".repeat(65)).is_some());
        assert_eq!(alias_refusal("Alice".into()), None);
        assert!(
            entropy_of("abandon abandon")
                .unwrap_err()
                .contains("24 words")
        );
        assert!(
            entropy_of(&format!("{} notaword", vec!["abandon"; 23].join(" ")))
                .unwrap_err()
                .contains("24: notaword")
        );
    }
}
