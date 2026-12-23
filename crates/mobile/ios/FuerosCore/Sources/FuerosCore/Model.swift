// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Thread-safe snapshot of all `rhtn_model` nouns across held identities —
// mirrors `crates/mobile/android/.../Model.kt`.

import Foundation
import FuerosBindings

/// Holds the shell's snapshot of `rhtn_model` nouns, refreshed whenever the
/// kernel emits `Event.changed(nouns:)`.
public final class ModelStore: @unchecked Sendable {
    private let lock = NSLock()
    private var listeners: [UUID: @Sendable (Set<Noun>) -> Void] = [:]

    private var _contacts: [Identities.Owned<Contact>] = []
    private var _subnets: [Identities.Owned<Subnet>] = []
    private var _lines: [Identities.Owned<Line>] = []
    private var _instances: [Instance] = []
    private var _resources: [Identities.Owned<Resource>] = []
    private var _meetings: [Identities.Owned<Meeting>] = []
    private var _boards: [String: [BoardThread]] = [:]
    private var _aliases: [String: String] = [:]
    private var _connections: [String: Connection] = [:]

    public init() {}

    public var contacts: [Identities.Owned<Contact>] { withLock { _contacts } }
    public var subnets: [Identities.Owned<Subnet>] { withLock { _subnets } }
    public var lines: [Identities.Owned<Line>] { withLock { _lines } }
    public var instances: [Instance] { withLock { _instances } }
    public var resources: [Identities.Owned<Resource>] { withLock { _resources } }
    public var meetings: [Identities.Owned<Meeting>] { withLock { _meetings } }
    public var boards: [String: [BoardThread]] { withLock { _boards } }
    public var aliases: [String: String] { withLock { _aliases } }
    public var connections: [String: Connection] { withLock { _connections } }

    @discardableResult
    public func watch(_ onChange: @escaping @Sendable (Set<Noun>) -> Void) -> UUID {
        let id = UUID()
        lock.lock()
        listeners[id] = onChange
        lock.unlock()
        return id
    }

    public func unwatch(_ id: UUID) {
        lock.lock()
        listeners.removeValue(forKey: id)
        lock.unlock()
    }

    public func setConnection(by id: String, connection: Connection) {
        lock.lock()
        _connections[id] = connection
        let cbs = Array(listeners.values)
        lock.unlock()
        let changed: Set<Noun> = [.connection]
        cbs.forEach { $0(changed) }
    }

    /// Synchronously re-read `nouns` from every open `Participant` in `store`.
    /// Call off the main thread.
    public func refresh(nouns: Set<Noun>, from store: IdentityStore) {
        guard !nouns.isEmpty else { return }
        let held = store.heldIdentities()

        var nextContacts: [Identities.Owned<Contact>]?
        var nextAliases: [String: String]?
        var nextSubnets: [Identities.Owned<Subnet>]?
        var nextLines: [Identities.Owned<Line>]?
        var nextInstances: [Instance]?
        var nextResources: [Identities.Owned<Resource>]?
        var nextMeetings: [Identities.Owned<Meeting>]?
        var nextBoards: [String: [BoardThread]]?

        if nouns.contains(.contacts) || nouns.contains(.profiles) {
            var list: [Identities.Owned<Contact>] = []
            var aliasMap: [String: String] = [:]
            for h in held {
                guard let p = store.participant(for: h.id) else { continue }
                for c in p.contacts() {
                    list.append(Identities.Owned(by: h.id, row: c))
                    if let a = c.alias, !a.isEmpty {
                        aliasMap[Hex.encode(c.keyhash)] = a
                    }
                }
            }
            nextContacts = list
            nextAliases = aliasMap
        }

        if nouns.contains(.subnets) || nouns.contains(.profiles) {
            var list: [Identities.Owned<Subnet>] = []
            for h in held {
                guard let p = store.participant(for: h.id) else { continue }
                for s in p.subnets() {
                    list.append(Identities.Owned(by: h.id, row: s))
                }
            }
            nextSubnets = list
        }

        if nouns.contains(.lines) {
            var list: [Identities.Owned<Line>] = []
            for h in held {
                guard let p = store.participant(for: h.id) else { continue }
                for l in p.lines() {
                    list.append(Identities.Owned(by: h.id, row: l))
                }
            }
            nextLines = list
        }

        if nouns.contains(.instances) {
            if let active = store.activeId, let p = store.participant(for: active) {
                nextInstances = p.instances()
            } else {
                nextInstances = []
            }
        }

        if nouns.contains(.resources) {
            var list: [Identities.Owned<Resource>] = []
            for h in held {
                guard let p = store.participant(for: h.id) else { continue }
                for r in p.resources() {
                    list.append(Identities.Owned(by: h.id, row: r))
                }
            }
            nextResources = list
        }

        if nouns.contains(.meetings) {
            var list: [Identities.Owned<Meeting>] = []
            for h in held {
                guard let p = store.participant(for: h.id) else { continue }
                for m in p.meetings() {
                    list.append(Identities.Owned(by: h.id, row: m))
                }
            }
            nextMeetings = list
        }

        if nouns.contains(.board) || nouns.contains(.subnets) {
            var map: [String: [BoardThread]] = [:]
            let subs = nextSubnets ?? withLock { _subnets }
            for o in subs {
                guard let p = store.participant(for: o.by) else { continue }
                let sid = Hex.encode(o.row.id)
                map[Chrome.boardKey(by: o.by, subnet: sid)] = p.boardThreads(subnet: o.row.id)
            }
            nextBoards = map
        }

        lock.lock()
        if let v = nextContacts { _contacts = v }
        if let v = nextAliases { _aliases = v }
        if let v = nextSubnets { _subnets = v }
        if let v = nextLines { _lines = v }
        if let v = nextInstances { _instances = v }
        if let v = nextResources { _resources = v }
        if let v = nextMeetings { _meetings = v }
        if let v = nextBoards { _boards = v }
        let cbs = Array(listeners.values)
        lock.unlock()

        cbs.forEach { $0(nouns) }
    }

    public func refreshAll(from store: IdentityStore) {
        let all: Set<Noun> = [
            .contacts, .profiles, .subnets, .lines, .instances,
            .resources, .meetings, .board, .connection,
        ]
        refresh(nouns: all, from: store)
    }

    private func withLock<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }
}
