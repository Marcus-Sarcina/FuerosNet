package com.comptus.fueros

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.rhtn_shell.FileOffer
import uniffi.rhtn_shell.LinkPreview
import uniffi.rhtn_shell.Reaction
import uniffi.rhtn_shell.ResourceLink
import uniffi.rhtn_shell.RichBody
import uniffi.rhtn_shell.ScanKind
import uniffi.rhtn_shell.Sticker
import uniffi.rhtn_shell.richBuildResourceLink
import uniffi.rhtn_shell.richDecodeBody
import uniffi.rhtn_shell.richEncodeBody
import uniffi.rhtn_shell.richParseResourceLink
import uniffi.rhtn_shell.scanClassifyText

class RichMediaTest {

    @Test
    fun aggregateReactionsFoldsAddsRemovalsAndTracksMine() {
        val events = listOf(
            RichMedia.ReactionEvent("m1", "👍", true, "alice", mine = true),
            RichMedia.ReactionEvent("m1", "👍", true, "bob", mine = false),
            RichMedia.ReactionEvent("m1", "🔥", true, "bob", mine = false),
            RichMedia.ReactionEvent("m1", "🔥", false, "bob", mine = false),
            RichMedia.ReactionEvent("m1", ":party:", true, "alice", mine = true),
        )
        val folded = RichMedia.aggregateReactions(events)
        val chips = folded["m1"]
        assertNotNull(chips)
        assertEquals(2, chips!!.size)
        assertEquals(RichMedia.ReactionChip("👍", 2, true), chips[0])
        assertEquals(RichMedia.ReactionChip(":party:", 1, true), chips[1])

        // Toggling my own thumbs-up off leaves bob's count=1 with byMe=false
        val afterToggle = RichMedia.aggregateReactions(
            events + RichMedia.ReactionEvent("m1", "👍", false, "alice", mine = true),
        )
        assertEquals(RichMedia.ReactionChip("👍", 1, false), afterToggle["m1"]!![0])
    }

    @Test
    fun dmTargetKeyIsDeterministicSixteenHex() {
        val k1 = RichMedia.dmTargetKey("hello world")
        val k2 = RichMedia.dmTargetKey("hello world")
        assertEquals(k1, k2)
        assertEquals(16, k1.length)
        assertTrue(k1.all { it in '0'..'9' || it in 'a'..'f' })
    }

    @Test
    fun splitShortcodeHandlesPlainAndNodeQualifiedForms() {
        assertEquals("party" to null, RichMedia.splitShortcode(":party:"))
        val node = "a".repeat(64)
        assertEquals("party" to node, RichMedia.splitShortcode(":party@$node:"))
    }

    @Test
    fun shellRichEnvelopeAndResourceLinksRoundTripOverUniffi() {
        val plain = richEncodeBody(RichBody("just text", null, null, null, null))
        assertEquals("just text", plain)
        assertEquals("just text", richDecodeBody(plain).text)

        val rich = RichBody(
            text = "check this",
            preview = LinkPreview("https://example.org", "Example", "Desc", null),
            fileOffer = FileOffer("t1", "photo.png", 1234uL, "image/png", "b".repeat(64)),
            react = Reaction("m1", "👍", true),
            sticker = Sticker("c".repeat(64), "wave"),
        )
        val encoded = richEncodeBody(rich)
        assertTrue(encoded.startsWith("\u001Efn1:"))
        val decoded = richDecodeBody(encoded)
        assertEquals(rich, decoded)

        val link = ResourceLink(
            node = "1".repeat(64),
            resource = "2".repeat(64),
            path = "/gallery/sunset.webp",
            subnet = "3".repeat(64),
            label = "Sunset",
            mime = "image/webp",
        )
        val uri = richBuildResourceLink(link)
        assertNotNull(uri)
        assertEquals(ScanKind.RESOURCE, scanClassifyText(uri!!))
        assertEquals(link, richParseResourceLink(uri))
        assertNull(richParseResourceLink("https://example.org"))
        assertFalse(uri.contains(" "))
    }
}
