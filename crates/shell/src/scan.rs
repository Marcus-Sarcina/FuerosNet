//! **Universal QR / intake payload classification** (`Robot/future-features.md`
//! §1, §4): one camera front door dispatches package offerings, node
//! invitations, desktop pairing offers, ceremony contributions, and
//! introductions/cards without asking the user which screen to open first.

/// What a scanned QR code or pasted payload represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ScanKind {
    /// A `fueros://install?...` package offering link.
    Offering,
    /// A `fueros://invite?...`, `fueros://relocate?...`, `fueros://node?...`,
    /// or `rhtn://...` node/subnet invitation link.
    Invitation,
    /// A CBOR `DeviceOffer` (`[bstr(32), bstr(32), tstr]`) shown by a desktop
    /// waiting to pair with the ceremony device.
    PairingOffer,
    /// A CBOR optical ceremony contribution / invite frame.
    Ceremony,
    /// A CBOR `Card`, `AnchoredIntroduction`, `Introduction`, or
    /// `EndpointRecord` ready for `Participant::take_intake`.
    Intake,
    /// Unrecognised payload.
    Unknown,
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
    if low.starts_with("fueros://invite")
        || low.starts_with("fueros://relocate")
        || low.starts_with("fueros://node")
        || low.starts_with("rhtn://")
    {
        return ScanKind::Invitation;
    }
    if let Some(raw) = decode_hex(t) {
        return classify_cbor(&raw);
    }
    ScanKind::Unknown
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
/// crate: `DeviceOffer` is a 3-element array `[bstr(32), bstr(32), tstr]`,
/// optical ceremony frames start with a 32-byte key/contribution array, and
/// `Card`/`Introduction`/`EndpointRecord` are CBOR arrays or maps.
fn classify_cbor(bytes: &[u8]) -> ScanKind {
    if bytes.len() < 2 {
        return ScanKind::Unknown;
    }
    // Check `DeviceOffer`: 0x83, 0x58 0x20 <32 bytes>, 0x58 0x20 <32 bytes>, text string (major 3)
    if bytes[0] == 0x83
        && bytes.len() > 70
        && bytes[1] == 0x58
        && bytes[2] == 0x20
        && bytes[35] == 0x58
        && bytes[36] == 0x20
        && (bytes[69] >> 5) == 3
    {
        return ScanKind::PairingOffer;
    }
    // Optical ceremony contribution: 2- or 3-element array starting with a 32-byte bstr
    // followed by a second 32-byte bstr (or uint/bstr) under 256 bytes.
    if matches!(bytes[0], 0x82 | 0x83)
        && bytes.len() <= 256
        && bytes.len() >= 36
        && bytes[1] == 0x58
        && bytes[2] == 0x20
    {
        return ScanKind::Ceremony;
    }
    // Card / AnchoredIntroduction / Introduction / EndpointRecord: CBOR array (major 4)
    // or map (major 5) or COSE tag (major 6: 0xd2/0xd8).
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
            classify_text("  FUEROS://INVITE?at=1.2.3.4:7431  ".into()),
            ScanKind::Invitation
        );
        assert_eq!(
            classify_text("rhtn://node/abc".into()),
            ScanKind::Invitation
        );

        // DeviceOffer: [bstr(32), bstr(32), tstr("192.168.1.5:9000")]
        let mut offer = vec![0x83, 0x58, 0x20];
        offer.extend([0x11; 32]);
        offer.extend([0x58, 0x20]);
        offer.extend([0x22; 32]);
        offer.push(0x70); // tstr(16)
        offer.extend_from_slice(b"192.168.1.5:9000");
        assert_eq!(classify(offer.clone()), ScanKind::PairingOffer);
        let hex: String = offer.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(classify_text(hex), ScanKind::PairingOffer);

        // Optical contribution
        let mut opt = vec![0x82, 0x58, 0x20];
        opt.extend([0x33; 32]);
        opt.push(0x01);
        assert_eq!(classify(opt), ScanKind::Ceremony);

        // Card / Introduction CBOR array
        assert_eq!(
            classify(vec![0x84, 0x41, 0x00, 0x41, 0x01]),
            ScanKind::Intake
        );
        assert_eq!(classify_text("hello world".into()), ScanKind::Unknown);
    }
}
