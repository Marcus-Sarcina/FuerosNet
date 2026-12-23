// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

#if canImport(SwiftUI)
import Foundation
import Observation
import Security
import FuerosCore
import FuerosBindings

@MainActor
@Observable
public final class ShellModel {
    public let gateway: FuerosGateway

    public var place: Chrome.Place = .home
    public var heldIdentities: [Identities.Held] = []
    public var activeId: String?
    public var statusLine: String = "starting the kernel…"
    public var notices: [String] = []
    public var threads: [Front.Thread] = []
    public var unseenDirect: Int = 0
    public var subnets: [Identities.Owned<Subnet>] = []
    public var resources: [Identities.Owned<Resource>] = []
    public var instances: [Instance] = []
    public var boards: [String: [BoardThread]] = [:]
    public var presentingAttach = false
    public var presentingOperator = false
    public var presentingBackup = false
    public var presentingRotation = false
    public var mode: Palette.Mode = .dark
    public var scheme: Palette.Scheme = .standard
    public var identityColours: [String: UInt32] = [:]
    public var presentingAddIdentity = false
    public var errorBanner: String?

    private var frontObserver: UUID?
    private var modelObserver: UUID?

    public init(gateway: FuerosGateway) {
        self.gateway = gateway
        start()
    }

    public var theme: FuerosTheme {
        FuerosTheme(mode: mode, scheme: scheme)
    }

    public var activeHeld: Identities.Held? {
        guard let activeId else { return heldIdentities.first }
        return heldIdentities.first(where: { $0.id == activeId }) ?? heldIdentities.first
    }

    public func start() {
        do {
            _ = try gateway.openAll()
            gateway.wireThreads()
            refreshFromGateway()
            if heldIdentities.isEmpty {
                gateway.front.setStatus("no identity on this device")
            } else {
                gateway.front.setStatus("detached")
            }
        } catch {
            errorBanner = error.localizedDescription
        }

        frontObserver = gateway.front.observe { [weak self] in
            Task { @MainActor [weak self] in
                self?.refreshFromFront()
            }
        }
        modelObserver = gateway.model.watch { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.refreshFromModel()
            }
        }
        gateway.session.startAll()
    }

    public func refreshFromModel() {
        subnets = gateway.model.subnets
        resources = gateway.model.resources
        instances = gateway.model.instances
        boards = gateway.model.boards
    }

    public func refreshFromGateway() {
        heldIdentities = gateway.heldIdentities()
        activeId = gateway.activeId
        identityColours = Palette.assignIdentityColours(
            stored: identityColours,
            held: heldIdentities,
            scheme: scheme
        )
        refreshFromFront()
    }

    public func refreshFromFront() {
        statusLine = gateway.front.status()
        notices = gateway.front.notices()
        threads = gateway.front.threads()
        unseenDirect = gateway.front.unseen()
    }

    /// Generate 256 bits of random master entropy and return its 24-word phrase.
    public func generatePhrase() throws -> (entropy: Data, words: [String]) {
        var entropy = Data(count: Identity.entropyBytes)
        let status = entropy.withUnsafeMutableBytes { buf -> OSStatus in
            guard let base = buf.baseAddress else { return errSecParam }
            return SecRandomCopyBytes(kSecRandomDefault, Identity.entropyBytes, base)
        }
        guard status == errSecSuccess else {
            throw CustodyError.emptyRandomness
        }
        let wordlist = try Identity.bundledWordlist()
        let phrase = Identity.phrase(entropy: entropy, words: wordlist)
        return (entropy, phrase)
    }

    /// Create a new identity from 32-byte master entropy and an optional alias.
    public func createIdentity(masterEntropy: Data, alias: String) throws {
        if let refusal = Identity.aliasRefusal(alias) {
            throw IdentityStoreError.refusal(refusal)
        }
        let seeds = try Identity.seeds(master: masterEntropy)
        _ = try gateway.createIdentity(seeds: seeds, alias: alias)
        gateway.wireThreads()
        gateway.front.setStatus("detached")
        refreshFromGateway()
        place = .home
        presentingAddIdentity = false
    }

    /// Restore an identity from a typed 24-word BIP-39 phrase.
    public func restoreIdentity(typedPhrase: String, alias: String) throws {
        if let refusal = Identity.aliasRefusal(alias) {
            throw IdentityStoreError.refusal(refusal)
        }
        let wordlist = try Identity.bundledWordlist()
        let words = typedPhrase
            .split(whereSeparator: { $0.isWhitespace || $0.isNewline })
            .map(String.init)
        switch Identity.entropy(typed: words, words: wordlist) {
        case .refused(let why):
            throw IdentityStoreError.refusal(why)
        case .entropy(let master):
            try createIdentity(masterEntropy: master, alias: alias)
        }
    }

    public func chooseActive(_ id: String) {
        if gateway.chooseActive(id) {
            refreshFromGateway()
        }
    }

    public func removeIdentity(_ id: String) {
        do {
            try gateway.removeIdentity(id)
            refreshFromGateway()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    public func wipeDevice() {
        do {
            try gateway.wipeDevice()
            refreshFromGateway()
            place = .home
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    public func openThread(by: String, peerKey: String) {
        gateway.front.open(by: by, peerKey: peerKey)
        gateway.front.showing(by: by, peerKey: peerKey)
        place = .thread(id: peerKey, inSubnet: nil)
        refreshFromFront()
    }

    public func closeThread(by: String, peerKey: String) {
        gateway.front.hidden(by: by, peerKey: peerKey)
        place = .direct
        refreshFromFront()
    }

    public func sendDirect(by: String, peerKey: String, text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        gateway.session.send(by: by, to: peerKey, text: trimmed)
        refreshFromFront()
    }

    public func attachActive(nodeHex: String, address: String) {
        guard let by = activeId else { return }
        gateway.session.attach(by: by, nodeHex: nodeHex, address: address)
    }

    public func detachActive() {
        guard let by = activeId else { return }
        gateway.session.detach(by: by)
    }

    public func subnetOwner(for subnetId: String) -> Identities.Owned<Subnet>? {
        subnets.first { Hex.encode($0.row.id) == subnetId }
    }

    public func launchers(for by: String, subnetId: String) -> [Chrome.Launcher] {
        let owned = resources.filter { $0.by == by }.map(\.row)
        return owned
            .map {
                Chrome.Launcher(
                    node: Hex.encode($0.node),
                    resource: Hex.encode($0.resource),
                    name: $0.instance,
                    unseen: Int($0.waiting),
                    icon: $0.icon
                )
            }
            .sorted { $0.name.lowercased() < $1.name.lowercased() }
    }

    public func boardThreads(for by: String, subnetId: String) -> [BoardThread] {
        boards[Chrome.boardKey(by: by, subnet: subnetId)] ?? []
    }

    public func postBoardThread(
        by: String,
        subnetId: String,
        up: Int,
        down: Int,
        title: String,
        text: String,
        completion: @escaping @MainActor (String?) -> Void
    ) {
        gateway.session.postBoardThread(by: by, subnetHex: subnetId, up: up, down: down, title: title, text: text) { err in
            Task { @MainActor in
                completion(err)
            }
        }
    }

    public func navigateBack() {
        switch place {
        case .thread:
            place = .direct
        case .options, .meet, .subnetOptions, .resource:
            place = .home
        case .home, .subnet, .direct:
            place = .home
        }
    }
}
#endif
