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

private func makeTempDir() throws -> URL {
    let url = FileManager.default.temporaryDirectory
        .appendingPathComponent("fueros-core-test-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    return url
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

runner.check("custodySealUnsealTamperAndWipe") {
    let custodian = EphemeralCustodian()
    let secret = Data("fueros-storage-key-material-32b!".utf8)
    let sealed = try custodian.seal(secret)
    try expect(sealed != secret, "sealed must differ from plaintext")
    try expect(custodian.unseal(sealed) == secret, "unseal failed")

    var tampered = sealed
    tampered[tampered.count - 1] ^= 0xFF
    try expect(custodian.unseal(tampered) == nil, "tampered ciphertext must fail authentication")

    try custodian.wipe()
    try expect(custodian.unseal(sealed) == nil, "wiped custodian must not unseal prior blobs")
}

runner.check("appleShellStorageAtomicAppendAndRangedRead") {
    let dir = try makeTempDir()
    defer { try? FileManager.default.removeItem(at: dir) }

    let shell = AppleShell(rootURL: dir, scope: nil, custodian: EphemeralCustodian())
    try expect(shell.write(name: "dm/index", bytes: Data("hello".utf8)), "write failed")
    try expect(shell.read(name: "dm/index") == Data("hello".utf8), "read mismatch")
    try expect(shell.append(name: "dm/index", bytes: Data(" world".utf8)), "append failed")
    try expect(shell.size(name: "dm/index") == 11, "size mismatch")
    try expect(shell.readAt(name: "dm/index", at: 6, len: 5) == Data("world".utf8), "readAt mismatch")
    try expect(shell.readAt(name: "dm/index", at: 8, len: 5) == nil, "out-of-bounds readAt must return nil")

    let key = Data(repeating: 0x42, count: 32)
    try expect(shell.key() == nil, "initial custody key must be nil")
    try expect(shell.keep(key: key), "keep key failed")
    try expect(shell.key() == key, "custody key round-trip failed")
    try expect(shell.unsealed() == false, "AppleShell must not report unsealed")
    try expect(shell.fill(n: 32).count == 32, "Random.fill(32) failed")
}

runner.check("identitiesPureModelAndRotationRules") {
    let id1 = String(repeating: "a", count: 64)
    let id2 = String(repeating: "b", count: 64)
    let h1 = Identities.Held(id: id1, scope: nil, alias: "Alice Smith")
    let h2 = Identities.Held(id: id2, scope: id2, alias: nil)

    let decoded = Identities.decode(Identities.encode([h1, h2]))
    try expect(decoded == [h1, h2], "index codec mismatch")
    try expect(Identities.label(h1) == "Alice Smith", "alias label mismatch")
    try expect(Identities.label(h2) == "bbbbbbbb", "keyhash fallback label mismatch")
    try expect(Identities.active(held: [h1, h2], saved: id2) == id2, "saved active mismatch")
    try expect(Identities.active(held: [h1, h2], saved: "missing") == id1, "fallback active mismatch")

    try expect(Identities.removable(held: [h1], id: id1) != nil, "sole identity must not be removable")
    try expect(Identities.removable(held: [h1, h2], id: id1) != nil, "legacy scope must not be removable")
    try expect(Identities.removable(held: [h1, h2], id: id2) == nil, "scoped non-sole identity must be removable")

    try expect(Identities.needsTheActive(.meeting) == true, "meeting needs active")
    try expect(Identities.needsTheActive(.withinSubnet) == false, "withinSubnet is concurrent")
    try expect(Rotation.start(hasSeeds: true, hasMark: true) == .rotate, "mark must outrank seeds")
    try expect(Rotation.start(hasSeeds: true, hasMark: false) == .ordinary, "seeds without mark is ordinary")
    try expect(Rotation.start(hasSeeds: false, hasMark: false) == .unstarted, "empty is unstarted")
    try expect(Rotation.name(keyhash: id1, alias: nil) == "aaaaaaaa…", "PRD-14 fallback mismatch")
}

runner.check("attachAndBootstrapCodecs") {
    let validNode = String(repeating: "ab", count: 32)
    try expect(Attach.node("0x" + validNode.uppercased()) == validNode, "Attach.node failed")
    try expect(Attach.node("short") == nil, "short node must be rejected")
    try expect(Attach.address("143.244.153.24:7431") == "143.244.153.24:7431", "IPv4 failed")
    try expect(Attach.address("[::1]:7431") == "[::1]:7431", "IPv6 failed")
    try expect(Attach.address("example.com:7431") == nil, "hostname must be rejected")

    let me = Data(repeating: 0x11, count: 32)
    let subnet = String(repeating: "22", count: 32)
    let payload = Bootstrap.encode(
        me: me,
        kind: 1,
        peering: true,
        subnetHex: subnet,
        ownAlias: "Marcus",
        subnetAlias: "Fueros"
    )
    let decoded = Bootstrap.decode(payload)
    try expect(decoded?.me == Hex.encode(me), "bootstrap me mismatch")
    try expect(decoded?.kind == 1, "bootstrap kind mismatch")
    try expect(decoded?.peering == true, "bootstrap peering mismatch")
    try expect(decoded?.subnet == subnet, "bootstrap subnet mismatch")
    try expect(decoded?.alias == "Marcus", "bootstrap alias mismatch")
    try expect(decoded?.subnetAlias == "Fueros", "bootstrap subnetAlias mismatch")
}

runner.check("liveParticipantLifecycleReloadBackupAndWipe") {
    let dir1 = try makeTempDir()
    let dir2 = try makeTempDir()
    defer {
        try? FileManager.default.removeItem(at: dir1)
        try? FileManager.default.removeItem(at: dir2)
    }

    let custodian = EphemeralCustodian()
    let store = IdentityStore(rootURL: dir1, custodian: custodian)

    let seedsA = try Identity.seeds(master: Data(repeating: 0x01, count: 32))
    let seedsB = try Identity.seeds(master: Data(repeating: 0x02, count: 32))

    let heldA = try store.createIdentity(seeds: seedsA, alias: "Alice")
    let heldB = try store.createIdentity(seeds: seedsB, alias: "Bob")

    try expect(Identities.names(heldA.id), "heldA id invalid")
    try expect(heldA.id != heldB.id, "distinct masters must yield distinct IDs")
    try expect(store.activeId == heldB.id, "latest created identity should be active")
    try expect(store.participant(for: heldA.id) != nil, "Participant A not loaded")
    try expect(store.participant(for: heldB.id) != nil, "Participant B not loaded")

    // Export an encrypted backup from Participant A.
    let backupBlob = try store.exportBackup(by: heldA.id)
    try expect(!backupBlob.isEmpty, "backup blob must be non-empty")

    // Reopen from disk in a fresh IdentityStore using the same custodian.
    let reopened = IdentityStore(rootURL: dir1, custodian: custodian)
    let reloaded = try reopened.openAll()
    try expect(reloaded.count == 2, "expected 2 reloaded identities, got \(reloaded.count)")
    try expect(reopened.activeId == heldB.id, "reloaded activeId mismatch")
    try expect(reopened.participant(for: heldA.id) != nil, "reloaded Participant A missing")

    // Remove Bob, then verify removing sole remaining Alice is refused.
    try reopened.removeIdentity(heldB.id)
    try expect(reopened.heldIdentities().count == 1, "Bob was not removed")
    try expect(reopened.activeId == heldA.id, "activeId should fall back to Alice")
    var soleRefused = false
    do {
        try reopened.removeIdentity(heldA.id)
    } catch {
        soleRefused = true
    }
    try expect(soleRefused, "removing sole identity must throw")

    // Restore Alice's backup into a brand-new clean device directory with Alice's seeds.
    let restoreStore = IdentityStore(rootURL: dir2, custodian: EphemeralCustodian())
    let restoredHeld = try restoreStore.createIdentity(seeds: seedsA, alias: "Alice")
    let restored = try restoreStore.restoreBackup(by: restoredHeld.id, blob: backupBlob)
    try expect(restored.records >= 0, "restoreBackup returned invalid count")

    // Wipe device and verify storage + custody are cleared.
    try reopened.wipeDevice()
    try expect(reopened.heldIdentities().isEmpty, "wiped store must hold no identities")
}

print("FuerosCoreCheck: \(runner.passed) passed, \(runner.failed) failed")
if runner.failed > 0 {
    exit(1)
}
