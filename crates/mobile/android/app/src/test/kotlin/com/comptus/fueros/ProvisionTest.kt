package com.comptus.fueros

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **The operator's side of the enrolment exchange** ([Provision]), against
 * a carrier standing in for the kernel's ssh session to an instance's
 * surface.
 *
 * What is checked here is the half that is this shell's: the request it
 * makes, the answer it parses, and that a refusal arrives as the surface's
 * own words rather than a code. The session itself is the kernel's
 * (`rhtn-reach`), and the proof is pinned there too
 * (`rhtn_crypto::enrolment`), with its vector computed by an
 * implementation that is not ours.
 */
class ProvisionTest {

    private val kernels = Provision.carrier

    @After
    fun restore() {
        Provision.carrier = kernels
    }

    /** A surface that answers every request alike and says what it was asked. */
    private class Surface(val answer: String, val status: Int = 200) {
        var asked: String = ""
        var asBy: String = ""
        var media: String? = null
        var body = ByteArray(0)
        val at = "203.0.113.9"

        fun serve() {
            Provision.carrier = Provision.Carrier { by, _, method, path, media, body, _ ->
                asked = "$method $path "
                asBy = by
                this.media = media
                this.body = body
                status to answer.toByteArray()
            }
        }
    }

    private val by = "ab".repeat(32)

    @Test
    fun `a fetch carries this device's nonce and reads what the instance answered`() {
        val s = Surface(
            "transport ${"ab".repeat(32)}\nproof ${"cd".repeat(32)}\n" +
                "phase enrolling\ncredentials 0\nendpoint-record wanted\nanchor-entry unconfigured\n",
        )
        s.serve()
        val nonce = ByteArray(16) { it.toByte() }
        val got = Provision.fetch(by, s.at, nonce).getOrThrow()

        // **the nonce is this caller's and goes on the wire**, which is
        // what makes the answer unreplayable
        assertTrue(
            "asked: ${s.asked}",
            s.asked.startsWith("GET /node?nonce=${Provision.hex(nonce)} "),
        )
        assertEquals(32, got.transportKey.size)
        assertEquals("ab".repeat(32), Provision.hex(got.transportKey))
        assertEquals("cd".repeat(32), Provision.hex(got.proof))
        assertEquals("enrolling", got.phase)
        assertEquals(0, got.credentials)
        assertEquals("wanted", got.endpointRecord)
        assertEquals("unconfigured", got.anchorEntry)
        assertTrue("the nonce it chose comes back with the answer", nonce.contentEquals(got.nonce))
    }

    @Test
    fun `a refusal arrives as the surface's own words`() {
        val s = Surface("the run is not this operator's\n", status = 400)
        s.serve()
        val failed = Provision.fetch(by, s.at).exceptionOrNull()
        assertTrue("a refusal is not an answer", failed != null)
        assertTrue(
            "and it carries what the surface said: ${failed!!.message}",
            failed.message!!.contains("not this operator's"),
        )
    }

    @Test
    fun `a put sends the signed bytes whole and reads the first line back`() {
        val s = Surface("taken: credential 1 of 7\nmore detail\n")
        s.serve()
        val signed = ByteArray(64) { (it * 3).toByte() }
        val said = Provision.put(by, s.at, "/node/run", signed).getOrThrow()
        assertEquals("taken: credential 1 of 7", said)
        assertTrue("asked: ${s.asked}", s.asked.startsWith("PUT /node/run "))
        assertEquals(
            "every byte of what was signed, unchanged",
            Provision.hex(signed),
            Provision.hex(s.body),
        )
    }

    @Test
    fun `an act is its declared fields on the one route, as the identity that asked, and carries no proof`() {
        val s = Surface("done\n")
        s.serve()
        val said = Provision.act(by, s.at, "acknowledge", listOf("acknowledge" to "on")).getOrThrow()
        assertEquals("done\n", said)
        assertEquals("POST /node/act/acknowledge ", s.asked)
        assertEquals(by, s.asBy)
        assertEquals("application/x-www-form-urlencoded", s.media)
        assertEquals("acknowledge=on", s.body.toString(Charsets.UTF_8))
        assertFalse("no nonce and no proof ride in the target", s.asked.contains("proof") || s.asked.contains("nonce"))
    }

    @Test
    fun `an answer missing the key or the proof is not an answer`() {
        for (answer in listOf("proof ${"cd".repeat(32)}\n", "transport ${"ab".repeat(32)}\n", "")) {
            val s = Surface(answer)
            s.serve()
            assertTrue(
                "a fetch needs both the key and the proof: $answer",
                Provision.fetch(by, s.at).isFailure,
            )
        }
    }

    @Test
    fun `hex refuses what is not hex, because a token mistyped is not a token`() {
        assertEquals("00ff10", Provision.hex(byteArrayOf(0, -1, 16)))
        for (bad in listOf("", "abc", "AB", "zz", "00 11")) {
            assertFalse(
                "`$bad` is not lower-case hex of an even length",
                runCatching { Provision.unhex(bad) }.isSuccess,
            )
        }
        assertEquals(32, Provision.unhex("ab".repeat(32)).size)
    }

    @Test
    fun `a nonce is sixteen bytes of this device's own choosing`() {
        val a = Provision.nonce()
        val b = Provision.nonce()
        assertEquals(16, a.size)
        assertFalse("two fetches do not share a nonce", a.contentEquals(b))
    }

    @Test
    fun `retryPut recovers from transient failures and fails cleanly when exhausted`() {
        var calls = 0
        var slept = 0
        val ok = Gateway.retryPut(attempts = 3, delayMs = 1L, sleep = { slept++ }) {
            calls++
            if (calls < 3) Result.failure(RuntimeException("ConnectFailed")) else Result.success("taken")
        }
        assertTrue("succeeded on the third try", ok.isSuccess)
        assertEquals("taken", ok.getOrNull())
        assertEquals(3, calls)
        assertEquals(2, slept)

        var failCalls = 0
        val err = Gateway.retryPut(attempts = 3, delayMs = 1L, sleep = {}) {
            failCalls++
            Result.failure(RuntimeException("ConnectFailed"))
        }
        assertTrue("exhausted retries stays failure", err.isFailure)
        assertEquals(3, failCalls)
    }
}
