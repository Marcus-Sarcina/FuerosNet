// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Pure key-rotation state rules (design §9.0, §9.1; PRD-03, PRD-14) —
// mirrors `crates/mobile/android/.../Rotation.kt`.

import Foundation

public enum Rotation {
    /// What custody holds a rotation's new seeds under.
    public static let markNew = "rotation.new"
    /// Prior identity's seeds needed to sign `Recovery`.
    public static let markPrior = "rotation.prior"
    /// Prior keyhash succeeded by the new identity, kept until the old key departs.
    public static let markSucceeds = "rotation.succeeds"
    /// Prefix length of a keyhash when standing in for an absent alias.
    public static let shortPrefix = 8

    public enum Start: Equatable, Sendable {
        case ordinary
        case rotate
        case unstarted
    }

    /// A rotation mark outranks the sealed seeds so a crash mid-rotation
    /// re-enters `.rotate` cleanly rather than opening the wrong identity.
    public static func start(hasSeeds: Bool, hasMark: Bool) -> Start {
        if hasMark { return .rotate }
        if hasSeeds { return .ordinary }
        return .unstarted
    }

    /// What to call a party in a sentence: their published alias if present,
    /// otherwise the first 8 hex digits of their keyhash followed by `…` (PRD-14).
    public static func name(keyhash: String, alias: String?) -> String {
        let said = alias?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return said.isEmpty ? "\(keyhash.prefix(shortPrefix))…" : said
    }
}
