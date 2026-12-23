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

        // Standard BIP-39 all-zero 256-bit entropy vector.
        let zeros = Data(repeating: 0, count: Identity.entropyBytes)
        let phrase = Identity.phrase(entropy: zeros, words: words)
        #expect(phrase.count == Identity.wordsCount)
        #expect(phrase.first == "abandon")
        #expect(phrase.last == "art")
        #expect(Identity.entropy(typed: phrase, words: words) == .entropy(zeros))

        // Swapping two words fails checksum.
        var swapped = phrase
        swapped.swapAt(0, 23)
        if case .refused(let why) = Identity.entropy(typed: swapped, words: words) {
            #expect(why.contains("do not check"))
        } else {
            Issue.record("swapped phrase must be refused")
        }

        // Unknown word reports 1-based position.
        var bad = phrase
        bad[2] = "notaword"
        if case .refused(let why) = Identity.entropy(typed: bad, words: words) {
            #expect(why.contains("3: notaword"))
        } else {
            Issue.record("unknown word must be refused")
        }

        // Wrong word count reports count.
        if case .refused(let why) = Identity.entropy(typed: Array(phrase.prefix(12)), words: words) {
            #expect(why.contains("12"))
        } else {
            Issue.record("short phrase must be refused")
        }
    }

    @Test("Rust FFI seed derivation is deterministic and 64 bytes")
    func rustFfiSeedDerivationIsDeterministicAnd64Bytes() throws {
        let master = Data((0..<32).map(UInt8.init))
        let seeds1 = try Identity.seeds(master: master)
        let seeds2 = try Identity.seeds(master: master)
        #expect(seeds1.count == Identity.seedBytes)
        #expect(seeds1 == seeds2)

        var other = master
        other[0] ^= 0x01
        #expect(try Identity.seeds(master: other) != seeds1)
    }

    @Test("Alias validation enforces 1..=64 UTF-8 bytes")
    func aliasValidation() {
        #expect(Identity.aliasRefusal("   ") != nil)
        #expect(Identity.aliasRefusal("Alice") == nil)
        #expect(Identity.aliasRefusal(String(repeating: "a", count: 64)) == nil)
        #expect(Identity.aliasRefusal(String(repeating: "a", count: 65)) != nil)
    }

    @Test("rhtn_shell FFI resource link builder round-trip")
    func rhtnShellFfiLinkBuildingRoundTrip() {
        let node = String(repeating: "a", count: 64)
        let resource = String(repeating: "b", count: 64)
        let built = richBuildResourceLink(
            link: ResourceLink(
                node: node,
                resource: resource,
                path: "/hello",
                subnet: nil,
                label: "Commons",
                mime: nil
            )
        )
        #expect(built != nil)
        #expect(built?.contains("fueros://resource") == true)
    }
}
