// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Standalone host test runner for `FuerosCore` + `FuerosBindings` (`librhtn_ffi.a`).
// Runs with macOS Command Line Tools alone (`swift run FuerosCoreCheck`) without
// requiring `Xcode.app`'s `XCTest` or `Testing` frameworks.

import Foundation
import FuerosCore
import FuerosBindings

private struct Failure: Error, CustomStringConvertible {
    let description: String
}

private struct Runner {
    var passed = 0
    var failed = 0

    mutating func check(_ name: String, _ body: () throws -> Void) {
        do {
            try body()
            passed += 1
            print("PASS: \(name)")
        } catch {
            failed += 1
            fputs("FAIL: \(name): \(error)\n", stderr)
        }
    }
}

private func expect(_ condition: Bool, _ message: String) throws {
    if !condition {
        throw Failure(description: message)
    }
}

private var runner = Runner()

runner.check("hexRoundTripAndRefusal") {
    let raw = Data([0x00, 0x0f, 0xab, 0xcd, 0xef, 0x42])
    let encoded = Hex.encode(raw)
    try expect(encoded == "000fabcdef42", "encoded=\(encoded)")
    try expect(Hex.decode(encoded) == raw, "round-trip mismatch")
    try expect(Hex.decode("000FABCDEF42") == raw, "uppercase decode mismatch")
    try expect(Hex.decode("abc") == nil, "odd length must fail")
    try expect(Hex.decode("zz") == nil, "non-hex must fail")
}

runner.check("bundledWordlistAndBip39RoundTrip") {
    let words = try Identity.bundledWordlist()
    try expect(words.count == Identity.listCount, "count=\(words.count)")
    try expect(words.first == "abandon", "first=\(words.first ?? "")")
    try expect(words.last == "zoo", "last=\(words.last ?? "")")

    let zeros = Data(repeating: 0, count: Identity.entropyBytes)
    let phrase = Identity.phrase(entropy: zeros, words: words)
    try expect(phrase.count == Identity.wordsCount, "phrase count=\(phrase.count)")
    try expect(phrase.first == "abandon", "phrase first=\(phrase.first ?? "")")
    try expect(phrase.last == "art", "phrase last=\(phrase.last ?? "")")
    try expect(Identity.entropy(typed: phrase, words: words) == .entropy(zeros), "round-trip failed")

    var swapped = phrase
    swapped.swapAt(0, 23)
    guard case .refused(let whySwap) = Identity.entropy(typed: swapped, words: words),
          whySwap.contains("do not check") else {
        throw Failure(description: "swapped phrase was not refused on checksum")
    }

    var bad = phrase
    bad[2] = "notaword"
    guard case .refused(let whyBad) = Identity.entropy(typed: bad, words: words),
          whyBad.contains("3: notaword") else {
        throw Failure(description: "unknown word was not refused with 1-based position")
    }

    guard case .refused(let whyShort) = Identity.entropy(typed: Array(phrase.prefix(12)), words: words),
          whyShort.contains("12") else {
        throw Failure(description: "short phrase was not refused with word count")
    }
}

runner.check("rustFfiSeedDerivationIsDeterministicAnd64Bytes") {
    let master = Data((0..<32).map(UInt8.init))
    let seeds1 = try Identity.seeds(master: master)
    let seeds2 = try Identity.seeds(master: master)
    try expect(seeds1.count == Identity.seedBytes, "seedBytes=\(seeds1.count)")
    try expect(seeds1 == seeds2, "seed derivation not deterministic")

    var other = master
    other[0] ^= 0x01
    let seeds3 = try Identity.seeds(master: other)
    try expect(seeds3 != seeds1, "different master produced same seeds")
}

runner.check("aliasValidation") {
    try expect(Identity.aliasRefusal("   ") != nil, "blank alias must be refused")
    try expect(Identity.aliasRefusal("Alice") == nil, "normal alias refused")
    try expect(Identity.aliasRefusal(String(repeating: "a", count: 64)) == nil, "64-byte alias refused")
    try expect(Identity.aliasRefusal(String(repeating: "a", count: 65)) != nil, "65-byte alias must be refused")
}

runner.check("rhtnShellFfiLinkBuildingRoundTrip") {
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
    try expect(built != nil, "richBuildResourceLink returned nil")
    try expect(built?.contains("fueros://resource") == true, "unexpected link: \(built ?? "nil")")
}

print("FuerosCoreCheck: \(runner.passed) passed, \(runner.failed) failed")
if runner.failed > 0 {
    exit(1)
}
