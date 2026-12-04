// One round trip through the generated Kotlin binding, against a real
// serving node: the milestone's proof that a shell in its own language can
// start a participant, attach, and send and receive.  Run by
// `tools/kotlin-roundtrip.sh`; the node and the identities come from the
// facade's `harness` feature, which a shell never builds.
import uniffi.rhtn_ffi.*
import uniffi.rhtn_model.Connection

class Shell : Camera, Clock, Random, Operator, Notices, Storage, Custody, Diagnostics {
    private val kept = HashMap<String, ByteArray>()
    private var custody: ByteArray? = null
    private val rng = java.security.SecureRandom()
    override fun `capture`(`ask`: Ask): ByteArray = ByteArray(64) { 7 }
    override fun `probe`(): ByteArray = ByteArray(64) { 7 }
    override fun `nowMs`(): ULong = System.currentTimeMillis().toULong()
    override fun `waitMs`(`ms`: ULong) {}
    override fun `fill`(`n`: UInt): ByteArray { val b = ByteArray(n.toInt()); rng.nextBytes(b); return b }
    override fun `ask`(`question`: String): Boolean = true
    override fun `told`(`notice`: Told) {}
    override fun `read`(`name`: String): ByteArray? = kept[`name`]
    override fun `write`(`name`: String, `bytes`: ByteArray): Boolean { kept[`name`] = `bytes`; return true }
    // appends and ranged reads, which an identity's threads are kept through
    override fun `append`(`name`: String, `bytes`: ByteArray): Boolean { kept[`name`] = (kept[`name`] ?: ByteArray(0)) + `bytes`; return true }
    override fun `size`(`name`: String): ULong = (kept[`name`]?.size ?: 0).toULong()
    override fun `readAt`(`name`: String, `at`: ULong, `len`: UInt): ByteArray? {
        val f = kept[`name`] ?: return null
        val (from, count) = `at`.toInt() to `len`.toInt()
        return if (from + count > f.size) null else f.copyOfRange(from, from + count)
    }
    /** What is under a name, as the platform holds it: for the round trip's own look at the bytes. */
    fun held(name: String): ByteArray? = kept[name]
    // custody beside the store it opens: this shell is one process's proof,
    // and the sealed path is what it proves
    override fun `key`(): ByteArray? = custody
    override fun `keep`(`key`: ByteArray): Boolean { custody = `key`; return true }
    override fun `unsealed`(): Boolean = false
    // the diagnostics sink: a releasable build calls it never, and this
    // round trip wants nothing from a field build
    override fun `event`(`line`: String) {}
}

// no models and no camera geometry: the engine is the shell's to supply
// (design §22.2) and this round trip wants the reference stand-in
fun platformOf(s: Shell = Shell()): Platform =
    Platform(s, s, s, s, s, s, s, s, byteArrayOf(), byteArrayOf(), 0u, 0u)

fun main() {
    val node = TestNode.start("bob", listOf("alice", "carol"))
    val addr = node.address()
    val (alice, bob, carol) = Triple(testIdentity("alice"), testIdentity("bob"), testIdentity("carol"))
    val known = listOf(alice.material, bob.material, carol.material)
    val shell = Shell()
    val a = Participant.start(alice.seeds, known, platformOf(shell))
    val c = Participant.start(carol.seeds, known, platformOf())
    check(a.status() == Connection.Detached) { "detached before attaching" }
    // a message is sealed to its recipient: alice holds carol's card
    a.takeIntroduction(c.ownIntroduction())
    c.attach(bob.id, listOf(addr), listOf())
    val attached = a.attach(bob.id, listOf(addr), listOf(carol.id))
    check(attached.primary) { "alice is in bob's subtree" }
    c.attach(bob.id, listOf(addr), listOf(alice.id))
    a.send(carol.id, kindApplication(), "over the binding".toByteArray())
    val got = c.nextEvent(5000UL)
    check(got is Event.Payload) { "carol received a payload, got $got" }
    check(got.from.contentEquals(alice.id)) { "from alice" }
    check(String(got.bytes) == "over the binding") { "the bytes" }
    var refused = false
    try { a.send(ByteArray(3), kindApplication(), ByteArray(1)) } catch (e: Refused.Reason) { refused = e.reason.contains("32 bytes") }
    check(refused) { "a bad recipient is refused with its reason" }
    // the authority calls, from Kotlin: alice is attached to bob and under
    // nobody, so there is no line to leave and no cost to quote for one.
    // What this proves is that the call and its refusal cross the binding
    // in a shell's own language (`light-client-requirements.md` §6).
    check(a.lines().isEmpty()) { "attached is not adopted: no line" }
    var noCost = ""
    try { a.costOfLeaving(bob.id) } catch (e: Refused.Reason) { noCost = e.reason }
    check(noCost.contains("NoRelationship")) { "the cost is refused by name, got '$noCost'" }
    check(a.standing(bob.id).isFinite()) { "and standing answers with a number" }
    // **an identity's threads are the kernel's** (`rhtn_ffi::threads`,
    // APP-015): appended sealed through this shell's storage, read back a
    // page at a time, and nothing said is in the bytes this shell holds
    val peer = carol.id.joinToString("") { "%02x".format(it) }
    val first = a.threadAppend(peer, ThreadRecord.Said(true, "me", "kept by the kernel", Delivery.SENDING, null, 1_796_300_000L))
    check(first == 0L) { "a thread's first record lies at its start, got $first" }
    a.threadAppend(peer, ThreadRecord.Settled(ThreadSettled(0L, Delivery.SENT, null)))
    check(a.threadWriteIndex(listOf(ThreadEntry(peer, "carol", false)))) { "the index lands" }
    val page = a.threadPage(peer, null, 50u, listOf())
    check(page.messages.single().text == "kept by the kernel" && page.messages.single().delivery == Delivery.SENT) { "the page, got $page" }
    check(!page.broken && page.before == null) { "one page reaches the thread's start" }
    check(a.threadIndex().single().name == "carol") { "the index reads back" }
    val raw = shell.held("dm/$peer") ?: error("the thread is not in this shell's storage")
    check(!String(raw, Charsets.ISO_8859_1).contains("kept by the kernel")) { "the thread is sealed where it lies" }
    a.detach(); c.detach()
    println("KOTLIN ROUND TRIP OK")
}
