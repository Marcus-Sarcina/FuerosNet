// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Multi-identity directory, act routing, and live `Participant` lifecycle —
// mirrors `crates/mobile/android/.../Identities.kt`.

import Foundation
import FuerosBindings

public enum Identities {
    public static let indexName = "identities"
    public static let activeName = "identity.active"
    public static let legacySeedsName = "seeds"
    public static let coloursName = "identity.colours"
    public static let boardPoolsName = "identity.boardpools"
    public static let legacyScope: String? = nil
    public static let anotherRowLabel = "<New Identity>"
    public static let poolChoicesMB: [Int64] = [10, 25, 50, 100, 250]

    /// One row paired with the identity keyhash that owns it.
    public struct Owned<T: Sendable>: Sendable {
        public let by: String
        public let row: T

        public init(by: String, row: T) {
            self.by = by
            self.row = row
        }
    }

    /// One identity held on this device.
    public struct Held: Equatable, Hashable, Sendable {
        public let id: String
        public let scope: String?
        public let alias: String?

        public init(id: String, scope: String?, alias: String?) {
            self.id = id
            self.scope = scope
            self.alias = alias
        }
    }

    /// What an identity is being asked to do.
    public enum Act: Equatable, Sendable {
        case viewing
        case withinSubnet
        case conversation
        case meeting
        case `operator`
        case attach
        case newThread
    }

    public enum Migration: Equatable, Sendable {
        case none
        case adopt(String)
    }

    /// Whether the act takes the active identity rather than any held one.
    public static func needsTheActive(_ act: Act) -> Bool {
        switch act {
        case .meeting, .operator, .attach, .newThread:
            return true
        case .viewing, .withinSubnet, .conversation:
            return false
        }
    }

    /// The per-identity storage scope name.
    public static func scopeFor(_ id: String) -> String { id }

    /// 64 lower-case hex digits — safe as a directory name.
    public static func names(_ id: String) -> Bool {
        guard id.utf8.count == 64 else { return false }
        return id.utf8.allSatisfy { ($0 >= 0x30 && $0 <= 0x39) || ($0 >= 0x61 && $0 <= 0x66) }
    }

    // MARK: - Index codec

    public static func encode(_ held: [Held]) -> Data {
        var lines = ""
        for h in held {
            guard names(h.id) else { continue }
            if let a = h.alias, a.contains("\n") { continue }
            lines += "\(h.id) \(h.scope ?? "-") \(h.alias ?? "")\n"
        }
        return Data(lines.utf8)
    }

