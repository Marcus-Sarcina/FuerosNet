// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Per-identity kernel event loop, serving-node attach/detach, DM send, and
// board posting — mirrors `crates/mobile/android/.../Attachments.kt`.

import Foundation
import FuerosBindings

/// Drives `Participant.nextEvent(timeoutMs:)` loops for every open identity,
/// routes incoming payloads into `Front`, refreshes `ModelStore` on `Event.changed`,
/// and executes async attach/detach/send/board operations off the main thread.
public final class SessionLoop: @unchecked Sendable {
    /// Backoff schedule for automatic reattach attempts (seconds; last repeats).
    public static let reattachBackoffSeconds: [UInt64] = [15, 30, 60, 120, 300]

    private let store: IdentityStore
    private let front: Front
    private let model: ModelStore
    private let lock = NSLock()
    private var runningIds: Set<String> = []
    private var stopped = false
    private let queue = DispatchQueue(label: "com.comptus.fueros.session", qos: .userInitiated, attributes: .concurrent)

    public init(store: IdentityStore, front: Front, model: ModelStore) {
        self.store = store
        self.front = front
        self.model = model
    }

    /// Start background event loops for every currently open identity.
    public func startAll() {
        lock.lock()
        stopped = false
        lock.unlock()
        for h in store.heldIdentities() {
            start(for: h.id)
        }
        queue.async { [store, model] in
            model.refreshAll(from: store)
        }
    }

    /// Start the event loop for one identity if not already running.
    public func start(for id: String) {
        guard let participant = store.participant(for: id) else { return }
        lock.lock()
        if stopped || runningIds.contains(id) {
            lock.unlock()
            return
        }
        runningIds.insert(id)
        lock.unlock()

        queue.async { [weak self] in
            self?.runLoop(id: id, participant: participant)
        }
    }

    /// Stop all event loops cleanly (used on shutdown or device wipe).
    public func stopAll() {
        lock.lock()
        stopped = true
        runningIds.removeAll()
        lock.unlock()
    }

    // MARK: - Actions (off caller thread)

    /// Attach `by` to a serving node at `address` (`host:port`), sweeping all
    /// non-infrastructure contacts.
    public func attach(by id: String, nodeHex: String, address: String) {
        guard let p = store.participant(for: id) else {
            front.note("· no kernel yet")
            return
        }
        guard let cleanNode = Attach.node(nodeHex),
              let nodeBytes = Hex.decode(cleanNode),
              let cleanAddr = Attach.address(address) else {
            front.note("· not a node and an address: \(nodeHex.prefix(8))… at \(address)")
            return
        }

        queue.async { [weak self] in
            guard let self else { return }
            let population = p.contacts()
                .filter { $0.how != .infra }
                .map(\.keyhash)
            do {
                let attached = try p.attach(serving: nodeBytes, addresses: [cleanAddr], population: population)
                self.front.note("· attached to \(cleanNode.prefix(8))… at \(cleanAddr); \(attached.queued) queued there.")
                self.updateConnection(by: id, connection: .attached(serving: nodeBytes, primary: attached.primary))
                self.model.refreshAll(from: self.store)
            } catch {
                self.front.note("· attach refused: \(error)")
                self.updateConnection(by: id, connection: .detached)
            }
        }
    }

    /// Cleanly detach `by` from its serving node so the node begins queuing.
    public func detach(by id: String) {
        guard let p = store.participant(for: id) else {
            front.note("· no kernel yet")
            return
        }
        queue.async { [weak self] in
            guard let self else { return }
            do {
                try p.detach()
                self.front.note("· detached. Nothing is queued for this device from here.")
                self.updateConnection(by: id, connection: .detached)
            } catch {
                self.front.note("· detach refused: \(error)")
            }
        }
    }

    /// Send an application DM to `toHex` as the identity `by` that holds the thread.
    public func send(by id: String, to toHex: String, text: String) {
        guard let p = store.participant(for: id) else {
            front.note("· that identity is not open on this device")
            return
        }
        guard let toBytes = Hex.decode(toHex), toBytes.count == 32 else {
            front.note("· not a party to send to: \(toHex.prefix(8))…")
            return
        }
        let msgId = front.outgoing(by: id, peerKey: toHex, text: text)
        queue.async { [weak self] in
            guard let self else { return }
            do {
                try p.send(to: toBytes, kind: kindApplication(), bytes: Data(text.utf8))
                self.front.settle(by: id, peerKey: toHex, id: msgId, delivery: .sent, reason: nil)
            } catch {
                self.front.settle(by: id, peerKey: toHex, id: msgId, delivery: .unsent, reason: "\(error)")
            }
        }
    }

    /// Post a new board thread in `subnetHex` with reach `+up/-down`.
    public func postBoardThread(
        by id: String,
        subnetHex: String,
        up: Int,
        down: Int,
        title: String,
        text: String,
        completion: (@Sendable (String?) -> Void)? = nil
    ) {
        guard let p = store.participant(for: id),
              let subnetBytes = Hex.decode(subnetHex), subnetBytes.count == 32 else {
            completion?("identity or subnet unavailable")
            return
        }
        queue.async { [weak self] in
            guard let self else { return }
            do {
                try p.boardPost(
                    subnet: subnetBytes,
                    up: UInt32(max(0, up)),
                    down: UInt32(max(0, down)),
                    title: title,
                    text: text
                )
                self.model.refresh(nouns: [.board], from: self.store)
                completion?(nil)
            } catch {
                completion?("\(error)")
            }
        }
    }

    // MARK: - Event loop

    private func isRunning(_ id: String) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return !stopped && runningIds.contains(id)
    }

    private func runLoop(id: String, participant: Participant) {
        while isRunning(id) {
            guard let event = participant.nextEvent(timeoutMs: 250) else {
                continue
            }
            handle(event: event, by: id)
        }
    }

    private func handle(event: Event, by id: String) {
        switch event {
        case .connection(let conn):
            updateConnection(by: id, connection: conn)
        case .changed(let nouns):
            model.refresh(nouns: Set(nouns), from: store)
        case .payload(let from, let kind, let bytes):
            guard kind == kindApplication() else { return }
            let peerHex = Hex.encode(from)
            let name = model.aliases[peerHex] ?? String(peerHex.prefix(8))
            let text = String(data: bytes, encoding: .utf8) ?? "<binary \(bytes.count) B>"
            _ = front.incoming(by: id, peerKey: peerHex, name: name, text: text, unverified: false)
        case .unverified(let from, let alias, let kind, let bytes):
            guard kind == kindApplication() else { return }
            let peerHex = Hex.encode(from)
            let name = alias.isEmpty ? String(peerHex.prefix(8)) : alias
            let text = String(data: bytes, encoding: .utf8) ?? "<binary \(bytes.count) B>"
            _ = front.incoming(by: id, peerKey: peerHex, name: name, text: text, unverified: true)
        case .responseCopy, .late:
            break
        default:
            break
        }
    }

    private func updateConnection(by id: String, connection: Connection) {
        model.setConnection(by: id, connection: connection)
        guard store.activeId == id else { return }
        switch connection {
        case .attached(let node, let addr):
            front.setStatus("attached to \(Hex.encode(node).prefix(8))… at \(addr)")
            front.setProvisioned(true)
        case .detached:
            front.setStatus("detached")
        case .lost:
            front.setStatus("lost — reattaching")
        default:
            front.setStatus("detached")
        }
    }
}
