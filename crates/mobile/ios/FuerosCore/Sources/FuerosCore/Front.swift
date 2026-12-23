// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Process-wide UI state store for status, notices, DM threads, and per-contact
// preferences — mirrors `crates/mobile/android/.../Front.kt`.

import Foundation

public final class Front: @unchecked Sendable {
    public static let maxNoticeLines = 200

    public enum Delivery: Equatable, Hashable, Sendable {
        case sending
        case sent
        case unsent
    }

    public struct Message: Equatable, Hashable, Sendable, Identifiable {
        public let id: Int64
        public let mine: Bool
        public let who: String
        public let text: String
        public let delivery: Delivery
        public let reason: String?
        public let atSec: Int64

        public init(
            id: Int64,
            mine: Bool,
            who: String,
            text: String,
            delivery: Delivery,
            reason: String?,
            atSec: Int64 = 0
        ) {
            self.id = id
            self.mine = mine
            self.who = who
            self.text = text
            self.delivery = delivery
            self.reason = reason
            self.atSec = atSec
        }
    }

    public struct Thread: Equatable, Hashable, Sendable {
        public let by: String
        public let peerKey: String
        public let peerName: String
        public let direct: Bool
        public let messages: [Message]
        public let more: Bool
        public let unverified: Bool
        public let unread: Int
        public let loaded: Bool
        public let lastAtSec: Int64
    }

    public struct Person: Equatable, Hashable, Sendable {
        public var colour: String?
        public var muted: Bool
        public var silent: Bool
        public var blocked: Bool
        public var unread: Int

        public init(
            colour: String? = nil,
            muted: Bool = false,
            silent: Bool = false,
            blocked: Bool = false,
            unread: Int = 0
        ) {
            self.colour = colour
            self.muted = muted
            self.silent = silent
            self.blocked = blocked
            self.unread = unread
        }
    }

    private final class Convo {
        let by: String
        let peer: String
        var name: String
        var direct = false
        var unverified = false
        var messages: [Message] = []
        var loaded = false
        var before: Int64?
        var pending: [Int64: Threads.SettledRecord] = [:]
        var lastAtSec: Int64 = 0

        init(by: String, peer: String, name: String) {
            self.by = by
            self.peer = peer
            self.name = name
        }
    }

    private let lock = NSLock()
    private var listeners: [UUID: @Sendable () -> Void] = [:]
    private var statusLine = "starting the kernel…"
    private var isProvisioned = false
    private var noticeLines: [String] = []
    private var convoOrder: [String] = []
    private var convos: [String: Convo] = [:]
    private var peopleMap: [String: Person] = [:]
    private var showingKey: String?
    private var seq: Int64 = 0

    // Persistence callbacks wired by `FuerosGateway`.
    public var appender: (@Sendable (_ by: String, _ peer: String, _ record: Threads.Record) -> Int64?)?
    public var indexer: (@Sendable (_ by: String) -> Void)?
    public var loader: (@Sendable (_ by: String, _ peer: String, _ before: Int64?, _ pending: [Int64: Threads.SettledRecord]) -> Threads.Page?)?
    public var peopler: (@Sendable (_ by: String) -> Void)?

    public init() {}

    // MARK: - Observation

    @discardableResult
    public func observe(_ onChange: @escaping @Sendable () -> Void) -> UUID {
        let token = UUID()
        lock.lock()
        listeners[token] = onChange
        lock.unlock()
        onChange()
        return token
    }

    public func stopObserving(_ token: UUID) {
        lock.lock()
        listeners.removeValue(forKey: token)
        lock.unlock()
    }

    private func notifyListeners() {
        let current = Array(listeners.values)
        for cb in current {
            cb()
        }
    }

    // MARK: - Persistence restore & queries