    public static func decode(_ bytes: Data?) -> [Held] {
        guard let bytes, let text = String(data: bytes, encoding: .utf8) else { return [] }
        var out: [Held] = []
        var seen: Set<String> = []
        for rawLine in text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline) {
            let line = String(rawLine)
            if line.trimmingCharacters(in: .whitespaces).isEmpty { continue }
            guard let firstSpace = line.firstIndex(of: " ") else { continue }
            let id = String(line[..<firstSpace])
            guard names(id), !seen.contains(id) else { continue }
            let rest = line[line.index(after: firstSpace)...]
            let scopeStr: String
            let aliasStr: String
            if let secondSpace = rest.firstIndex(of: " ") {
                scopeStr = String(rest[..<secondSpace])
                aliasStr = String(rest[rest.index(after: secondSpace)...])
            } else {
                scopeStr = String(rest)
                aliasStr = ""
            }
            let scope: String? = (scopeStr == "-" || scopeStr.isEmpty) ? nil : scopeStr
            let alias: String? = aliasStr.isEmpty ? nil : aliasStr
            seen.insert(id)
            out.append(Held(id: id, scope: scope, alias: alias))
        }
        return out
    }

    // MARK: - Migration, active selection, labels, removal rules

    public static func migrated(hasLegacySeeds: Bool, legacyId: String?, index: [Held]) -> Migration {
        guard hasLegacySeeds, let legacyId, names(legacyId) else { return .none }
        if index.contains(where: { $0.id == legacyId }) { return .none }
        return .adopt(legacyId)
    }

    public static func active(held: [Held], saved: String?) -> String? {
        if let saved, held.contains(where: { $0.id == saved }) { return saved }
        return held.first?.id
    }

    public static func label(_ h: Held) -> String {
        if let a = h.alias, !a.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return a
        }
        return String(h.id.prefix(8))
    }

    public static func listed(held: [Held], active: String?) -> [String] {
        held.map { h in (h.id == active ? "● " : "") + label(h) } + [anotherRowLabel]
    }

    public static func adding(held: [Held], which: Int) -> Bool {
        which == held.count
    }

    public static func removable(held: [Held], id: String) -> String? {
        guard let target = held.first(where: { $0.id == id }) else {
            return "that identity is not on this device"
        }
        if held.count <= 1 {
            return "this is the only identity on this device; wiping the device is the other door"
        }
        if target.scope == legacyScope {
            return "this identity's storage is the device's own and cannot be taken away on its own"
        }
        return nil
    }

    public static func without(held: [Held], id: String) -> (remaining: [Held], scope: String?) {
        let scope = held.first(where: { $0.id == id })?.scope
        return (held.filter { $0.id != id }, scope)
    }

    public static func removes(label: String) -> String {
        "Remove \(label) from this device: its key, everything it signed or was " +
        "shown, and every capture sealed to it. The other identities here are " +
        "untouched. Nothing is sent anywhere and nobody is told, and the seed " +
        "phrase is the only way back."
    }

    public static func refusal(for act: Act) -> String? {
        switch act {
        case .meeting: return "No identity on this device to meet as."
        case .operator: return "No identity on this device to act as."
        default: return nil
        }
    }

    // MARK: - Board pool bounds (`light-client-requirements.md` §4.5)

    public static func boardPools(_ bytes: Data?) -> [String: Int64] {
        guard let bytes, let text = String(data: bytes, encoding: .utf8) else { return [:] }
        var out: [String: Int64] = [:]
        for rawLine in text.split(whereSeparator: \.isNewline) {
            let line = String(rawLine)
            guard let space = line.firstIndex(of: " ") else { continue }
            let id = String(line[..<space])
            let val = line[line.index(after: space)...].trimmingCharacters(in: .whitespaces)
            guard names(id), let n = Int64(val), n > 0 else { continue }
            out[id] = n
        }
        return out
    }

    public static func encodeBoardPools(_ pools: [String: Int64]) -> Data {
        let text = pools.keys.sorted().compactMap { id -> String? in
            guard names(id), let n = pools[id], n > 0 else { return nil }
            return "\(id) \(n)\n"
        }.joined()
        return Data(text.utf8)
    }

    public static func poolName(bytes: Int64) -> String {
        "\(bytes / (1024 * 1024)) MB"
    }

    // MARK: - Identity colours

    public static func colours(_ bytes: Data?) -> [String: UInt32] {
        guard let bytes, let text = String(data: bytes, encoding: .utf8) else { return [:] }
        var out: [String: UInt32] = [:]
        for rawLine in text.split(whereSeparator: \.isNewline) {
            let line = String(rawLine)
            guard let space = line.firstIndex(of: " ") else { continue }
            let id = String(line[..<space])
            let hex = line[line.index(after: space)...].trimmingCharacters(in: .whitespaces)
            guard names(id), hex.count == 6, let rgb = UInt32(hex, radix: 16) else { continue }
            out[id] = 0xFF00_0000 | rgb
        }
        return out
    }

    public static func encodeColours(_ colours: [String: UInt32]) -> Data {
        let text = colours.keys.sorted().compactMap { id -> String? in
            guard names(id), let c = colours[id] else { return nil }
            return String(format: "%@ %06x\n", id, c & 0x00FF_FFFF)
        }.joined()
        return Data(text.utf8)
    }
}

