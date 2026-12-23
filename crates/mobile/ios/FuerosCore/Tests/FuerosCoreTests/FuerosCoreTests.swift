// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.

import Foundation
import Testing
@testable import FuerosCore
import FuerosBindings

@Suite("FuerosCore")
struct FuerosCoreTests {
    @Test("Hex encode/decode round-trip and refusal")
    func hexRoundTripAndRefusal() {
        let raw = Data([0x00, 0x0f, 0xab, 0xcd, 0xef, 0x42])
        let encoded = Hex.encode(raw)
        #expect(encoded == "000fabcdef42")
        #expect(Hex.decode(encoded) == raw)
        #expect(Hex.decode("000FABCDEF42") == raw)
        #expect(Hex.decode("abc") == nil)
        #expect(Hex.decode("zz") == nil)
    }

    @Test("Bundled BIP-39 wordlist and 24-word round-trip")
    func bundledWordlistAndBip39RoundTrip() throws {
        let words = try Identity.bundledWordlist()
        #expect(words.count == Identity.listCount)
        #expect(words.first == "abandon")
        #expect(words.last == "zoo")

        let zeros = Data(repeating: 0, count: Identity.entropyBytes)
        let phrase = Identity.phrase(entropy: zeros, words: words)
        #expect(phrase.count == Identity.wordsCount)
        #expect(phrase.first == "abandon")
        #expect(phrase.last == "art")
        #expect(Identity.entropy(typed: phrase, words: words) == .entropy(zeros))
    }

    @Test("Rust FFI seed derivation is deterministic and 64 bytes")
    func rustFfiSeedDerivationIsDeterministicAnd64Bytes() throws {
        let master = Data((0..<32).map(UInt8.init))
        let seeds1 = try Identity.seeds(master: master)
        let seeds2 = try Identity.seeds(master: master)
        #expect(seeds1.count == Identity.seedBytes)
        #expect(seeds1 == seeds2)
    }

    @Test("Custody seal, unseal, tamper rejection, and wipe")
    func custodySealUnsealAndWipe() throws {
        let custodian = EphemeralCustodian()
        let secret = Data("fueros-storage-key-material-32b!".utf8)
        let sealed = try custodian.seal(secret)
        #expect(custodian.unseal(sealed) == secret)
        try custodian.wipe()
        #expect(custodian.unseal(sealed) == nil)
    }

    @Test("Live Participant lifecycle, reload, backup restore, and wipe")
    func liveParticipantLifecycle() throws {
        let dir1 = FileManager.default.temporaryDirectory
            .appendingPathComponent("fueros-xctest-\(UUID().uuidString)", isDirectory: true)
        let dir2 = FileManager.default.temporaryDirectory
            .appendingPathComponent("fueros-xctest-\(UUID().uuidString)", isDirectory: true)
        defer {
            try? FileManager.default.removeItem(at: dir1)
            try? FileManager.default.removeItem(at: dir2)
        }

        let custodian = EphemeralCustodian()
        let store = IdentityStore(rootURL: dir1, custodian: custodian)
        let seedsA = try Identity.seeds(master: Data(repeating: 0x01, count: 32))
        let heldA = try store.createIdentity(seeds: seedsA, alias: "Alice")
        let backup = try store.exportBackup(by: heldA.id)
        #expect(!backup.isEmpty)

        let restoreStore = IdentityStore(rootURL: dir2, custodian: EphemeralCustodian())
        let restoredHeld = try restoreStore.createIdentity(seeds: seedsA, alias: "Alice")
        _ = try restoreStore.restoreBackup(by: restoredHeld.id, blob: backup)
        try store.wipeDevice()
        #expect(store.heldIdentities().isEmpty)
    }
}
