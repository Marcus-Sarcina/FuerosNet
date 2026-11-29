package com.comptus.fueros

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.rhtn_shell.hostOf
import uniffi.rhtn_shell.relocationAnswers
import uniffi.rhtn_shell.relocationBlocks

/**
 * **A patron's server said to have moved, as the person is asked**
 * (`rhtn_shell::relocate`; `light-client-requirements.md` §4) [author,
 * 2026-11-16].
 *
 * The words and the blocking rule are the shared crate's and asserted
 * there, where every shell's are; that this shell's subnet page and orb
 * consult them is read out of the source, as [ResourcePageTest] reads its
 * frame's.
 */
class RelocateTest {

    // functional: UX-033
    @Test
    fun the_words_reach_this_shell_through_the_binding() {
        // one call each way is enough: what the functions say is asserted
        // in the crate, and this is that the binding carries them here
        assertEquals("167.172.146.119", hostOf("167.172.146.119:7431"))
        assertEquals("Accept", relocationAnswers().accept)
        assertFalse(relocationBlocks(null))
    }

    // functional: UX-033
    @Test
    fun the_shell_names_no_role_of_its_own() {
        val shell = File("src/main/kotlin/com/comptus/fueros/ShellActivity.kt").readText()
        assertFalse("a role stands in for a name", shell.contains("\"Your patron\""))
        assertTrue("the owner is not the shared crate's", shell.contains("relocationOwner(Gateway.aliasOfHeld(by, nodeHex), r.label, nodeHex)"))
        assertTrue("the question is not the shared crate's", shell.contains("dialog.setMessage(relocationQuestion(patron, name,"))
        assertTrue("the answers are not the shared crate's", shell.contains("val answers = relocationAnswers()"))
    }

    // functional: UX-033
    @Test
    fun the_orb_and_the_subnet_page_consult_the_move() {
        val shell = File("src/main/kotlin/com/comptus/fueros/ShellActivity.kt").readText()
        assertTrue(
            "the subnet's orb is not marked by its move",
            shell.contains("unseen = Chrome.unseen(relocationBlocks(o.row.relocation), launchersOf(o), unreadOn(o))"),
        )
        assertTrue(
            "the subnet's page is not put behind the question",
            shell.contains("scope?.relocation?.takeIf { relocationBlocks(it) }"),
        )
        assertTrue(
            "the question can be dismissed",
            shell.contains("AlertDialog.Builder(this).setCancelable(false)"),
        )
        // the page is drawn more than once; the question is put once, and
        // put again only from a model that already holds the answer
        assertTrue("a second drawing stacks a second question", shell.contains("if (asking) return"))
        assertFalse(
            "cleared as the dialog closes, the page is drawn from the copy before the answer",
            shell.contains(".setOnDismissListener { asking = false }"),
        )
        assertEquals(
            "both answers are drawn from a model read after them",
            2,
            Regex("""Model\.refreshHere\([^)]*\)\)\s*runOnUiThread \{ asking = false;""").findAll(shell).count(),
        )
        assertTrue(
            "a question posted after the person left its page is put anyway",
            shell.contains("if (here !is Chrome.Place.Subnet || here.id != subnet.id.hex()) return"),
        )
    }

    // functional: UX-033
    @Test
    fun an_accepted_server_that_does_not_answer_is_tried_again() {
        val attach = File("src/main/kotlin/com/comptus/fueros/Attachments.kt").readText()
            .substringAfter("fun attachTo(").substringBefore("\n    }\n")
        assertTrue(attach.contains("reattachLater(by, p, scope, 1)"))
        val shell = File("src/main/kotlin/com/comptus/fueros/ShellActivity.kt").readText()
        assertTrue("accepting attaches through it", shell.contains("Attachments.attachTo(by, nodeHex, to)"))
    }

    // functional: UX-033
    @Test
    fun an_invitation_shows_nothing() {
        val invite = File("src/main/kotlin/com/comptus/fueros/InviteActivity.kt").readText()
        assertFalse("an invitation draws a page", invite.contains("setContentView"))
        assertTrue("an invitation opens something", !invite.contains("startActivity"))
        assertTrue("the window goes before anything is read", invite.indexOf("finish()") < invite.indexOf("Thread("))
        val manifest = File("src/main/AndroidManifest.xml").readText()
        assertTrue(manifest.contains("android:name=\".InviteActivity\" android:exported=\"true\"\n            android:theme=\"@style/Fueros.Quiet\""))
    }
}