public enum IdentityStoreError: Error, LocalizedError, Sendable {
    case invalidSeedLength
    case custodyWriteFailed(String)
    case identityNotFound(String)
    case refusal(String)

    public var errorDescription: String? {
        switch self {
        case .invalidSeedLength: return "the kernel's seeds are 64 bytes"
        case .custodyWriteFailed(let what): return "custody refused to seal \(what)"
        case .identityNotFound(let id): return "identity \(id.prefix(8)) is not open"
        case .refusal(let why): return why
        }
    }
}

/// Manages all held identities and their live `rhtn_ffi.Participant` kernels
/// on one Apple device.
public final class IdentityStore: @unchecked Sendable {
    public let rootURL: URL
    public let custodian: KeyCustodian
    private let hooks: ShellHooks
    private let lock = NSLock()
    private var loaded: [String: Participant] = [:]
    private var _activeId: String?

    public init(
        rootURL: URL,
        custodian: KeyCustodian = KeychainCustodian(),
        hooks: ShellHooks = ShellHooks()
    ) {
        self.rootURL = rootURL
        self.custodian = custodian
        self.hooks = hooks
    }

    public var activeId: String? {
        lock.lock()
        defer { lock.unlock() }
        return _activeId
    }

    public func participant(for id: String) -> Participant? {
        lock.lock()
        defer { lock.unlock() }
        return loaded[id]
    }

    public func heldIdentities() -> [Identities.Held] {
        let device = AppleShell(rootURL: rootURL, scope: nil, custodian: custodian, hooks: hooks)
        return Identities.decode(device.unseal(name: Identities.indexName))
    }

    /// Create or restore an identity from 64-byte kernel seeds, seal them in
    /// its own scope, record it in the index, and start its live `Participant`.
    @discardableResult
    public func createIdentity(
        seeds: Data,
        alias: String? = nil,
        known: [Data] = []
    ) throws -> Identities.Held {
        guard seeds.count == Identity.seedBytes else {
            throw IdentityStoreError.invalidSeedLength
        }
        let id = try keyhashOfSeeds(seeds: seeds)
        guard Identities.names(id) else {
            throw IdentityStoreError.refusal("invalid keyhash returned by kernel")
        }
        let scope = Identities.scopeFor(id)
        let own = AppleShell(rootURL: rootURL, scope: scope, custodian: custodian, hooks: hooks)
        guard own.seal(name: Identities.legacySeedsName, bytes: seeds) else {
            throw IdentityStoreError.custodyWriteFailed("seeds")
        }

        let trimmedAlias = alias?.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanAlias = (trimmedAlias?.isEmpty == false) ? trimmedAlias : nil
        let entry = Identities.Held(id: id, scope: scope, alias: cleanAlias)

        let device = AppleShell(rootURL: rootURL, scope: nil, custodian: custodian, hooks: hooks)
        var index = Identities.decode(device.unseal(name: Identities.indexName))
        if let idx = index.firstIndex(where: { $0.id == id }) {
            index[idx] = entry
        } else {
            index.append(entry)
        }
        guard device.seal(name: Identities.indexName, bytes: Identities.encode(index)) else {
            throw IdentityStoreError.custodyWriteFailed("identities index")
        }

        let participant = try Participant.start(
            seeds: seeds,
            known: known,
            platform: own.makePlatform()
        )
        lock.lock()
        loaded[id] = participant
        _activeId = id
        lock.unlock()
        _ = device.seal(name: Identities.activeName, bytes: Data(id.utf8))
        return entry
    }

