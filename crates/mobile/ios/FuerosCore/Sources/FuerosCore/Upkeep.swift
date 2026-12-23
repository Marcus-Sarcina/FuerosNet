// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Operator upkeep scheduling rules (`light-client-requirements.md` §10;
// `infra-client-requirements.md` §4.4, §7) — mirrors `Upkeep.kt`.

import Foundation

public enum Upkeep {
    /// Renew a node's 90-day delegation run when fewer than 30 days remain.
    public static let renewWithinSeconds: Int64 = 30 * 24 * 3600

    /// Number of 48-hour credentials in a standard run (`infra-client-requirements.md` §7).
    public static let runCredentials = 45

    /// Minimum interval between automatic attach-triggered visits (12 hours).
    public static let revisitMillis: Int64 = 12 * 3600 * 1000

    /// Whether a delegation run ending at `runEnds` (Unix seconds) is due renewal.
    public static func owesRenewal(runEnds: Int64, now: Int64) -> Bool {
        runEnds > 0 && (runEnds - now) < renewWithinSeconds
    }

    /// Whether an assigned instance's signed anchor entry disagrees with its live subtree.
    public static func owesAnchorResign(
        unassigned: Bool,
        claims: Int64?,
        seqno: Int?,
        subtree: Int64
    ) -> Bool {
        !unassigned && claims != nil && seqno != nil && claims != subtree
    }

    /// Whether an attach at `now` (ms) should visit an instance last visited at `last` (ms).
    public static func due(last: Int64, now: Int64) -> Bool {
        last <= 0 || now < last || (now - last) >= revisitMillis
    }
}
