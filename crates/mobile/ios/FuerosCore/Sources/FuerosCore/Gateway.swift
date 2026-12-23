// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// High-level process-wide gateway over `IdentityStore` and `rhtn_ffi.Participant`
// — mirrors the non-UI surface of `crates/mobile/android/.../Gateway.kt`.

import Foundation
import FuerosBindings

/// Process-owned gateway bridging the SwiftUI shell and `rhtn-ffi` kernels.
public final class FuerosGateway: @unchecked Sendable {
    public let store: IdentityStore
    public let front: Front
    public let model: ModelStore
    public let session: SessionLoop

    public init(
        rootURL: URL,
        custodian: KeyCustodian = KeychainCustodian(),
        hooks: ShellHooks = ShellHooks(),
        front: Front = Front(),
        model: ModelStore = ModelStore()
    ) {
        self.store = IdentityStore(rootURL: rootURL, custodian: custodian, hooks: hooks)
        self.front = front
        self.model = model
        self.session = SessionLoop(store: self.store, front: self.front, model: self.model)
    }

    /// Wire `front`'s persistence callbacks to each loaded identity's sealed
    /// `rhtn_ffi.Participant` thread store, and restore saved indices and people.
    public func wireThreads() {
        let storeRef = self.store
        let frontRef = self.front
        front.appender = { by, peer, record in
            guard let p = storeRef.participant(for: by) else { return nil }
            return Threads(participant: p).append(peer: peer, record: record)
        }
        front.indexer = { by in
            guard let p = storeRef.participant(for: by) else { return }
            Threads(participant: p).writeIndex(frontRef.entries(by: by))
        }
        front.loader = { by, peer, before, pending in
            guard let p = storeRef.participant(for: by) else { return nil }
            return Threads(participant: p).page(peer: peer, before: before, pending: pending)
        }
        front.peopler = { by in
            guard let p = storeRef.participant(for: by) else { return }
            Threads(participant: p).writePeople(frontRef.people(by: by))
        }
        for h in store.heldIdentities() {
            guard let p = store.participant(for: h.id) else { continue }
            let t = Threads(participant: p)
            front.restore(by: h.id, entries: t.index())
            front.restorePeople(by: h.id, held: t.people())
        }
    }

    public var activeId: String? { store.activeId }

    public func heldIdentities() -> [Identities.Held] {
        store.heldIdentities()
    }

    @discardableResult
    public func openAll(known: [Data] = []) throws -> [Identities.Held] {
        try store.openAll(known: known)
    }

    @discardableResult
    public func createIdentity(
        seeds: Data,
        alias: String? = nil,
        known: [Data] = []
    ) throws -> Identities.Held {
        try store.createIdentity(seeds: seeds, alias: alias, known: known)
    }

    @discardableResult
    public func chooseActive(_ id: String) -> Bool {
        store.chooseActive(id)
    }

    public func removeIdentity(_ id: String) throws {
        try store.removeIdentity(id)
    }

    public func wipeDevice() throws {
        try store.wipeDevice()
    }

    // MARK: - Intake & Cards (`wire-format.md` §2.4)

    public func ownCard(by id: String) -> Data? {
        guard let p = store.participant(for: id) else { return nil }
        return try? p.ownCard()
    }

    public func takeIntake(by id: String, bytes: Data) -> String {
        guard let p = store.participant(for: id) else {
            return "the kernel is not running"
        }
        do {
            let took = try p.takeIntake(bytes: bytes)
            return "took \(took.kind): \(Hex.encode(took.who).prefix(8))"
        } catch let err as Refused {
            return "that code is not one of these: \(err)"
        } catch {
            return "that code is not one of these: \(error.localizedDescription)"
        }
    }

    // MARK: - Profiles & Utilities

    public func requestProfiles(by id: String) {
        guard let p = store.participant(for: id) else { return }
        _ = try? p.requestProfiles()
    }

    public func answerUtility(by id: String, askId: UInt64, outcome: UtilityOutcome) -> ResourceAnswer? {
        guard let p = store.participant(for: id) else { return nil }
        return try? p.answerUtility(id: askId, outcome: outcome)
    }

    // MARK: - Operator keys & store (`light-client-requirements.md` §10)

    public func hostControlPublicKey(by id: String) -> String? {
        guard let p = store.participant(for: id) else { return nil }
        return try? p.hostControlPublicKey()
    }

    public func hostRunnerAuthorizedLine(by id: String) -> String? {
        guard let p = store.participant(for: id) else { return nil }
        return try? p.hostRunnerAuthorizedLine()
    }

    public func operatorInstances(by id: String) -> [OperatorInstance] {
        guard let p = store.participant(for: id) else { return [] }
        return p.operatorInstances()
    }

    /// Whether `id` roots no subnet yet (`Abort::Unassigned`).
    public func isUnassigned(by id: String) -> Bool {
        guard let p = store.participant(for: id) else { return false }
        do {
            _ = try p.endpointRecord(subnet: nil, points: [], counter: 1)
            return false
        } catch {
            return String(describing: error).contains("Unassigned")
        }
    }

    /// Encode a `NetworkPoint` from `host:port`, optional ASN, and optional zone.
    public static func encodeNetworkPoint(
        hostPort: String,
        asn: UInt64? = nil,
        zone: String? = nil
    ) -> Data? {
        guard let colon = hostPort.lastIndex(of: ":") else { return nil }
        let host = String(hostPort[..<colon])
        let portStr = String(hostPort[hostPort.index(after: colon)...])
        guard !host.isEmpty, let port = UInt16(portStr) else { return nil }
        let cleanZone = zone?.trimmingCharacters(in: .whitespacesAndNewlines)
        return try? networkPoint(
            host: host,
            port: port,
            asn: asn,
            zone: (cleanZone?.isEmpty == false) ? cleanZone : nil
        )
    }
}