    /// Open every identity recorded in the device index (performing any
    /// unfinished crash-interrupted rotation first).
    @discardableResult
    public func openAll(known: [Data] = []) throws -> [Identities.Held] {
        let device = AppleShell(rootURL: rootURL, scope: nil, custodian: custodian, hooks: hooks)
        let index = Identities.decode(device.unseal(name: Identities.indexName))
        for h in index {
            if let p = try openHeld(h, known: known) {
                lock.lock()
                loaded[h.id] = p
                lock.unlock()
            }
        }
        let savedActive = device.unseal(name: Identities.activeName)
            .flatMap { String(data: $0, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) }
        let chosen = Identities.active(held: index, saved: savedActive)
        lock.lock()
        _activeId = chosen
        lock.unlock()
        return index
    }

    /// Choose which held identity acts for meetings and operator actions.
    @discardableResult
    public func chooseActive(_ id: String) -> Bool {
        let index = heldIdentities()
        guard index.contains(where: { $0.id == id }) else { return false }
        let device = AppleShell(rootURL: rootURL, scope: nil, custodian: custodian, hooks: hooks)
        guard device.seal(name: Identities.activeName, bytes: Data(id.utf8)) else { return false }
        lock.lock()
        _activeId = id
        lock.unlock()
        return true
    }

    /// Export an encrypted backup envelope for `id` (`rhtn_client::backup`).
    public func exportBackup(by id: String) throws -> Data {
        guard let p = participant(for: id) else {
            throw IdentityStoreError.identityNotFound(id)
        }
        return try p.exportBackup()
    }

    /// Restore an encrypted backup envelope into `id`.
    public func restoreBackup(by id: String, blob: Data) throws -> Restored {
        guard let p = participant(for: id) else {
            throw IdentityStoreError.identityNotFound(id)
        }
        return try p.restoreBackup(blob: blob)
    }

    /// Read the sealed 64-byte seeds of `id` for signing a linked `Recovery`
    /// during key rotation (`design §9.0`). Caller should zeroize after use.
    public func heldSeedsForRotation(for id: String) -> Data? {
        guard let held = heldIdentities().first(where: { $0.id == id }) else { return nil }
        let own = AppleShell(rootURL: rootURL, scope: held.scope, custodian: custodian, hooks: hooks)
        guard let seeds = own.unseal(name: Identities.legacySeedsName),
              seeds.count == Identity.seedBytes else {
            return nil
        }
        return seeds
    }

    /// Begin a crash-safe linked key rotation into a new identity (`design §9.0`,
    /// PRD-03): seals `markPrior`, `markNew`, and `markSucceeds` in the new
    /// identity's scope, adds it to the index, and performs the rotation immediately.
    @discardableResult
    public func beginRotation(
        newSeeds: Data,
        priorSeeds: Data,
        known: [Data] = []
    ) throws -> String {
        guard newSeeds.count == Identity.seedBytes, priorSeeds.count == Identity.seedBytes else {
            throw IdentityStoreError.invalidSeedLength
        }
        let newId = try keyhashOfSeeds(seeds: newSeeds)
        let priorId = try keyhashOfSeeds(seeds: priorSeeds)
        guard Identities.names(newId), Identities.names(priorId), newId != priorId else {
            throw IdentityStoreError.refusal("new and prior identities must be distinct valid keys")
        }

        let scope = Identities.scopeFor(newId)
        let own = AppleShell(rootURL: rootURL, scope: scope, custodian: custodian, hooks: hooks)
        guard own.seal(name: Rotation.markPrior, bytes: priorSeeds) else {
            throw IdentityStoreError.custodyWriteFailed("rotation.prior")
        }
        guard own.seal(name: Rotation.markNew, bytes: newSeeds) else {
            own.forget(name: Rotation.markPrior)
            throw IdentityStoreError.custodyWriteFailed("rotation.new")
        }
        _ = own.seal(name: Rotation.markSucceeds, bytes: Data(priorId.utf8))

        let device = AppleShell(rootURL: rootURL, scope: nil, custodian: custodian, hooks: hooks)
        var index = Identities.decode(device.unseal(name: Identities.indexName))
        let entry = Identities.Held(id: newId, scope: scope, alias: nil)
        if !index.contains(where: { $0.id == newId }) {
            index.append(entry)
            guard device.seal(name: Identities.indexName, bytes: Identities.encode(index)) else {
                own.forget(name: Rotation.markNew)
                own.forget(name: Rotation.markPrior)
                own.forget(name: Rotation.markSucceeds)
                throw IdentityStoreError.custodyWriteFailed("identities index")
            }
        }

        if let p = try openHeld(entry, known: known) {
            lock.lock()
            loaded[newId] = p
            _activeId = newId
            lock.unlock()
            _ = device.seal(name: Identities.activeName, bytes: Data(newId.utf8))
        }
        return newId
    }

