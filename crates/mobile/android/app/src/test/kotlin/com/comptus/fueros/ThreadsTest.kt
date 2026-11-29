package com.comptus.fueros

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **The conversation store, as this shell reaches it** (APP-015;
 * `rhtn_ffi::threads`).
 *
 * The store is the kernel's: records appended and sealed under a label
 * naming their place, read backwards a page at a time with delivery
 * changes folded in, the index apart from the messages. All of that is
 * asserted where it is, behind the boundary. What is this shell's, and
 * read out of the source since it is wiring: that it keeps no store of
 * its own, and that a conversation is still opened lazily.
 */
class ThreadsTest {

    // functional: APP-015
    @Test
    fun the_shell_keeps_no_store_of_its_own() {
        val t = source("Threads.kt")
        for (
            call in listOf(
                "p.threadIndex()", "p.threadWriteIndex(", "p.threadPeople()",
                "p.threadWritePeople(", "p.threadAppend(", "p.threadPage(",
            )
        ) {
            assertTrue("`$call` is not the kernel's", t.contains(call))
        }
        // no file, no seal, no frame and no record's text is this shell's
        for (gone in listOf("Json.", "seal(", "readAt", "\"dm/", "putLen", "decodeLegacy")) {
            assertFalse("`$gone` is still in the shell's store", t.contains(gone))
        }
        // and its storage is where the kernel appends and reads a range
        val shell = source("AndroidShell.kt")
        assertTrue(shell.contains("override fun append(name: String, bytes: ByteArray): Boolean"))
        assertTrue(shell.contains("override fun size(name: String): ULong"))
        assertTrue(shell.contains("override fun readAt(name: String, at: ULong, len: UInt): ByteArray?"))
    }

    // functional: UX-031
    @Test
    fun the_shell_wires_the_store_per_identity_and_opens_a_thread_lazily() {
        val k = source("Attachments.kt")
        assertTrue("the store is not each identity's own kernel's", k.contains("return Threads(p).also { stores[by] = it }"))
        assertTrue("the index is not restored per identity at bring-up", k.contains("front.restore(h.id, s.index())"))
        val c = source("ConversationActivity.kt")
        assertTrue("a conversation does not open its thread lazily", c.contains("Gateway.front.open("))
        assertTrue("there is no way to read earlier messages", c.contains("Gateway.front.earlier("))
        val f = source("Front.kt")
        assertTrue("a message is not appended as it accumulates", f.contains("appender?.invoke("))
    }

    private fun source(name: String): String {
        val f = java.io.File(module(), "app/src/main/kotlin/com/comptus/fueros/$name")
        return f.readText().replace(Regex("""/\*[\s\S]*?\*/"""), " ").lines().joinToString("\n") { it.substringBefore("//") }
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
