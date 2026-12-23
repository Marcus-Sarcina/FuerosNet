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

runner.check("resourceFramePolicyAndOrigins") {
    let idA = String(repeating: "a", count: 64)
    let idB = String(repeating: "b", count: 64)
    let res = String(repeating: "c", count: 64)

    let originA = try ResourceFrame.origin(by: idA, resource: res)
    let originB = try ResourceFrame.origin(by: idB, resource: res)
    try expect(originA.hasPrefix("http://") && originA.hasSuffix(".localhost"), "unexpected origin: \(originA)")
    try expect(originA != originB, "distinct identities must get distinct resource origins")

    let styled = ResourceFrame.styled("<p>hi</p>")
    try expect(styled.contains("<p>hi</p>"), "styled must preserve markup")
    try expect(!ResourceFrame.sheet.isEmpty, "frame sheet must be non-empty")

    try expect(ResourceFrame.resourceGoing(origin: originA, going: originA + "/app") == .inside, "same-origin must be allowed")
    try expect(ResourceFrame.resourceGoing(origin: originA, going: "https://evil.example/") == .refuse, "external origin must be refused")
    try expect(ResourceFrame.engineStatus(http: 200) == 200, "200 should pass through")
    try expect(ResourceFrame.maxBodyBytes > 0, "maxBodyBytes must be positive")
}

runner.check("chromeRailCrownsAndFormatting") {
    try expect(Chrome.showsChrome(at: .home) == true, "home shows chrome")
    try expect(Chrome.showsChrome(at: .resource(node: "n", resource: "r")) == false, "resource hides chrome")
    try expect(Chrome.showsBack(at: .thread(id: "t", inSubnet: nil)) == true, "thread shows back")

    try expect(Chrome.crown(root: true, operator: true, hasSubordinate: true) == .full, "root wins")
    try expect(Chrome.crown(root: false, operator: true, hasSubordinate: true) == .gold, "operator wins")
    try expect(Chrome.crown(root: false, operator: false, hasSubordinate: true) == .silver, "subordinate wins")
    try expect(Chrome.crown(root: false, operator: false, hasSubordinate: false) == .none, "none")

    let rail = Chrome.rail(
        unseenDirect: 3,
        subnets: [.subnet(id: "abcd1234", alias: "Town Hall", unseen: 1, crown: .gold, by: "id1")],
        suggestSecondPatronFor: "id1"
    )
    try expect(rail.count == 5, "expected 5 rail rungs, got \(rail.count)")
    try expect(rail[4] == .secondPatron(by: "id1"), "second patron orb should follow focused subnet")

    try expect(Chrome.mark(alias: "Town Hall", id: "abcd1234") == "TH", "two-word mark mismatch")
    try expect(Chrome.mark(alias: nil, id: "abcd1234") == "abcd", "keyhash mark mismatch")
    try expect(Chrome.badge(0) == nil && Chrome.badge(5) == "5" && Chrome.badge(150) == "99+", "badge mismatch")
    try expect(Chrome.subnetHeader(patronAlias: "Marcus", subnetAlias: "Commons", subnetId: "abcd1234") == "Marcus's Commons", "header mismatch")

    let utc = TimeZone(secondsFromGMT: 0)!
    let nowSec: Int64 = 1_798_000_000
    try expect(Chrome.dateDividerLabel(unixSec: nowSec, nowSec: nowSec, timeZone: utc) == "Today", "Today mismatch")
    try expect(Chrome.dateDividerLabel(unixSec: nowSec - 86_400, nowSec: nowSec, timeZone: utc) == "Yesterday", "Yesterday mismatch")
}

runner.check("upkeepSchedulingRules") {
    let now: Int64 = 1_800_000_000
    try expect(Upkeep.owesRenewal(runEnds: now + 10 * 86_400, now: now) == true, "10 days left should owe renewal")
    try expect(Upkeep.owesRenewal(runEnds: now + 60 * 86_400, now: now) == false, "60 days left should not owe renewal")
    try expect(Upkeep.owesAnchorResign(unassigned: false, claims: 3, seqno: 1, subtree: 4) == true, "subtree drift should owe resign")
    try expect(Upkeep.owesAnchorResign(unassigned: true, claims: 3, seqno: 1, subtree: 4) == false, "unassigned should not resign")
    try expect(Upkeep.due(last: 0, now: 1_000) == true, "never visited is due")
    try expect(Upkeep.due(last: 1_000, now: 1_000 + Upkeep.revisitMillis - 1) == false, "within revisit window is not due")
    try expect(Upkeep.due(last: 1_000, now: 1_000 + Upkeep.revisitMillis) == true, "at revisit window is due")
}

