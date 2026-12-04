//! **Universal QR / intake payload classification**: one camera front door
//! dispatches package offerings (`fueros://install?...`), node invitations
//! (`fueros://attach?...`), desktop pairing offers (`DeviceOffer`,
//! `wire-format.md` §14.3.3), ceremony contributions (`OpticalContribution`,
//! `wire-format.md` §14.3.2), and introductions/cards/endpoint records
//! without asking the user which screen to open first.

/// What a scanned QR code or pasted payload represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ScanKind {
    /// A `fueros://install?...` package offering link.
    Offering,
    /// A `fueros://attach?...` node/subnet invitation link.
    Invitation,
    /// A `fueros://resource?v=1&...` internal link to a resource asset.
    Resource,
    /// A CBOR `DeviceOffer` (`[1, bstr(32), bstr(32), tstr]`,
    /// `wire-format.md` §14.3.3) shown by a desktop waiting to pair with
    /// the ceremony device.
    PairingOffer,
    /// A CBOR `OpticalContribution` (`[1, KeyMaterial, bstr(16)]`,
    /// `wire-format.md` §14.3.2) shown during an in-person ceremony.
    Ceremony,
    /// A CBOR `Card`, `Introduction`, `SignedLocator`, or `EndpointRecord`
    /// ready for `Participant::take_intake`.
    Intake,
    /// Unrecognised payload.
    Unknown,
}

/// Shared user-facing copy for the universal scanner screen, kept in
/// `rhtn-shell` so platform shells hold no inline copy of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ScanCopy {
    /// Screen heading.
    pub title: String,
    /// Subtitle explaining which code kinds are accepted.
    pub subtitle: String,
    /// Placeholder hint for the paste input.
    pub paste_hint: String,
    /// Label on the paste submission button.
    pub open_button: String,
    /// Label on the camera permission button.
    pub allow_camera: String,
    /// Label on the button to resume scanning after an intake or unknown code.
    pub scan_again: String,
    /// Notice shown when paste is tapped with no text.
    pub empty_notice: String,
    /// Notice shown while an intake record is being processed.
    pub reading_notice: String,
    /// Notice shown when a scanned or pasted payload is not recognised.
    pub unknown_notice: String,
}

/// The universal scanner's copy.
#[cfg_attr(feature = "ffi", uniffi::export(name = "scan_copy"))]
pub fn copy() -> ScanCopy {
    ScanCopy {
        title: "Scan a code".into(),
        subtitle: "Point at a package offering, node invitation, desktop pairing code, meeting code, or contact card.".into(),
        paste_hint: "Or paste a fueros:// link or hex code here".into(),
        open_button: "Open pasted code".into(),
        allow_camera: "Allow the camera".into(),
        scan_again: "Scan again".into(),
        empty_notice: "Paste a link or code first.".into(),
        reading_notice: "Reading contact / node record\u{2026}".into(),
        unknown_notice: "Unrecognized code \u{2014} expected a package offering, node invitation, desktop pairing code, meeting code, or contact card.".into(),
    }
}

/// Classify a raw scanned byte payload (UTF-8 link or CBOR bytes).
#[cfg_attr(feature = "ffi", uniffi::export(name = "scan_classify"))]
pub fn classify(bytes: Vec<u8>) -> ScanKind {
    if bytes.is_empty() {
        return ScanKind::Unknown;
    }
    if let Ok(text) = std::str::from_utf8(&bytes) {
        let k = classify_text(text.to_string());
        if k != ScanKind::Unknown {
            return k;
        }
    }
    classify_cbor(&bytes)
}

