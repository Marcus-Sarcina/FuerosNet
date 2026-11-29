//! **A patron's server said to have moved, as a person is asked about it**
//! (`light-client-requirements.md` §4; `rhtn_client::relocation`) [author,
//! 2026-11-16].
//!
//! The kernel holds the move and decides what it is; this is the words and
//! the one rule a screen needs: **a subnet whose node has a move the person
//! must answer is marked on its orb, and its page cannot be reached until
//! they do.** An unproved move is nothing to the person — nothing at the
//! new address has answered as the node yet — so it marks nothing.

use rhtn_model::{Relocation, Standing};

/// Whether `r` stands between the person and the subnet: a move that
/// proved itself, asked and not yet accepted. **A failed one is never the
/// person's** [author, 2026-11-16]: the operator is told, and nothing
/// changes here.
pub fn blocks(r: Option<&Relocation>) -> bool {
    match r.map(|r| r.standing) {
        Some(Standing::Proved | Standing::Declined) => true,
        Some(Standing::Unproved | Standing::Failed) | None => false,
    }
}

/// **Whose server it is, as the question names them**: the name held for
/// them, else the one their invitation carried, else their key's first
/// eight characters. Never a role, which is ambiguous to someone under
/// several operators.
pub fn owner(held: Option<&str>, label: Option<&str>, key_hex: &str) -> String {
    let said = |s: Option<&str>| s.filter(|s| !s.trim().is_empty()).map(str::to_owned);
    said(held).or_else(|| said(label)).unwrap_or_else(|| {
        let first: String = key_hex.chars().take(8).collect();
        format!("{first}…")
    })
}

/// The address without its port: what a person reads as the server's IP.
pub fn host(address: &str) -> &str {
    address.rsplit_once(':').map_or(address, |(host, _)| host)
}

/// **The question, in the author's words** [author, 2026-11-16]: who moved
/// it, which of their subnets, from where to where, and whether the new
/// one is home. **A first invitation is a move from nowhere** [author,
/// 2026-11-17: "The wording is correct"], asked in the same shape without
/// the old address.
// AUTHOR COPY [author, 2026-11-16; 2026-11-17]: both questions
pub fn question(patron: &str, subnet: &str, from: &str, to: &str) -> String {
    let to = host(to);
    if from.is_empty() {
        format!(
            "{patron} has invited you to their server for {patron}'s {subnet} at {to}.\n\
             Do you accept the server at {to} as your home for {patron}'s {subnet}?"
        )
    } else {
        let from = host(from);
        format!(
            "{patron} has relocated their server for {patron}'s {subnet} from {from} to {to}.\n\
             Do you accept the server at {to} as your new home for {patron}'s {subnet}?"
        )
    }
}

/// The answer that accepts.
// AUTHOR COPY [author, 2026-11-16]
pub const ACCEPT: &str = "Accept";

/// The answer that does not.
// AUTHOR COPY [author, 2026-11-16]
pub const REFUSE: &str = "Do not connect";

/// The two answers, accepting first.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Answers {
    /// What accepts the move.
    pub accept: String,
    /// What declines it.
    pub refuse: String,
}

/// The two answers, as a shell's dialog takes them.
#[cfg_attr(feature = "ffi", uniffi::export(name = "relocation_answers"))]
pub fn answers() -> Answers {
    Answers {
        accept: ACCEPT.into(),
        refuse: REFUSE.into(),
    }
}

/// [`blocks`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "relocation_blocks")]
fn blocks_ffi(r: Option<Relocation>) -> bool {
    blocks(r.as_ref())
}

/// [`owner`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "relocation_owner")]
fn owner_ffi(held: Option<String>, label: Option<String>, key_hex: String) -> String {
    owner(held.as_deref(), label.as_deref(), &key_hex)
}

/// [`host`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "host_of")]
fn host_ffi(address: String) -> String {
    host(&address).to_owned()
}

/// [`question`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "relocation_question")]
fn question_ffi(patron: String, subnet: String, from: String, to: String) -> String {
    question(&patron, &subnet, &from, &to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(standing: Standing) -> Relocation {
        Relocation {
            node: [0; 32],
            from: vec!["64.227.31.70:7431".into()],
            to: "167.172.146.119:7431".into(),
            standing,
            why: None,
            label: None,
        }
    }

    // functional: UX-033
    #[test]
    fn the_question_is_the_authors_words_with_the_addresses_as_ips() {
        assert_eq!(
            question(
                "Mirror",
                "Manse",
                "64.227.31.70:7431",
                "167.172.146.119:7431"
            ),
            "Mirror has relocated their server for Mirror's Manse from 64.227.31.70 to 167.172.146.119.\n\
             Do you accept the server at 167.172.146.119 as your new home for Mirror's Manse?",
        );
        assert_eq!(
            answers(),
            Answers {
                accept: "Accept".into(),
                refuse: "Do not connect".into()
            }
        );
        assert_eq!(host("10.0.0.1"), "10.0.0.1");
    }

    // functional: UX-033
    #[test]
    fn a_first_invitation_is_asked_without_an_old_address() {
        assert_eq!(
            question("Mirror", "Manse", "", "167.172.146.119:7431"),
            "Mirror has invited you to their server for Mirror's Manse at 167.172.146.119.\n\
             Do you accept the server at 167.172.146.119 as your home for Mirror's Manse?",
        );
    }

    // functional: UX-033
    #[test]
    fn only_a_move_the_person_must_answer_marks_the_orb_and_blocks_the_page() {
        assert!(!blocks(None), "no move");
        assert!(
            !blocks(Some(&moved(Standing::Unproved))),
            "nothing has answered there yet"
        );
        assert!(
            !blocks(Some(&moved(Standing::Failed))),
            "a failed check is the operator's, not the person's"
        );
        // declined still asks: the notice does not clear
        for s in [Standing::Proved, Standing::Declined] {
            assert!(blocks(Some(&moved(s))), "{s:?} blocks");
        }
    }

    // functional: UX-033
    #[test]
    fn the_question_names_the_owner_and_never_a_role() {
        assert_eq!(owner(Some("Mirror"), Some("GXV"), "703a82c2ffff"), "Mirror");
        assert_eq!(owner(None, Some("GXV"), "703a82c2ffff"), "GXV");
        assert_eq!(owner(Some(" "), Some("GXV"), "703a82c2ffff"), "GXV");
        assert_eq!(owner(None, None, "703a82c2ffff"), "703a82c2…");
    }
}
