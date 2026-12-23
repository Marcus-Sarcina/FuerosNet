// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Ceremony carriage framing over a local bearer (`wire-format.md` §14.3.1) —
// mirrors Android `Carriage.kt` with identical phase numbers for cross-platform
// iOS ↔ Android ceremony interoperability.

import Foundation

public final class Carriage: @unchecked Sendable {
    /// Fixed phase numbers shared with Android `Carriage.Phase`.
    /// Retired numbers (1, 3) are never reused.
    public enum Phase {
        public static let intent = 0
        public static let captureKey = 2
        public static let candidates = 4
        public static let conversationBase = 5
        public static let localBase = 12
        public static let conversationSlots = localBase - conversationBase
        public static let localSlots = Bearer.phases - localBase

        public static func conversation(_ n: Int) -> Int {
            let mod = ((n % conversationSlots) + conversationSlots) % conversationSlots
            return conversationBase + mod
        }

        public static func local(_ n: Int) -> Int {
            let mod = ((n % localSlots) + localSlots) % localSlots
            return localBase + mod
        }
    }

    public enum Chosen: Equatable, Sendable {
        case radio
        case fetch
        case none
    }

    public let radio: BearerLink?
    public let chosen: Chosen
    public let inward = Bearer.Reassembly()

    private let sendLock = NSLock()

    public init(radio: BearerLink?) {
        self.radio = radio
        self.chosen = (radio != nil) ? .radio : .none
    }

    /// Transmit an ordered carriage set over the local bearer on `phase`.
    @discardableResult
    public func send(messages: [Data], phase: Int, wipe: Bool = false) -> Bool {
        guard let radio else { return false }
        sendLock.lock()
        defer { sendLock.unlock() }
        return Bearer.carry(link: radio, messages: messages, phase: phase, wipe: wipe)
    }

    /// Feed an inbound packet from the bearer into reassembly.
    @discardableResult
    public func take(_ packet: Data) -> String? {
        inward.take(packet)
    }

    /// Retrieve the assembled carriage for `phase` if complete, or `nil`.
    public func received(phase: Int) -> [Data]? {
        inward.carriage(phase: phase)
    }

    /// Zero and discard all slices held for `phase`.
    public func discard(phase: Int) {
        inward.discard(phase: phase)
    }
}
