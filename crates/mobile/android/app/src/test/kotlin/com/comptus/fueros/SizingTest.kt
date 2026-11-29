package com.comptus.fueros

import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **The launch pickers' intersection, and what a node is sized for**
 * (`Robot/future-features.md` entry 2 [author, 2026-11-02]; the sizing
 * [author, 2026-11-05]).
 *
 * The rules, the order and the lines drawn are `rhtn_shell::sizing`'s and
 * asserted there; what is this shell's is that its launch screen draws
 * what that crate returned.
 */
class SizingTest {

    // acceptance: PRD-11
    @Test
    fun the_screen_orders_its_regions_by_the_pair_and_shows_the_counts() {
        // **the drawing itself a JVM test cannot reach**, as
        // `InsetSweepTest` and `ManifestTest` say: so the wiring is read
        // from the source, the ordering being what it wires to
        val screen = java.io.File(
            module(), "app/src/main/kotlin/com/comptus/fueros/OperatorActivity.kt",
        ).readText()
        assertTrue(
            "the pickers are not the shared crate's",
            screen.contains("val drawn = launchPickers("),
        )
        assertTrue(
            "the region picker no longer orders by concentration",
            screen.contains("crowding.map { (zone, held) -> Crowded(zone, held.first.toUInt(), held.second) }"),
        )
        assertTrue(
            "nothing asks the kernel how crowded this provider's zones are",
            screen.contains("Gateway.crowdedZones(by, provider.asn, allRegions.map { it.slug })"),
        )
        assertTrue(
            "the lines drawn are not the ones the shared crate wrote",
            screen.contains("drawn.regions.map { it.label }") && screen.contains("drawn.sizes.map { it.label }"),
        )
        // **and the launch records where it put the machine** [author,
        // 2026-11-06], which is what makes the next operator's ordering
        // possible at all (`light-client-requirements.md` §6)
        assertTrue(
            "the launch's enrolment no longer carries the provider and the zone",
            screen.contains("provider.asn, region.slug"),
        )
        // a zone label is the provider's own word, so the counts cannot
        // outlive the provider they were fetched for (design §3.4)
        assertTrue("the counts survive a change of provider", screen.contains("crowding = mapOf()"))
    }

    /** Where the tree is, for the source-reading test above. */
    private fun module(): java.io.File {
        var at: java.io.File? = java.io.File(".").canonicalFile
        while (at != null) {
            if (java.io.File(at, "app/src/main/AndroidManifest.xml").isFile) return at
            at = at.parentFile
        }
        throw AssertionError("no app/src/main/AndroidManifest.xml at or above here")
    }
}
