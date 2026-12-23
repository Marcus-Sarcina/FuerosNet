// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Pure Proof-of-Presence ceremony flow state (`design §7.1`; screens sheet D) —
// mirrors the state machine of `crates/mobile/android/.../Meet.kt`.

import Foundation

public final class MeetFlow: @unchecked Sendable {
    public static let patienceMs: Int64 = 60_000
    public static let staleMs: Int64 = 180_000
    public static let turnMs: Int64 = 100
    public static let openRetryMs: Int64 = 1_000

    public enum Step: Equatable, Hashable, Sendable {
        case intent
        case brief
        case optical
        case window
        case review
        case done
        case aborted(reason: String)
    }

    public enum Role: Equatable, Hashable, Sendable {
        case initiator
        case responder
    }

    public enum Adopt: Int, Equatable, Hashable, Sendable {
        case none = 0
        case patron = 1
        case client = 2
    }

    public struct Kind: Equatable, Hashable, Sendable {
        public let adopt: Adopt
        public let peering: Bool

        public init(adopt: Adopt = .none, peering: Bool = false) {
            self.adopt = adopt
            self.peering = peering
        }
    }

    public let by: String
    public let role: Role
    public let kind: Kind
    public let retentionYears: Int64

    private let lock = NSLock()
    private var _step: Step = .intent
    private var _counterpartyKey: String?
    private var _heardName: String?
    private var _briefAccepted = false
    private var _notes: [String] = []

    public init(
        by: String,
        role: Role = .initiator,
        kind: Kind = Kind(),
        counterpartyKey: String? = nil,
        counterpartyName: String? = nil,
        retentionYears: Int64 = 2
    ) {
        self.by = by
        self.role = role
        self.kind = kind
        self.retentionYears = retentionYears
        self._counterpartyKey = counterpartyKey
        self._heardName = counterpartyName
    }

    public var step: Step { withLock { _step } }
    public var counterpartyKey: String? { withLock { _counterpartyKey } }
    public var briefAcknowledged: Bool { withLock { _briefAccepted } }
    public var notes: [String] { withLock { _notes } }

    public var counterpartyName: String {
        withLock {
            if let name = _heardName, !name.isEmpty { return name }
            if let key = _counterpartyKey { return String(key.prefix(8)) }
            return "the other person"
        }
    }

    /// Fix the counterparty's keyhash on first observation; refuse any mismatch.
    @discardableResult
    public func fixCounterparty(keyHex: String) -> String? {
        guard Identities.names(keyHex) else { return "not a valid keyhash" }
        return withLock {
            if let existing = _counterpartyKey {
                if existing != keyHex {
                    return "code names a different party than the one in front of you"
                }
                return nil
            }
            _counterpartyKey = keyHex
            return nil
        }
    }

    public func heard(alias: String?) {
        guard let trimmed = alias?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
            return
        }
        withLock { _heardName = trimmed }
    }

    public func advanceToBrief() {
        withLock {
            if _step == .intent { _step = .brief }
        }
    }

    public func acceptBrief() {
        withLock {
            _briefAccepted = true
            if _step == .brief { _step = .optical }
        }
    }

    public func enterWindow() {
        withLock {
            if _step == .optical { _step = .window }
        }
    }

    public func enterReview() {
        withLock {
            if _step == .window { _step = .review }
        }
    }

    public func finish() {
        withLock { _step = .done }
    }

    public func abort(reason: String) {
        withLock {
            _step = .aborted(reason: reason)
            _notes.append(reason)
        }
    }

    public func note(_ line: String) {
        withLock { _notes.append(line) }
    }

    /// Encode this initiator's Bootstrap QR payload (`Bootstrap.v2`).
    public func bootstrapPayload(
        subnetHex: String? = nil,
        ownAlias: String? = nil,
        subnetAlias: String? = nil
    ) -> Data? {
        guard let me = Hex.decode(by), me.count == 32 else { return nil }
        return Bootstrap.encode(
            me: me,
            kind: kind.adopt.rawValue,
            peering: kind.peering,
            subnetHex: subnetHex,
            ownAlias: ownAlias,
            subnetAlias: subnetAlias
        )
    }

    private func withLock<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }
}
