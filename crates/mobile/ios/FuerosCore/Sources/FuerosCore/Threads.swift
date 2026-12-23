// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Per-identity DM thread storage through `rhtn_ffi.Participant`
// (`light-client-requirements.md` §9, APP-015) — mirrors `Threads.kt`.

import Foundation
import FuerosBindings

/// Typed wrapper around `Participant`'s sealed on-disk DM thread store.
public final class Threads: @unchecked Sendable {
    public static let pageSize = 50

    public struct Entry: Equatable, Hashable, Sendable {
        public let peer: String
        public let name: String
        public let direct: Bool

        public init(peer: String, name: String, direct: Bool) {
            self.peer = peer
            self.name = name
            self.direct = direct
        }
    }

    public struct SettledRecord: Equatable, Hashable, Sendable {
        public let id: Int64
        public let delivery: Front.Delivery
        public let reason: String?

        public init(id: Int64, delivery: Front.Delivery, reason: String?) {
            self.id = id
            self.delivery = delivery
            self.reason = reason
        }
    }

    public enum Record: Equatable, Sendable {
        case said(
            mine: Bool,
            who: String,
            text: String,
            delivery: Front.Delivery,
            reason: String?,
            atSec: Int64 = 0
        )
        case settled(SettledRecord)
    }

    public struct Page: Equatable, Sendable {
        public let messages: [Front.Message]
        public let before: Int64?
        public let pending: [Int64: SettledRecord]
        public let broken: Bool

        public init(
            messages: [Front.Message],
            before: Int64?,
            pending: [Int64: SettledRecord],
            broken: Bool
        ) {
            self.messages = messages
            self.before = before
            self.pending = pending
            self.broken = broken
        }
    }

    private let participant: Participant

    public init(participant: Participant) {
        self.participant = participant
    }

    public func index() -> [Entry] {
        participant.threadIndex().map { Entry(peer: $0.peer, name: $0.name, direct: $0.direct) }
    }

    @discardableResult
    public func writeIndex(_ entries: [Entry]) -> Bool {
        participant.threadWriteIndex(
            entries: entries.map { ThreadEntry(peer: $0.peer, name: $0.name, direct: $0.direct) }
        )
    }

    public func people() -> [String: Front.Person] {
        participant.threadPeople().mapValues { c in
            Front.Person(
                colour: c.colour,
                muted: c.muted,
                silent: c.silent,
                blocked: c.blocked,
                unread: Int(c.unread)
            )
        }
    }

    @discardableResult
    public func writePeople(_ people: [String: Front.Person]) -> Bool {
        let mapped = people.mapValues { c in
            ThreadPerson(
                colour: c.colour,
                muted: c.muted,
                silent: c.silent,
                blocked: c.blocked,
                unread: UInt32(max(0, c.unread))
            )
        }
        return participant.threadWritePeople(people: mapped)
    }

    @discardableResult
    public func append(peer: String, record: Record) -> Int64? {
        let wire: ThreadRecord
        switch record {
        case .said(let mine, let who, let text, let delivery, let reason, let atSec):
            wire = .said(
                mine: mine,
                who: who,
                text: text,
                delivery: Self.toKernel(delivery),
                reason: reason,
                at: atSec
            )
        case .settled(let s):
            wire = .settled(
                settled: ThreadSettled(id: s.id, delivery: Self.toKernel(s.delivery), reason: s.reason)
            )
        }
        return participant.threadAppend(peer: peer, record: wire)
    }

    public func page(
        peer: String,
        before: Int64?,
        count: Int = pageSize,
        pending: [Int64: SettledRecord] = [:]
    ) -> Page {
        let pendingWire = pending.values.map {
            ThreadSettled(id: $0.id, delivery: Self.toKernel($0.delivery), reason: $0.reason)
        }
        let raw = participant.threadPage(
            peer: peer,
            before: before,
            n: UInt32(max(0, count)),
            pending: pendingWire
        )
        let messages = raw.messages.map {
            Front.Message(
                id: $0.id,
                mine: $0.mine,
                who: $0.who,
                text: $0.text,
                delivery: Self.fromKernel($0.delivery),
                reason: $0.reason,
                atSec: $0.at
            )
        }
        var pendingOut: [Int64: SettledRecord] = [:]
        for p in raw.pending {
            pendingOut[p.id] = SettledRecord(
                id: p.id,
                delivery: Self.fromKernel(p.delivery),
                reason: p.reason
            )
        }
        return Page(messages: messages, before: raw.before, pending: pendingOut, broken: raw.broken)
    }

    private static func toKernel(_ d: Front.Delivery) -> Delivery {
        switch d {
        case .sending: return .sending
        case .sent: return .sent
        case .unsent: return .unsent
        }
    }

    private static func fromKernel(_ d: Delivery) -> Front.Delivery {
        switch d {
        case .sending: return .sending
        case .sent: return .sent
        case .unsent: return .unsent
        }
    }
}
