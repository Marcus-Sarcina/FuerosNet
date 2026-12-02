//! **A desktop restored from the phrase** [author, 2026-11-18] (design
//! §23.3): the words back as the identity, so the desktop is a signing
//! device of it as the phone is, for the desktop the phone never shares a
//! network with.
//!
//! **The same phrase as the phone's, to the bit** (its `Identity.kt`):
//! BIP-39's shape — 24 words from the standard's list of 2048, 32 bytes of
//! entropy and an 8-bit checksum off its SHA-256 — and the kernel's two
//! seeds derived from that master by HKDF-SHA256 with no salt under the
//! label `fueros identity seeds v1`, 64 bytes out.  Both are held to one
//! known answer computed apart from either.  **Above the kernel**, as
//! `light-client-requirements.md` §9 has a phrase: the kernel starts on
//! the 64 bytes, and nothing below this file knows a phrase was typed.

use zeroize::Zeroizing;

/// Words in a phrase.
pub const WORDS: usize = rhtn_ffi::shell::phrase::WORDS;

/// **The kernel's seeds from what was typed**, or why not: BIP-39 entropy
/// parsing from `rhtn_shell::phrase` and vetted HKDF-SHA256 seed derivation
/// from `rhtn_crypto::kdf` via `rhtn_ffi::identity_seeds`, so desktop and
/// mobile share one implementation to the bit.
pub fn seeds(typed: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let master = rhtn_ffi::shell::phrase::entropy_of(typed)?;
    let derived = rhtn_ffi::identity_seeds(&master).map_err(str::to_string)?;
    Ok(Zeroizing::new(derived.to_vec()))
}

/// **A phrase read from a file**, for a field-test build's bench, where
/// typing one is the slow part of every run: the file holds the words
/// alone, or lines of `<name>=<words>` (the bench's
/// `crates/tools/phones-recovery.conf`, `#` for a comment) of which
/// `entry` picks the one whose name ends with it — a phone's last three
/// serial characters, or `<them>:<id8>` for a second identity on it.
/// Checked as a typed phrase is, by [`seeds`].
pub fn from_file(text: &str, entry: Option<&str>) -> Result<Zeroizing<String>, String> {
    let named: Vec<(&str, &str)> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(n, w)| (n.trim(), w.trim()))
        .collect();
    let Some(entry) = entry else {
        if !named.is_empty() {
            let names: Vec<&str> = named.iter().map(|(n, _)| *n).collect();
            return Err(format!(
                "the file names {} phrases; say which with --phrase-for ({})",
                names.len(),
                names.join(", ")
            ));
        }
        return Ok(Zeroizing::new(text.trim().to_string()));
    };
    let hits: Vec<&(&str, &str)> = named.iter().filter(|(n, _)| n.ends_with(entry)).collect();
    match hits.as_slice() {
        [(_, words)] => Ok(Zeroizing::new((*words).to_string())),
        [] => Err(format!("no phrase in the file is named …{entry}")),
        many => Err(format!(
            "{} phrases end with {entry}: {}",
            many.len(),
            many.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The standard's first vector, read through: 32 zero bytes are
    /// "abandon" twenty-three times and "art".
    fn zero_phrase() -> String {
        let mut w = vec!["abandon"; 23];
        w.push("art");
        w.join(" ")
    }

    // functional: OPS-019
    #[test]
    fn the_seeds_are_the_phones_to_the_bit() {
        // the known answer the phone's IdentityTest holds too, computed
        // apart from both (RFC 5869 over HMAC-SHA256)
        let master: Vec<u8> = (0..32).collect();
        let hex: String = rhtn_ffi::identity_seeds(&master)
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "5ce51bf7091a7288ab3642a5ba655c147a531a87bab674b62e448ca8bb4df15a\
             f5b3e2b796ee3793b021b9e591840a45a7c7aecc0fb67a9065cb790a4d1c7d08"
        );
        assert_eq!(
            *seeds(&zero_phrase()).unwrap(),
            rhtn_ffi::identity_seeds(&[0u8; 32]).unwrap().to_vec()
        );
        assert_eq!(
            *seeds(&format!("  {}  ", zero_phrase().to_uppercase())).unwrap(),
            rhtn_ffi::identity_seeds(&[0u8; 32]).unwrap().to_vec(),
            "spacing and case are not the phrase"
        );
    }

    #[test]
    fn a_phrase_file_is_the_words_alone_or_one_named_line() {
        let z = zero_phrase();
        assert_eq!(*from_file(&format!("\n{z}\n"), None).unwrap(), z);
        let conf = format!(
            "# bench\nRFCRC1JDGXV={z}\nRFCRC1JDGXV:feb8843a=abandon art\nVGY5IJRWUSAIX4VC=x\n"
        );
        assert_eq!(*from_file(&conf, Some("GXV")).unwrap(), z);
        assert_eq!(
            *from_file(&conf, Some("GXV:feb8843a")).unwrap(),
            "abandon art"
        );
        assert!(
            from_file(&conf, Some("ZU8"))
                .unwrap_err()
                .contains("no phrase")
        );
        assert!(
            from_file(&conf, Some(""))
                .unwrap_err()
                .contains("3 phrases")
        );
        assert!(from_file(&conf, None).unwrap_err().contains("--phrase-for"));
        assert_eq!(
            *seeds(&from_file(&conf, Some("GXV")).unwrap()).unwrap(),
            rhtn_ffi::identity_seeds(&[0u8; 32]).unwrap().to_vec()
        );
    }

    #[test]
    fn a_phrase_typed_wrong_says_where() {
        assert!(seeds("abandon art").unwrap_err().contains("that is 2"));
        let mut w = vec!["abandon"; 23];
        w.push("zzzz");
        assert!(seeds(&w.join(" ")).unwrap_err().contains("24: zzzz"));
        let mut w = vec!["abandon"; 23];
        w.push("ability");
        assert!(seeds(&w.join(" ")).unwrap_err().contains("do not check"));
    }
}