    /// Remove one non-legacy, non-sole identity and delete its scoped directory.
    public func removeIdentity(_ id: String) throws {
        let index = heldIdentities()
        if let reason = Identities.removable(held: index, id: id) {
            throw IdentityStoreError.refusal(reason)
        }
        let (remaining, scope) = Identities.without(held: index, id: id)
        let device = AppleShell(rootURL: rootURL, scope: nil, custodian: custodian, hooks: hooks)
        guard device.seal(name: Identities.indexName, bytes: Identities.encode(remaining)) else {
            throw IdentityStoreError.custodyWriteFailed("identities index")
        }
        lock.lock()
        loaded.removeValue(forKey: id)
        if _activeId == id {
            _activeId = remaining.first?.id
        }
        let nextActive = _activeId
        lock.unlock()
        if let nextActive {
            _ = device.seal(name: Identities.activeName, bytes: Data(nextActive.utf8))
        }
        if let scope {
            let scopedDir = rootURL
                .appendingPathComponent(AppleShell.kernelDirName, isDirectory: true)
                .appendingPathComponent(scope, isDirectory: true)
            try? FileManager.default.removeItem(at: scopedDir)
        }
    }

    /// Wipe every identity, delete `<root>/kernel`, and destroy the at-rest key.
    public func wipeDevice() throws {
        lock.lock()
        loaded.removeAll()
        _activeId = nil
        lock.unlock()
        let kernelDir = rootURL.appendingPathComponent(AppleShell.kernelDirName, isDirectory: true)
        if FileManager.default.fileExists(atPath: kernelDir.path) {
            try FileManager.default.removeItem(at: kernelDir)
        }
        try custodian.wipe()
    }

    // MARK: - Internals

    private func openHeld(_ h: Identities.Held, known: [Data]) throws -> Participant? {
        let own = AppleShell(rootURL: rootURL, scope: h.scope, custodian: custodian, hooks: hooks)
        let seeds = own.unseal(name: Identities.legacySeedsName)
        let markNew = own.unseal(name: Rotation.markNew)
        switch Rotation.start(hasSeeds: seeds?.count == Identity.seedBytes, hasMark: markNew?.count == Identity.seedBytes) {
        case .unstarted:
            return nil
        case .ordinary:
            guard let seeds else { return nil }
            return try Participant.start(seeds: seeds, known: known, platform: own.makePlatform())
        case .rotate:
            guard let fresh = markNew else { return nil }
            guard let prior = own.unseal(name: Rotation.markPrior), prior.count == Identity.seedBytes else {
                own.forget(name: Rotation.markNew)
                guard let seeds else { return nil }
                return try Participant.start(seeds: seeds, known: known, platform: own.makePlatform())
            }
            let p = try Participant.rotating(
                seeds: fresh,
                priorSeeds: prior,
                backup: nil,
                known: known,
                platform: own.makePlatform()
            )
            guard own.seal(name: Identities.legacySeedsName, bytes: fresh) else {
                throw IdentityStoreError.custodyWriteFailed("rotated seeds")
            }
            own.forget(name: Rotation.markPrior)
            own.forget(name: Rotation.markNew)
            return p
        }
    }
}
