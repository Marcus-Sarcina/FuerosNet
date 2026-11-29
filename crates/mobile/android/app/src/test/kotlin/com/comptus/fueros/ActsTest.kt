package com.comptus.fueros

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.rhtn_shell.Checked
import uniffi.rhtn_shell.Drawn
import uniffi.rhtn_shell.Opened
import uniffi.rhtn_shell.actBounced
import uniffi.rhtn_shell.actChecked
import uniffi.rhtn_shell.actOpened

/**
 * **This shell's half of a declared act** (`infra-client-requirements.md`
 * §8.3; `rhtn_shell::acts`).
 *
 * Reading a declaration, finding the act, the fields it has, the check of
 * each answer and what is sent are the shared crate's, and asserted
 * there, where every shell's are. What is this shell's, and what a JVM
 * test can hold of it:
 *
 *  - **that the form reaches here whole**, through the binding, with its
 *    kinds and its refusals as the crate made them;
 *  - **that the screen draws what it was handed and decides nothing** —
 *    read out of the source, as the drawing itself cannot be reached.
 */
class ActsTest {

    private val declaration = """
        {"surface":"rhtn/administration@2",
         "node":[
           {"name":"install","label":"Install a package","help":"the image first","about":"node",
            "brings":"host-key","parameters":[
              {"name":"resource","label":"the resource","kind":"keyhash"},
              {"name":"port","label":"where it listens","kind":"number","low":1,"high":65535}]}],
         "resources":[]}
    """.trimIndent()

    // acceptance: PRD-22
    @Test
    fun a_form_reaches_this_shell_through_the_binding_as_the_crate_made_it() {
        val opened = actOpened(declaration, "install", "port=7460&key=secret", "10.0.0.1")
        assertTrue("the install opens as a form", opened is Opened.Form)
        val form = (opened as Opened.Form).form
        assertEquals("Install a package\n\nthe image first\n\non 10.0.0.1", form.heading)
        assertEquals(listOf("the resource", "where it listens"), form.fields.map { it.label })
        assertEquals(Drawn.Entry("a number, 1 to 65535"), form.fields[1].drawn)
        // a hint fills a field the act declares, and nothing else
        assertEquals(listOf("port" to "7460"), form.answers.map { it.name to it.value })
        // the declared bounds, as a refusal the person is told
        assertEquals(
            Checked.Refused("`port`: it is between 1 and 65535"),
            actChecked(form.act, mapOf("port" to "70000")),
        )
        assertTrue(actChecked(form.act, mapOf("port" to "7460")) is Checked.Fields)
        // an act nobody declared is words and no form
        assertTrue(actOpened(declaration, "fly", null, "10.0.0.1") is Opened.Said)
        // and a link in the act scheme is read by the same crate
        assertEquals("grant", actBounced("rhtn-act:grant?resource=aa")?.name)
        assertEquals(null, actBounced("rhtn-act:../../etc"))
    }

    /**
     * **An install that leaves nothing granted is offered the grant**
     * (`light-client-requirements.md` §10), and which act that is, and on
     * what, is the crate's to say.
     */
    // functional: OPS-025
    @Test
    fun the_screen_draws_what_it_is_handed_and_decides_nothing() {
        val screen = java.io.File("src/main/kotlin/com/comptus/fueros/ActActivity.kt").readText()
        assertTrue(
            "the act is not opened by the shared crate",
            screen.contains("when (val opened = actOpened(text, name, query, at)) {"),
        )
        assertTrue(
            "the answers are not checked by the shared crate",
            screen.contains("when (val checked = actChecked(a, answers)) {"),
        )
        assertTrue(
            "the grant is offered where the node said nothing reaches it",
            screen.contains("actNext(said.getOrNull(), answers[\"resource\"].orEmpty())?.let { next ->") &&
                screen.contains(".putExtra(\"act\", next.name)"),
        )
        // a member is chosen from people and a time from spans, never typed
        assertTrue(screen.contains("val list = actMembers(me, held, f.held)"))
        assertTrue(screen.contains("actExpiryChosen(at.toUInt(), now, f.held)"))
        // and no rule or sentence of an act's is left in the screen
        for (gone in listOf("Acts.", "\"Make this act\"", "\"nobody chosen\"", "\"never\"")) {
            assertTrue("`$gone` is still in the screen", !screen.contains(gone))
        }
    }
}
