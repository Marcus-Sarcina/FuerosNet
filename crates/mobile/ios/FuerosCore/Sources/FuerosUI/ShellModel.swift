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
    public var mode: Palette.Mode = .dark
    public var scheme: Palette.Scheme = .standard
    public var identityColours: [String: UInt32] = [:]
    public var presentingAddIdentity = false
    public var errorBanner: String?

    private var frontObserver: UUID?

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
        let msgId = gateway.front.outgoing(by: by, peerKey: peerKey, text: trimmed)
        // Without a live serving-node session attached yet, record honest refusal.
        gateway.front.settle(
            by: by,
            peerKey: peerKey,
            id: msgId,
            delivery: .unsent,
            reason: "detached from serving node"
        )
        refreshFromFront()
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