/// Classify a scanned or pasted text string (URI or hex-encoded CBOR).
#[cfg_attr(feature = "ffi", uniffi::export(name = "scan_classify_text"))]
pub fn classify_text(text: String) -> ScanKind {
    let t = text.trim();
    if t.is_empty() {
        return ScanKind::Unknown;
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("fueros://install") {
        return ScanKind::Offering;
    }
    if low.starts_with("fueros://attach") {
        return ScanKind::Invitation;
    }
    if low.starts_with("fueros://resource?")
        && crate::rich::parse_resource_link(t.to_string()).is_some()
    {
        return ScanKind::Resource;
    }
    if let Some(raw) = decode_hex(t) {
        return classify_cbor(&raw);
    }
    ScanKind::Unknown
}

/// Decode a trimmed hex string into raw CBOR bytes, or `None` if it is not
/// valid even-length hex (at least 2 bytes).
#[cfg_attr(feature = "ffi", uniffi::export(name = "scan_decode_hex"))]
pub fn decode_hex_text(text: String) -> Option<Vec<u8>> {
    decode_hex(text.trim())
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() < 4 || !b.len().is_multiple_of(2) {
        return None;
    }
    let (chunks, _) = b.as_chunks::<2>();
    let mut out = Vec::with_capacity(chunks.len());
    for &[hi, lo] in chunks {
        let h = (hi as char).to_digit(16)? as u8;
        let l = (lo as char).to_digit(16)? as u8;
        out.push((h << 4) | l);
    }
    Some(out)
}

/// Inspect the leading CBOR structure without pulling in the full decoder
/// crate:
/// - `DeviceOffer` (§14.3.3): 4-element array `[1, bstr(32), bstr(32), tstr]`
/// - `OpticalContribution` (§14.3.2): 3-element array `[1, KeyMaterial, bstr(16)]`
///   where `KeyMaterial` is a 2-element array `[bstr(32), bstr(1952)]`
/// - `Card` / `Introduction` / `SignedLocator` / `EndpointRecord`: CBOR
///   array (major 4), map (major 5), or COSE tag (major 6).
fn classify_cbor(bytes: &[u8]) -> ScanKind {
    if bytes.len() < 2 {
        return ScanKind::Unknown;
    }
    // `DeviceOffer`: 0x84, 0x01, 0x58 0x20 <32>, 0x58 0x20 <32>, tstr (major 3)
    if bytes.len() > 71
        && bytes[0] == 0x84
        && bytes[1] == 0x01
        && bytes[2] == 0x58
        && bytes[3] == 0x20
        && bytes[36] == 0x58
        && bytes[37] == 0x20
        && (bytes[70] >> 5) == 3
    {
        return ScanKind::PairingOffer;
    }
    // `OpticalContribution`: 0x83, 0x01, KeyMaterial (0x82 ...), 0x50 <16 bytes>
    if bytes.len() > 64
        && bytes[0] == 0x83
        && bytes[1] == 0x01
        && bytes[2] == 0x82
        && bytes[bytes.len() - 17] == 0x50
    {
        return ScanKind::Ceremony;
    }
    // `Card` / `Introduction` / `SignedLocator` / `EndpointRecord`
    let major = bytes[0] >> 5;
    if matches!(major, 4..=6) {
        return ScanKind::Intake;
    }
    ScanKind::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_links_pairing_ceremony_and_intake() {
        assert_eq!(
            classify_text("fueros://install?v=1&image=x".into()),
            ScanKind::Offering
        );
        assert_eq!(
            classify_text("  FUEROS://ATTACH?v=1&at=1.2.3.4:7431  ".into()),
            ScanKind::Invitation
        );
        // Invented schemes are not accepted.
        assert_eq!(
            classify_text("fueros://invite?at=1.2.3.4:7431".into()),
            ScanKind::Unknown
        );
        assert_eq!(classify_text("rhtn://node/abc".into()), ScanKind::Unknown);

        // DeviceOffer (§14.3.3): [1, bstr(32), bstr(32), tstr("192.168.1.5:9000")]
        let mut offer = vec![0x84, 0x01, 0x58, 0x20];
        offer.extend([0x11; 32]);
        offer.extend([0x58, 0x20]);
        offer.extend([0x22; 32]);
        offer.push(0x70); // tstr(16)
        offer.extend_from_slice(b"192.168.1.5:9000");
        assert_eq!(classify(offer.clone()), ScanKind::PairingOffer);
        let hex: String = offer.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(classify_text(hex.clone()), ScanKind::PairingOffer);
        assert_eq!(decode_hex_text(hex), Some(offer));

        // OpticalContribution (§14.3.2): [1, KeyMaterial(0x82 ...), bstr(16)]
        let mut opt = vec![0x83, 0x01, 0x82, 0x58, 0x20];
        opt.extend([0x33; 32]);
        opt.extend([0x58, 0x40]);
        opt.extend([0x44; 64]);
        opt.push(0x50); // bstr(16)
        opt.extend([0x55; 16]);
        assert_eq!(classify(opt), ScanKind::Ceremony);

        // Card / Introduction CBOR array
        assert_eq!(
            classify(vec![0x82, 0x83, 0x82, 0x41, 0x00]),
            ScanKind::Intake
        );
        assert_eq!(classify_text("hello world".into()), ScanKind::Unknown);
    }
}
