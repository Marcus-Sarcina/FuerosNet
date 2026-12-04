package com.comptus.fueros

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **Each identity has a colour** [author, 2026-11-12]: chosen on Options,
 * a new identity taking the first unused; what the focus changes wears
 * the focused identity's, each subnet orb its holder's, each thread the
 * identity it is held as.
 */
class ColoursTest {
    private fun id(n: Int) = "%064x".format(n)
    private fun held(vararg n: Int) = n.map { Identities.Held(id(it), "s$it", null) }

    // functional: UX-032
    @Test
    fun a_new_identity_takes_the_first_colour_no_identity_uses() {
        val one = Identities.assigned(emptyMap(), held(1))
        assertEquals(Palette.IDENTITY[0].second, one[id(1)])
        val two = Identities.assigned(one, held(1, 2))
        assertEquals(Palette.IDENTITY[0].second, two[id(1)])
        assertEquals(Palette.IDENTITY[1].second, two[id(2)])
        // a chosen colour is kept, and the next new identity skips it
        val chosen = mapOf(id(1) to Palette.IDENTITY[2].second)
        val three = Identities.assigned(chosen, held(1, 2, 3))
        assertEquals(Palette.IDENTITY[2].second, three[id(1)])
        assertEquals(Palette.IDENTITY[0].second, three[id(2)])
        assertEquals(Palette.IDENTITY[1].second, three[id(3)])
        // more identities than colours: nothing is left uncoloured
        val many = Identities.assigned(emptyMap(), held(*(1..10).toList().toIntArray()))
        assertEquals(10, many.size)
    }

    @Test
    fun the_colours_file_round_trips_and_skips_what_is_not_a_line_of_it() {
        val map = mapOf(id(1) to Palette.IDENTITY[0].second, id(2) to Palette.IDENTITY[3].second)
        assertEquals(map, Identities.colours(Identities.encodeColours(map)))
        assertEquals(emptyMap<String, Int>(), Identities.colours(null))
        assertEquals(emptyMap<String, Int>(), Identities.colours("not a line\n${id(1)} zz\n".toByteArray()))
        assertEquals(Palette.RAIL_ORB, Identities.colourOf(map, id(9)))
        assertEquals("Blue", Identities.colourName(Palette.IDENTITY[3].second))
    }

    /**
     * **A board's pool is the person's to bound** (`light-client-requirements.md`
     * §4.5), per identity and kept beside the colours: the file round-trips,
     * and what is not a line of it, or not a positive size, is skipped.
     */
    // functional: BRD-013
    @Test
    fun the_board_pools_file_round_trips_and_skips_what_is_not_a_line_of_it() {
        val map = mapOf(id(1) to 25L * 1024 * 1024, id(2) to 250L * 1024 * 1024)
        assertEquals(map, Identities.boardPools(Identities.encodeBoardPools(map)))
        assertEquals(emptyMap<String, Long>(), Identities.boardPools(null))
        assertEquals(
            emptyMap<String, Long>(),
            Identities.boardPools("not a line\n${id(1)} lots\n${id(2)} 0\n${id(3)} -5\n".toByteArray()),
        )
        assertEquals("25 MB", Identities.poolName(25L * 1024 * 1024))
        assertTrue(50L in Identities.POOL_CHOICES)
    }

    @Test
    fun every_colour_carries_the_rail_ink() {
        for (scheme in Palette.Scheme.entries) {
            val swatches = Palette.swatches(scheme)
            assertTrue("${scheme.id} must offer at least 24 distinct hues", swatches.size >= 24)
            for (s in swatches) {
                assertTrue("${scheme.id}/${s.name} full is under the floor", Palette.contrast(s.full, Palette.RAIL_INK) >= Palette.FLOOR)
                assertTrue("${scheme.id}/${s.name} muted is under the floor", Palette.contrast(s.muted, Palette.RAIL_INK) >= Palette.FLOOR)
                assertTrue("${scheme.id}/${s.name} full and muted must differ", s.full != s.muted)
            }
            assertEquals(swatches.size, swatches.map { it.full }.toSet().size)
            assertEquals(swatches.size, swatches.map { it.muted }.toSet().size)
        }
        // switching palettes globally remaps stored identity colours to the new palette
        val prev = Palette.scheme
        try {
            Palette.scheme = Palette.Scheme.STANDARD
            val stored = mapOf(id(1) to Palette.IDENTITY[0].second)
            Palette.scheme = Palette.Scheme.COLOURBLIND
            assertEquals(Palette.swatches(Palette.Scheme.COLOURBLIND)[0].full, Identities.colourOf(stored, id(1)))
        } finally {
            Palette.scheme = prev
        }
    }

    // functional: UX-032
    @Test
    fun what_the_focus_changes_wears_its_colour() {
        val shell = source("ShellActivity.kt")
        assertTrue("the meeting orb is not the focused identity's colour", shell.contains("is Chrome.Rung.Meet -> focusColour()"))
        assertTrue("a subnet orb is not its holder's colour", shell.contains("is Chrome.Rung.Subnet -> Identities.colourOf(colours, rung.by)"))
        assertEquals("the nameplate and the options orb do not wear the focused colour", 2, Regex("""Crowns\.rounded\(focusColour\(\)""").findAll(shell).count())
        assertTrue(
            "Options offers no inline 6x4 color swatch picker",
            shell.contains("Crowns.colorSwatch(") && shell.contains("Identities.setIdentityColour("),
        )
        assertTrue(
            "danger ground for Remove this identity must clear contrast floor",
            Palette.contrast(Palette.DANGER_GROUND, Palette.RAIL_INK) >= Palette.FLOOR,
        )
        val list = source("ConversationsActivity.kt")
        assertTrue(
            "a thread is not coloured by the identity it is held as",
            list.contains("card(t.by, t.peerKey,") && list.contains("setStroke(px(2), Identities.colourOf(colours, by))"),
        )
        // **and the focused identity can start one** [author, 2026-11-11]:
        // its addressable contacts without a thread of its own, opened held as it
        // (widened 2026-11-30 to all sealable horizon, introduced and met contacts)
        assertTrue(
            "the direct list offers no way to start a thread as the focused identity",
            list.contains("Gateway.contactsHeld()") && list.contains(".putExtra(\"by\", by)") &&
                list.contains("Identities.colourOf(colours, by)") &&
                list.contains(".filter { it.row.sealable }"),
        )
    }

    private fun source(name: String): String {
        val f = java.io.File(module(), "app/src/main/kotlin/com/comptus/fueros/$name")
        return f.readText()
            .replace(Regex("""/\*[\s\S]*?\*/"""), " ")
            .lines()
            .joinToString("\n") { it.substringBefore("//") }
    }

    private fun module(): java.io.File {
        var at: java.io.File? = java.io.File(".").canonicalFile
        while (at != null) {
            if (java.io.File(at, "app/src/main/kotlin/com/comptus/fueros/Gateway.kt").exists()) return at
            at = at.parentFile
        }
        error("the android module was not found above ${java.io.File(".").canonicalFile}")
    }
}