    public func restore(by: String, entries: [Threads.Entry]) {
        lock.lock()
        for e in entries {
            let k = key(by, e.peer)
            let c = getOrCreateConvo(key: k, by: by, peer: e.peer, name: e.name)
            c.name = e.name
            c.direct = e.direct
        }
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    public func restorePeople(by: String, held: [String: Person]) {
        lock.lock()
        for (peer, p) in held {
            peopleMap[key(by, peer)] = p
        }
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    public func people(by: String) -> [String: Person] {
        lock.lock()
        defer { lock.unlock() }
        let prefix = "\(by)/"
        var out: [String: Person] = [:]
        for (k, v) in peopleMap where k.hasPrefix(prefix) && v != Person() {
            out[String(k.dropFirst(prefix.count))] = v
        }
        return out
    }

    public func person(by: String, peerKey: String) -> Person {
        lock.lock()
        defer { lock.unlock() }
        return peopleMap[key(by, peerKey)] ?? Person()
    }

    public func choose(by: String, peerKey: String, _ transform: (inout Person) -> Void) {
        lock.lock()
        let k = key(by, peerKey)
        var p = peopleMap[k] ?? Person()
        transform(&p)
        peopleMap[k] = p
        let writePeople = peopler
        let cbs = Array(listeners.values)
        lock.unlock()
        writePeople?(by)
        cbs.forEach { $0() }
    }

    public func showing(by: String, peerKey: String) {
        lock.lock()
        let k = key(by, peerKey)
        showingKey = k
        var wrote = false
        if var p = peopleMap[k], p.unread > 0 {
            p.unread = 0
            peopleMap[k] = p
            wrote = true
        }
        let writePeople = peopler
        let cbs = Array(listeners.values)
        lock.unlock()
        if wrote { writePeople?(by) }
        cbs.forEach { $0() }
    }

    public func hidden(by: String, peerKey: String) {
        lock.lock()
        if showingKey == key(by, peerKey) {
            showingKey = nil
        }
        lock.unlock()
    }

    public func unseen() -> Int {
        lock.lock()
        defer { lock.unlock() }
        return peopleMap.values
            .filter { !$0.muted && !$0.blocked }
            .reduce(0) { $0 + $1.unread }
    }

    public func entries(by: String) -> [Threads.Entry] {
        lock.lock()
        defer { lock.unlock() }
        return convoOrder.compactMap { convos[$0] }
            .filter { $0.by == by }
            .map { Threads.Entry(peer: $0.peer, name: $0.name, direct: $0.direct) }
    }

    public func open(by: String, peerKey: String) {
        guard let load = loader else { return }
        lock.lock()
        guard let c = convos[key(by, peerKey)], !c.loaded else {
            lock.unlock()
            return
        }
        let peer = c.peer
        let pending = c.pending
        lock.unlock()

        guard let page = load(by, peer, nil, pending) else { return }

        lock.lock()
        guard let c2 = convos[key(by, peerKey)], !c2.loaded else {
            lock.unlock()
            return
        }
        c2.loaded = true
        c2.messages.insert(contentsOf: page.messages, at: 0)
        if c2.lastAtSec == 0 {
            c2.lastAtSec = page.messages.last(where: { $0.atSec > 0 })?.atSec ?? 0
        }
        c2.before = page.before
        c2.pending = page.pending
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    public func earlier(by: String, peerKey: String) {
        guard let load = loader else { return }
        lock.lock()
        guard let c = convos[key(by, peerKey)], let before = c.before else {
            lock.unlock()
            return
        }
        let peer = c.peer
        let pending = c.pending
        lock.unlock()

        guard let page = load(by, peer, before, pending) else { return }

        lock.lock()
        guard let c2 = convos[key(by, peerKey)], c2.before == before else {
            lock.unlock()
            return
        }
        c2.messages.insert(contentsOf: page.messages, at: 0)
        c2.before = page.before
        c2.pending = page.pending
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    // MARK: - Snapshots

    public func status() -> String {
        lock.lock()
        defer { lock.unlock() }
        return statusLine
    }

    public func provisioned() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return isProvisioned
    }

    public func notices() -> [String] {
        lock.lock()
        defer { lock.unlock() }
        return noticeLines
    }

    public func threads() -> [Thread] {
        lock.lock()
        defer { lock.unlock() }
        return convoOrder.compactMap { convos[$0] }.map { snapshot($0) }
    }

    public func thread(by: String, peerKey: String) -> Thread? {
        lock.lock()
        defer { lock.unlock() }
        guard let c = convos[key(by, peerKey)] else { return nil }
        return snapshot(c)
    }

    // MARK: - Mutators

    public func setStatus(_ line: String) {
        lock.lock()
        statusLine = line
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    public func setProvisioned(_ yes: Bool) {
        lock.lock()
        isProvisioned = yes
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    public func note(_ line: String) {
        lock.lock()
        noticeLines.append(line)
        if noticeLines.count > Self.maxNoticeLines {
            noticeLines.removeFirst(noticeLines.count - Self.maxNoticeLines)
        }
        let cbs = Array(listeners.values)
        lock.unlock()
        cbs.forEach { $0() }
    }

    public func peerKnown(by: String, peerKey: String, name: String) {
        lock.lock()
        let k = key(by, peerKey)
        let had = convos[k]
        let c = getOrCreateConvo(key: k, by: by, peer: peerKey, name: name)
        let renamed = (had == nil || c.name != name)
        c.name = name
        let writeIndex = indexer
        let cbs = Array(listeners.values)
        lock.unlock()
        if renamed { writeIndex?(by) }
        cbs.forEach { $0() }
    }

    public func directPath(by: String, peerKey: String, held: Bool) {
        lock.lock()
        let k = key(by, peerKey)
        guard let c = convos[k] else {
            lock.unlock()
            return
        }
        let changedDirect = c.direct != held
        c.direct = held
        let writeIndex = indexer
        let cbs = Array(listeners.values)
        lock.unlock()
        if changedDirect { writeIndex?(by) }
        cbs.forEach { $0() }
    }

    /// Record an incoming DM. Returns `true` if it should trigger a user notification.
    @discardableResult
    public func incoming(
        by: String,
        peerKey: String,
        name: String,
        text: String,
        unverified: Bool = false
    ) -> Bool {
        lock.lock()
        let k = key(by, peerKey)
        var p = peopleMap[k] ?? Person()
        if p.blocked {
            lock.unlock()
            return false
        }
        let had = convos[k]
        let c = getOrCreateConvo(key: k, by: by, peer: peerKey, name: name)
        let listed = (had == nil || c.name != name)
        c.name = name
        c.unverified = unverified
        let nowSec = Int64(Date().timeIntervalSince1970)
        let record = Threads.Record.said(mine: false, who: name, text: text, delivery: .sent, reason: nil, atSec: nowSec)
        let id = writeLocked(convo: c, record: record)
        c.messages.append(Message(id: id, mine: false, who: name, text: text, delivery: .sent, reason: nil, atSec: nowSec))
        c.lastAtSec = nowSec
        let seen = (showingKey == k)
        if !seen {
            p.unread += 1
            peopleMap[k] = p
        }
        let shouldNotify = !seen && !p.muted && !p.silent
        let writeIndex = indexer
        let writePeople = peopler
        let cbs = Array(listeners.values)
        lock.unlock()
        if listed { writeIndex?(by) }
        if !seen { writePeople?(by) }
        cbs.forEach { $0() }
        return shouldNotify
    }

    @discardableResult
    public func outgoing(by: String, peerKey: String, text: String) -> Int64 {
        lock.lock()
        let k = key(by, peerKey)
        let had = convos[k]
        let c = getOrCreateConvo(key: k, by: by, peer: peerKey, name: peerKey)
        let nowSec = Int64(Date().timeIntervalSince1970)
        let record = Threads.Record.said(mine: true, who: "me", text: text, delivery: .sending, reason: nil, atSec: nowSec)
        let id = writeLocked(convo: c, record: record)
        c.messages.append(Message(id: id, mine: true, who: "me", text: text, delivery: .sending, reason: nil, atSec: nowSec))
        c.lastAtSec = nowSec
        let writeIndex = indexer
        let cbs = Array(listeners.values)
        lock.unlock()
        if had == nil { writeIndex?(by) }
        cbs.forEach { $0() }
        return id
    }

    public func settle(by: String, peerKey: String, id: Int64, delivery: Delivery, reason: String?) {
        lock.lock()
        guard let c = convos[key(by, peerKey)] else {
            lock.unlock()
            return
        }
        let appendFn = appender
        let peer = c.peer
        if let idx = c.messages.firstIndex(where: { $0.id == id }) {
            let old = c.messages[idx]
            c.messages[idx] = Message(
                id: old.id,
                mine: old.mine,
                who: old.who,
                text: old.text,
                delivery: delivery,
                reason: reason,
                atSec: old.atSec
            )
        }
        let cbs = Array(listeners.values)
        lock.unlock()
        _ = appendFn?(by, peer, .settled(Threads.SettledRecord(id: id, delivery: delivery, reason: reason)))
        cbs.forEach { $0() }
    }

    // MARK: - Internals

    private func key(_ by: String, _ peerKey: String) -> String {
        "\(by)/\(peerKey)"
    }

    private func getOrCreateConvo(key k: String, by: String, peer: String, name: String) -> Convo {
        if let existing = convos[k] { return existing }
        let created = Convo(by: by, peer: peer, name: name)
        convos[k] = created
        convoOrder.append(k)
        return created
    }

    private func writeLocked(convo c: Convo, record: Threads.Record) -> Int64 {
        let id: Int64
        if let app = appender, let stored = app(c.by, c.peer, record) {
            id = stored
        } else {
            id = seq
            seq += 1
        }
        if !c.loaded {
            c.loaded = true
            c.before = (appender != nil && id > 0) ? id : nil
        }
        return id
    }

    private func snapshot(_ c: Convo) -> Thread {
        Thread(
            by: c.by,
            peerKey: c.peer,
            peerName: c.name,
            direct: c.direct,
            messages: c.messages,
            more: c.before != nil,
            unverified: c.unverified,
            unread: peopleMap[key(c.by, c.peer)]?.unread ?? 0,
            loaded: c.loaded,
            lastAtSec: c.lastAtSec
        )
    }
}