runner.check("gatewayHostKeysNetworkPointAndUnassigned") {
    let dir = try makeTempDir()
    defer { try? FileManager.default.removeItem(at: dir) }

    let gw = FuerosGateway(rootURL: dir, custodian: EphemeralCustodian())
    let seeds = try Identity.seeds(master: Data(repeating: 0x09, count: 32))
    let held = try gw.createIdentity(seeds: seeds, alias: "Operator")

    let pub = gw.hostControlPublicKey(by: held.id)
    try expect(pub?.hasPrefix("ssh-ed25519 ") == true, "unexpected hostControlPublicKey: \(pub ?? "nil")")

    let runnerLine = gw.hostRunnerAuthorizedLine(by: held.id)
    try expect(runnerLine?.contains("ssh-ed25519 ") == true, "unexpected hostRunnerAuthorizedLine")

    try expect(gw.isUnassigned(by: held.id) == true, "fresh identity should be unassigned")
    try expect(gw.operatorInstances(by: held.id).isEmpty, "fresh identity should have no operator instances")

    let pt = FuerosGateway.encodeNetworkPoint(hostPort: "143.244.153.24:7431", asn: 14061, zone: "nyc3")
    try expect(pt != nil && !(pt?.isEmpty ?? true), "encodeNetworkPoint failed")
    try expect(FuerosGateway.encodeNetworkPoint(hostPort: "not-a-port") == nil, "bad hostPort must return nil")

    let intakeMsg = gw.takeIntake(by: held.id, bytes: Data([0xde, 0xad, 0xbe, 0xef]))
    try expect(intakeMsg.hasPrefix("that code is not one of these:"), "unexpected intake message: \(intakeMsg)")
}

runner.check("tokensAndPaletteResolution") {
    try expect(Tokens.standard.count >= 24, "standard palette too small")
    try expect(Tokens.colourblind.count >= 24, "colourblind palette too small")
    try expect(Tokens.floor >= 4.5, "contrast floor must be WCAG AA")
    try expect(Palette.colors(for: .dark).ground == Tokens.Dark.ground, "dark ground mismatch")
    try expect(Palette.colors(for: .light).ground == Tokens.Light.ground, "light ground mismatch")

    let peerKey = String(repeating: "ab", count: 32)
    let autoHue = Palette.resolveContactHue(chosen: nil, keyHex: peerKey)
    let explicitHue = Palette.resolveContactHue(chosen: Tokens.standard[0].name, keyHex: peerKey)
    try expect(!autoHue.name.isEmpty, "auto hue missing name")
    try expect(explicitHue.argb == Tokens.standard[0].muted, "explicit contact hue mismatch")

    let id1 = String(repeating: "1", count: 64)
    let id2 = String(repeating: "2", count: 64)
    let assigned = Palette.assignIdentityColours(
        stored: [:],
        held: [Identities.Held(id: id1, scope: id1, alias: nil), Identities.Held(id: id2, scope: id2, alias: nil)]
    )
    try expect(assigned[id1] != nil && assigned[id2] != nil && assigned[id1] != assigned[id2], "distinct identities should get distinct colours")
}

runner.check("frontThreadsUnseenMuteBlockAndSettle") {
    let front = Front()
    let me = String(repeating: "a", count: 64)
    let peer = String(repeating: "b", count: 64)

    let notify1 = front.incoming(by: me, peerKey: peer, name: "Bob", text: "hi")
    try expect(notify1 == true, "unseen unmuted arrival should notify")
    try expect(front.unseen() == 1, "unseen should be 1")

    front.showing(by: me, peerKey: peer)
    try expect(front.unseen() == 0, "showing thread must clear unread")
    let notifyWhileOpen = front.incoming(by: me, peerKey: peer, name: "Bob", text: "here")
    try expect(notifyWhileOpen == false, "arrival while showing must not notify")
    front.hidden(by: me, peerKey: peer)

    front.choose(by: me, peerKey: peer) { $0.blocked = true }
    let notifyBlocked = front.incoming(by: me, peerKey: peer, name: "Bob", text: "dropped")
    try expect(notifyBlocked == false, "blocked arrival must be dropped")
    try expect(front.thread(by: me, peerKey: peer)?.messages.count == 2, "blocked message must not be stored")

    let msgId = front.outgoing(by: me, peerKey: peer, text: "reply")
    front.settle(by: me, peerKey: peer, id: msgId, delivery: .sent, reason: nil)
    try expect(front.thread(by: me, peerKey: peer)?.messages.last?.delivery == .sent, "settled delivery mismatch")
}

