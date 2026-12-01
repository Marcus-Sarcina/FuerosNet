package com.comptus.fueros

import java.io.File
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **What an operator's instances are owed is done when the identity
 * attaches, and by no screen** ([Upkeep]; `light-client-requirements.md`
 * §10) [author, 2026-10-27].
 *
 * The visit itself reaches a machine, which a JVM test has none of; what
 * is here is when one is made, and that the screen kept no copy of it.
 */
class UpkeepTest {
    private val day = 24L * 3600

    // functional: OPS-038
    @Test
    fun `a run is renewed inside its last thirty days and not before`() {
        val now = 1_800_000_000L
        assertFalse("an instance holding no run has none to renew", Upkeep.owesRenewal(0, now))
        assertFalse("ninety days out", Upkeep.owesRenewal(now + 90 * day, now))
        assertFalse("thirty-one days out", Upkeep.owesRenewal(now + 31 * day, now))
        assertTrue("twenty-nine days out", Upkeep.owesRenewal(now + 29 * day, now))
        assertTrue("a day out", Upkeep.owesRenewal(now + day, now))
        assertTrue("already lapsed, which a renewal still follows on from", Upkeep.owesRenewal(now - day, now))
    }

    // functional: OPS-038
    @Test
    fun `an attach visits an instance once in a half day and a clock set back does not hold it off`() {
        val now = 1_800_000_000_000L
        val hour = 3600_000L
        assertTrue("never visited", Upkeep.due(0, now))
        assertFalse("an hour ago", Upkeep.due(now - hour, now))
        assertFalse("eleven hours ago", Upkeep.due(now - 11 * hour, now))
        assertTrue("thirteen hours ago", Upkeep.due(now - 13 * hour, now))
        assertTrue("a visit dated after now", Upkeep.due(now + hour, now))
    }

    // functional: OPS-038
    @Test
    fun `an assigned instance re-signs its anchor entry whenever the live subtree differs from what it claims`() {
        assertFalse("unassigned instance holds no anchor entry", Upkeep.owesAnchorResign(true, 2L, 2, 4L))
        assertFalse("no standing anchor entry yet", Upkeep.owesAnchorResign(false, null, null, 4L))
        assertFalse("standing entry already matches live subtree", Upkeep.owesAnchorResign(false, 4L, 3, 4L))
        assertTrue("live subtree grew past claimed subtree", Upkeep.owesAnchorResign(false, 2L, 2, 4L))
        assertTrue("live subtree shrank below claimed subtree", Upkeep.owesAnchorResign(false, 4L, 3, 2L))
        val upkeep = File("src/main/kotlin/com/comptus/fueros/Upkeep.kt").readText()
        assertTrue(
            "Upkeep.one re-signs the anchor entry independently of credential renewal",
            upkeep.contains("owesAnchorResign(") && upkeep.contains("Gateway.resignAnchor("),
        )
    }

    // functional: OPS-038
    @Test
    fun `the visit hangs off the attach and the screen keeps no copy of it`() {
        val src = "src/main/kotlin/com/comptus/fueros"
        val attach = File("$src/Attachments.kt").readText()
        assertTrue(
            "an identity that attached looks after its instances",
            attach.contains("if (missed < tabs.size) Gateway.appContext?.let { Upkeep.attached(it, id) }"),
        )
        // **the identity in focus attaches on a path of its own, and is
        // the operator's as a rule** [bench, 2026-11-28]
        assertTrue(
            "the identity in focus looks after its instances too",
            attach.contains("if (reached) Gateway.appContext?.let { Upkeep.attached(it, up) }"),
        )
        val screen = File("$src/OperatorActivity.kt").readText()
        assertTrue("the screen asks for the same visit", screen.contains("Upkeep.now(this, by)"))
        for (gone in listOf("Renew its run", "readdressIfMoved", "Gateway.renew(")) {
            assertFalse("the screen still carries `$gone`", screen.contains(gone))
        }
        // **where it works it says nothing**: the visit's only words to a
        // person are what could not be done
        val upkeep = File("$src/Upkeep.kt").readText()
        assertTrue(upkeep.contains("if (failed.isNotEmpty()) then(failed)"))
        // **and it wants nothing kept from the enrolment** [author,
        // 2026-11-28]: a renewal rests on the credential the instance
        // shows, so a phone restored from its phrase renews too
        assertFalse("the visit reads a token", upkeep.contains("\"token:"))
        val kernel = File("$src/Gateway.kt").readText()
        assertTrue(
            "a renewal opens where the credential this identity signed ends",
            kernel.contains("p.delegate(got.transportKey, own.ends.toULong(), credentials.toUInt())"),
        )
        assertTrue(
            "and only over the key that credential names",
            kernel.contains("if (mine == null || !mine.transportKey.contentEquals(got.transportKey)) {"),
        )
    }
}
