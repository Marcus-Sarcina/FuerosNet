// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Brand colour palette, dark/light modes, and identity/contact hue resolution —
// mirrors `crates/mobile/android/.../Palette.kt`, reading generated `Tokens`.

import Foundation

public enum Palette {
    public enum Mode: String, Equatable, Hashable, Sendable {
        case dark
        case light
    }

    public enum Scheme: String, Equatable, Hashable, Sendable, CaseIterable {
        case standard = "standard"
        case colourblind = "colourblind"

        public var label: String {
            switch self {
            case .standard: return "Standard"
            case .colourblind: return "Colorblind-friendly"
            }
        }

        public static func from(id: String?) -> Scheme {
            guard let id, let found = Scheme(rawValue: id) else { return .standard }
            return found
        }
    }

    public struct ColorSet: Equatable, Hashable, Sendable {
        public let ground: UInt32
        public let chrome: UInt32
        public let sunken: UInt32
        public let control: UInt32
        public let ink: UInt32
        public let muted: UInt32
        public let sub: UInt32
        public let rule: UInt32
        public let accent: UInt32
        public let onAccent: UInt32
        public let warn: UInt32
        public let avatar: UInt32
    }

    public static let dark = ColorSet(
        ground: Tokens.Dark.ground,
        chrome: Tokens.Dark.chrome,
        sunken: Tokens.Dark.sunken,
        control: Tokens.Dark.control,
        ink: Tokens.Dark.ink,
        muted: Tokens.Dark.muted,
        sub: Tokens.Dark.sub,
        rule: Tokens.Dark.rule,
        accent: Tokens.Dark.accent,
        onAccent: Tokens.Dark.onAccent,
        warn: Tokens.Dark.warn,
        avatar: Tokens.Dark.avatar
    )

    public static let light = ColorSet(
        ground: Tokens.Light.ground,
        chrome: Tokens.Light.chrome,
        sunken: Tokens.Light.sunken,
        control: Tokens.Light.control,
        ink: Tokens.Light.ink,
        muted: Tokens.Light.muted,
        sub: Tokens.Light.sub,
        rule: Tokens.Light.rule,
        accent: Tokens.Light.accent,
        onAccent: Tokens.Light.onAccent,
        warn: Tokens.Light.warn,
        avatar: Tokens.Light.avatar
    )

    public static func colors(for mode: Mode) -> ColorSet {
        mode == .light ? light : dark
    }

    public static let dangerGround: UInt32 = 0xFF6E2424
    public static let cautionGround: UInt32 = 0xFF8C4512

    public static func swatches(for scheme: Scheme = .standard) -> [Tokens.Swatch] {
        scheme == .colourblind ? Tokens.colourblind : Tokens.standard
    }

    /// Resolve a stored identity ARGB colour into the active scheme (preserving
    /// hue slot if the user switched between Standard and Colorblind-friendly).
    public static func resolveIdentityColour(_ argb: UInt32, scheme: Scheme = .standard) -> UInt32 {
        let active = swatches(for: scheme)
        if active.contains(where: { $0.full == argb }) { return argb }
        let other = swatches(for: scheme == .standard ? .colourblind : .standard)
        if let idx = other.firstIndex(where: { $0.full == argb }), idx < active.count {
            return active[idx].full
        }
        return argb
    }

    /// Resolve a contact's muted hue: the explicitly chosen colour name if valid,
    /// otherwise deterministic from the first byte of `keyHex`.
    public static func resolveContactHue(
        chosen: String?,
        keyHex: String,
        scheme: Scheme = .standard
    ) -> (name: String, argb: UInt32) {
        let list = swatches(for: scheme)
        if let chosen, let match = list.first(where: { $0.name.caseInsensitiveCompare(chosen) == .orderedSame }) {
            return (match.name, match.muted)
        }
        let firstByte = Int(UInt8(keyHex.prefix(2), radix: 16) ?? 0)
        let swatch = list[firstByte % list.count]
        return (swatch.name, swatch.muted)
    }

    /// Assign an unused full-chroma identity colour for each held identity.
    public static func assignIdentityColours(
        stored: [String: UInt32],
        held: [Identities.Held],
        scheme: Scheme = .standard
    ) -> [String: UInt32] {
        let list = swatches(for: scheme)
        var out: [String: UInt32] = [:]
        for h in held {
            if let existing = stored[h.id] {
                out[h.id] = existing
            }
        }
        for h in held where out[h.id] == nil {
            let used = Set(out.values.map { resolveIdentityColour($0, scheme: scheme) })
            if let unused = list.first(where: { !used.contains($0.full) }) {
                out[h.id] = unused.full
            } else {
                out[h.id] = list[out.count % list.count].full
            }
        }
        return out
    }
}