runner.check("liveKernelThreadsPersistenceAcrossRestart") {
    let dir = try makeTempDir()
    defer { try? FileManager.default.removeItem(at: dir) }

    let custodian = EphemeralCustodian()
    let seeds = try Identity.seeds(master: Data(repeating: 0x07, count: 32))
    let peer = String(repeating: "f", count: 64)

    // First session: create identity, wire sealed kernel Threads, exchange messages.
    let gw1 = FuerosGateway(rootURL: dir, custodian: custodian)
    let held = try gw1.createIdentity(seeds: seeds, alias: "Alice")
    gw1.wireThreads()
    _ = gw1.front.incoming(by: held.id, peerKey: peer, name: "Carol", text: "hello from sealed store")
    let outId = gw1.front.outgoing(by: held.id, peerKey: peer, text: "received")
    gw1.front.settle(by: held.id, peerKey: peer, id: outId, delivery: .sent, reason: nil)
    gw1.front.choose(by: held.id, peerKey: peer) { $0.silent = true }

    // Second session: reopen from disk and verify sealed messages + person prefs survived.
    let gw2 = FuerosGateway(rootURL: dir, custodian: custodian)
    _ = try gw2.openAll()
    gw2.wireThreads()
    try expect(gw2.front.threads().count == 1, "expected 1 restored thread")
    try expect(gw2.front.person(by: held.id, peerKey: peer).silent == true, "silent pref did not persist")
    gw2.front.open(by: held.id, peerKey: peer)
    let msgs = gw2.front.thread(by: held.id, peerKey: peer)?.messages ?? []
    try expect(msgs.count == 2, "expected 2 persisted messages, got \(msgs.count)")
    try expect(msgs[0].text == "hello from sealed store", "first persisted message mismatch")
    try expect(msgs[1].text == "received" && msgs[1].delivery == .sent, "settled outgoing message mismatch")
}

runner.check("modelStoreAndSessionLoopStartStop") {
    let dir = try makeTempDir()
    defer { try? FileManager.default.removeItem(at: dir) }

    let gw = FuerosGateway(rootURL: dir, custodian: EphemeralCustodian())
    let seeds = try Identity.seeds(master: Data(repeating: 0x0b, count: 32))
    let held = try gw.createIdentity(seeds: seeds, alias: "LoopTest")
    gw.wireThreads()
    gw.session.startAll()
    gw.model.refreshAll(from: gw.store)
    try expect(gw.model.contacts.isEmpty, "fresh identity should have no contacts")
    try expect(gw.model.subnets.isEmpty, "fresh identity should have no subnets")
    try expect(gw.model.instances.isEmpty, "fresh identity should have no instances")
    gw.session.stopAll()
    try expect(gw.activeId == held.id, "activeId should remain set after stopAll")
}

runner.check("bearerPacketizeReassembleDiscardAndBleUUID") {
    let msg1 = Data((0..<120).map { UInt8($0 & 0xff) })
    let msg2 = Data("second-carriage-message".utf8)
    let packets = Bearer.packets(messages: [msg1, msg2], mtu: 20, phase: 3)
    try expect(packets.count > 2, "expected multiple slices at MTU 20")

    let reassembly = Bearer.Reassembly()
    // Deliver out-of-order + duplicate first packet.
    for p in packets.reversed() {
        try expect(reassembly.take(p) == nil, "valid packet refused")
    }
    try expect(reassembly.take(packets[0]) == nil, "duplicate packet should be accepted/ignored")
    try expect(reassembly.duplicates == 1, "expected 1 duplicate")

    let out = reassembly.carriage(phase: 3)
    try expect(out == [msg1, msg2], "reassembled messages mismatch")
    reassembly.discard(phase: 3)
    try expect(reassembly.carriage(phase: 3) == nil, "discarded phase must be gone")

    // BLE advertisement UUID derivation must be deterministic per ceremony.
    let c1 = Data(repeating: 0xaa, count: 32)
    let c2 = Data(repeating: 0xbb, count: 32)
    try expect(BleBearerSpec.uuidFor(ceremony: c1) == BleBearerSpec.uuidFor(ceremony: c1), "BLE UUID not deterministic")
    try expect(BleBearerSpec.uuidFor(ceremony: c1) != BleBearerSpec.uuidFor(ceremony: c2), "distinct ceremonies must yield distinct BLE UUIDs")
}

runner.check("meetFlowStateAndCounterpartyPinning") {
    let me = String(repeating: "1", count: 64)
    let other = String(repeating: "2", count: 64)
    let third = String(repeating: "3", count: 64)
    let flow = MeetFlow(by: me, role: .initiator, kind: MeetFlow.Kind(adopt: .patron, peering: true))

    try expect(flow.step == .intent, "initial step must be .intent")
    try expect(flow.fixCounterparty(keyHex: other) == nil, "first counterparty must be accepted")
    try expect(flow.fixCounterparty(keyHex: other) == nil, "same counterparty must be accepted")
    try expect(flow.fixCounterparty(keyHex: third) != nil, "different counterparty must be refused")

    let qr = flow.bootstrapPayload(ownAlias: "Alice")
    try expect(qr != nil && Bootstrap.decode(qr!)?.alias == "Alice", "bootstrap QR round-trip failed")

    flow.advanceToBrief()
    try expect(flow.step == .brief && !flow.briefAcknowledged, "brief step mismatch")
    flow.acceptBrief()
    try expect(flow.step == .optical && flow.briefAcknowledged, "acceptBrief must advance to .optical")
}

