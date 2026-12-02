//! HKDF-SHA-256 (RFC 5869), checked against its Appendix A in
//! `tests/primitives.rs`.

use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

/// Fixed HKDF info label for BIP-39 master-to-seed derivation
/// (`light-client-requirements.md` §9): changing it derives a different
/// identity from the same recovery phrase.
pub const IDENTITY_SEEDS_INFO: &[u8] = b"fueros identity seeds v1";

/// Extract under `salt` and expand under `info` into `out`.  An empty
/// salt is RFC 5869's default of a hash-length string of zeros.
pub fn hkdf_sha256(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) {
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, out)
        .expect("within HKDF's bound");
}

/// Derive the 64-byte kernel seed pair (Ed25519 || ML-DSA-65) from a 32-byte
/// BIP-39 master via RFC 5869 HKDF-SHA-256 (empty salt, fixed info
/// [`IDENTITY_SEEDS_INFO`]).
pub fn identity_seeds(master: &[u8]) -> Result<Zeroizing<[u8; 64]>, &'static str> {
    if master.len() != 32 {
        return Err("a master is 32 bytes");
    }
    let mut out = Zeroizing::new([0u8; 64]);
    hkdf_sha256(&[], master, IDENTITY_SEEDS_INFO, &mut *out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_seeds_matches_rfc5869_known_answer() {
        let master: Vec<u8> = (0..32).collect();
        let derived = identity_seeds(&master).unwrap();
        let hex: String = derived.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "5ce51bf7091a7288ab3642a5ba655c147a531a87bab674b62e448ca8bb4df15a\
             f5b3e2b796ee3793b021b9e591840a45a7c7aecc0fb67a9065cb790a4d1c7d08"
        );
        assert!(identity_seeds(&[0u8; 31]).is_err());
        assert!(identity_seeds(&[0u8; 33]).is_err());
    }
}