runner.check("liveLinkedKeyRotationAndReload") {
    let dir = try makeTempDir()
    defer { try? FileManager.default.removeItem(at: dir) }

    let custodian = EphemeralCustodian()
    let store = IdentityStore(rootURL: dir, custodian: custodian)
    let oldSeeds = try Identity.seeds(master: Data(repeating: 0x31, count: 32))
    let newSeeds = try Identity.seeds(master: Data(repeating: 0x32, count: 32))

    let oldHeld = try store.createIdentity(seeds: oldSeeds, alias: "OldKey")
    guard let readPrior = store.heldSeedsForRotation(for: oldHeld.id) else {
        throw Failure(description: "heldSeedsForRotation returned nil")
    }
    try expect(readPrior == oldSeeds, "prior seeds mismatch")

    let newId = try store.beginRotation(newSeeds: newSeeds, priorSeeds: readPrior)
    try expect(newId != oldHeld.id, "rotated ID must differ from prior ID")
    try expect(store.activeId == newId, "rotated identity must become active")
    try expect(store.heldIdentities().count == 2, "both prior and rotated identities must remain held")
    try expect(store.participant(for: newId) != nil, "rotated Participant must be live")

    // Reopen in a fresh store and confirm both identities load cleanly.
    let reopened = IdentityStore(rootURL: dir, custodian: custodian)
    let held = try reopened.openAll()
    try expect(held.count == 2, "expected 2 identities after rotation restart")
    try expect(reopened.activeId == newId, "reloaded activeId must remain rotated key")
}

runner.check("opticalBase45RoundTripAndRFCVectors") {
    try expect(Optical.payload(Data("AB".utf8)) == "BB8", "RFC 9285 'AB' mismatch")
    try expect(Optical.payload(Data("Hello!!".utf8)) == "%69 VD92EX0", "RFC 9285 'Hello!!' mismatch")
    try expect(Optical.payload(Data("base-45".utf8)) == "UJCLQE7W581", "RFC 9285 'base-45' mismatch")
    try expect(Optical.bytes("BB8") == Data("AB".utf8), "RFC 9285 decode 'BB8' mismatch")
    try expect(Optical.bytes("%69 VD92EX0") == Data("Hello!!".utf8), "RFC 9285 decode 'Hello!!' mismatch")
    try expect(Optical.bytes("A") == nil, "length % 3 == 1 must be refused")
    try expect(Optical.bytes("abc") == nil, "lowercase must be refused")

    let big = Data((0..<2048).map { UInt8(($0 * 37) & 0xff) })
    try expect(Optical.bytes(Optical.payload(big)) == big, "2 KB binary Base45 round-trip failed")
}

runner.check("carriagePhasesSendReceiveAndDiscard") {
    final class LoopbackLink: BearerLink, @unchecked Sendable {
        let mtu = 23
        var packets: [Data] = []
        func send(_ packet: Data) -> Bool {
            packets.append(packet)
            return true
        }
    }

    let link = LoopbackLink()
    let tx = Carriage(radio: link)
    let rx = Carriage(radio: nil)
    try expect(tx.chosen == .radio && rx.chosen == .none, "chosen bearer mismatch")

    let secret = Data(repeating: 0x5c, count: 64)
    try expect(tx.send(messages: [secret], phase: Carriage.Phase.captureKey, wipe: true), "carriage send failed")
    for p in link.packets {
        try expect(rx.take(p) == nil, "valid packet refused")
    }
    try expect(rx.received(phase: Carriage.Phase.captureKey) == [secret], "captureKey carriage mismatch")
    rx.discard(phase: Carriage.Phase.captureKey)
    try expect(rx.received(phase: Carriage.Phase.captureKey) == nil, "discarded captureKey must be nil")

    try expect(Carriage.Phase.conversation(0) == 5 && Carriage.Phase.conversation(7) == 5, "conversation wrap mismatch")
    try expect(Carriage.Phase.local(0) == 12 && Carriage.Phase.local(4) == 12, "local wrap mismatch")
}

print("FuerosCoreCheck: \(runner.passed) passed, \(runner.failed) failed")
if runner.failed > 0 {
    exit(1)
}
