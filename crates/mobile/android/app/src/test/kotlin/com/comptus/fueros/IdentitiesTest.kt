package com.comptus.fueros

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **Several identities on one device** [author, 2026-11-07], and the
 * division of what each may do.
 */
class IdentitiesTest {

    private fun id(n: Int) = "%064x".format(n)

    /** One of the shell's sources, with its comments stripped. */
    private fun source(name: String): String {
        val f = java.io.File(module(), "app/src/main/kotlin/com/comptus/fueros/$name")
        val text = f.readText()
        return text
            .replace(Regex("""/\*[\s\S]*?\*/"""), " ")
            .lines()
            .joinToString("\n") { it.substringBefore("//") }
    }

    /** Where the tree is, for the source-reading test. */
    private fun module(): java.io.File {
        var at: java.io.File? = java.io.File(".").canonicalFile
        while (at != null) {
            if (java.io.File(at, "app/src/main/AndroidManifest.xml").isFile) return at
            at = at.parentFile
        }
        throw AssertionError("no app/src/main/AndroidManifest.xml at or above here")
    }

    private fun held(n: Int, scope: String? = null, alias: String? = null) =
        Identities.Held(id(n), scope, alias)

    // functional: UX-028
    // functional: UX-031
    @Test
    fun a_meeting_and_an_operator_action_take_the_active_one_and_nothing_else_does() {
        // **the whole of the rule** [author, 2026-11-07]: "Concurrent for
        // viewing or acting within subnets … but only one ID active for
        // meetings or performing operator actions"
        assertTrue(Identities.needsTheActive(Identities.Act.MEETING))
        assertTrue(Identities.needsTheActive(Identities.Act.OPERATOR))
        assertFalse(Identities.needsTheActive(Identities.Act.VIEWING))
        assertFalse(Identities.needsTheActive(Identities.Act.WITHIN_SUBNET))
        // **a conversation is a third answer**: it belongs to the identity
        // it started in, so switching which one acts must not move it
        assertFalse(
            "a conversation follows neither the active identity nor the caller",
            Identities.needsTheActive(Identities.Act.CONVERSATION),
        )
        // **opening a tab is the focused window's** [author, 2026-11-11]:
        // attaching to a node and starting a thread take the active
        // identity, where continuing a thread does not
        assertTrue("attaching is not the focused identity's", Identities.needsTheActive(Identities.Act.ATTACH))
        assertTrue("a new thread is not the focused identity's", Identities.needsTheActive(Identities.Act.NEW_THREAD))
    }

    @Test
    fun the_index_round_trips_with_its_scopes_and_aliases() {
        val all = listOf(
            held(1, Identities.LEGACY_SCOPE, "Marcus"),
            held(2, Identities.scopeFor(id(2)), "a second one"),
            held(3, Identities.scopeFor(id(3)), null),
        )
        val back = Identities.decode(Identities.encode(all))
        assertEquals(all, back)
        // the one that held the top-level directory keeps it, which is
        // what makes the migration move no files
        assertNull("the legacy scope stays null", back[0].scope)
        assertEquals(id(2), back[1].scope)
    }

    @Test
    fun an_alias_with_a_space_survives_and_one_with_a_newline_is_not_written() {
        val spaced = listOf(held(1, null, "two words"))
        assertEquals("two words", Identities.decode(Identities.encode(spaced))[0].alias)
        // a newline would write a second record, so the line is dropped
        // rather than written and read back as something else
        val broken = listOf(held(1, null, "one\ntwo"))
        assertEquals(listOf<Identities.Held>(), Identities.decode(Identities.encode(broken)))
    }

    @Test
    fun a_line_this_model_would_not_have_written_is_dropped_on_reading() {
        val text = (
            "notanid - nope\n" +
                "${id(1)} - Marcus\n" +
                "\n" +
                "${id(1)} - a duplicate\n" +
                "${"g".repeat(64)} - not hex\n"
            ).toByteArray()
        val back = Identities.decode(text)
        assertEquals("one identity survives", 1, back.size)
        assertEquals(id(1), back[0].id)
        assertEquals("the first record of an id wins", "Marcus", back[0].alias)
        assertEquals("nothing at all from nothing", listOf<Identities.Held>(), Identities.decode(null))
    }

    @Test
    fun an_id_is_only_a_name_this_model_accepts_if_it_could_be_a_directory() {
        // the scope **is** the id, so anything that could name a path must
        // not be accepted
        assertTrue(Identities.names(id(7)))
        assertFalse("too short", Identities.names("abcd"))
        assertFalse("upper case", Identities.names("A".repeat(64)))
        assertFalse("a traversal", Identities.names("../" + "a".repeat(61)))
        assertFalse("a separator", Identities.names("a".repeat(63) + "/"))
        assertEquals("and the scope is the id itself", id(7), Identities.scopeFor(id(7)))
    }

    @Test
    fun the_identity_held_before_this_model_is_adopted_once_and_idempotently() {
        val none = listOf<Identities.Held>()
        assertEquals(
            Identities.Migration.Adopt(id(1)),
            Identities.migrated(hasLegacySeeds = true, legacyId = id(1), index = none),
        )
        // **idempotent**: a start that died after sealing the index and
        // before forgetting the legacy name must change nothing
        assertEquals(
            Identities.Migration.None,
            Identities.migrated(true, id(1), listOf(held(1, null, "Marcus"))),
        )
        // and nothing to do where there was never a single-identity device
        assertEquals(Identities.Migration.None, Identities.migrated(false, id(1), none))
        assertEquals(Identities.Migration.None, Identities.migrated(true, null, none))
        assertEquals(Identities.Migration.None, Identities.migrated(true, "nope", none))
    }

    // functional: UX-030
    @Test
    fun a_device_holding_any_identity_always_has_one_that_acts() {
        val two = listOf(held(1), held(2))
        assertEquals("the saved choice stands", id(2), Identities.active(two, id(2)))
        // **the chosen one taken off the device falls back** rather than
        // leaving a device that holds identities and can meet as none
        assertEquals(id(1), Identities.active(two, id(9)))
        assertEquals(id(1), Identities.active(two, null))
        assertNull("and nothing where nothing is held", Identities.active(listOf(), id(1)))
    }

    // functional: UX-028
    @Test
    fun the_list_names_each_one_and_marks_the_one_that_acts() {
        val two = listOf(held(1, null, "Marcus"), held(2))
        val rows = Identities.listed(two, id(2))
        assertEquals("two held and the door to another", 3, rows.size)
        assertTrue("the alias is used where there is one: ${rows[0]}", rows[0].contains("Marcus"))
        // **never a name this device was not given** (PRD-14): the first
        // eight of the id where there is no alias
        assertTrue("and the id where there is not: ${rows[1]}", rows[1].contains(id(2).take(8)))
        assertFalse("the inactive one is unmarked: ${rows[0]}", rows[0].contains("●"))
        assertTrue("the active one is marked: ${rows[1]}", rows[1].contains("●"))
    }

    /**
     * **A device holding one identity still has something to choose**
     * [author, 2026-11-09]: the door to another is the list's last row,
     * which is what keeps the press and hold from opening nothing.
     */
    @Test
    fun the_list_always_offers_another_identity() {
        val one = listOf(held(1, null, "Marcus"))
        val rows = Identities.listed(one, id(1))
        assertEquals("one held is never a list of one", 2, rows.size)
        assertEquals("the door is last", Identities.ANOTHER, rows[1])
        assertTrue("and it is the door", Identities.adding(one, 1))
        assertFalse("the identity's own row is not", Identities.adding(one, 0))

        // **and on a device holding none**, which is the first run's own
        // screen rather than this list, the door is all there is
        assertEquals(listOf(Identities.ANOTHER), Identities.listed(listOf(), null))
        assertTrue(Identities.adding(listOf(), 0))
    }

    /**
     * **Taking one identity off a device that holds several** [author,
     * 2026-11-10], and the three it refuses.
     */
    /**
     * **The camera goes back at the seal, not at the Done tap** [author,
     * 2026-11-11]. Read from the source, as the drawing is: a JVM test
     * cannot open a camera, and what is being asserted is which moment
     * releases it.
     *
     * **The defect this closes** (run `18521b9-new-universe-1`): the only
     * release was `stopMeet`, which a successful ceremony reaches when the
     * person taps **Done** — so a Done screen left standing held the
     * camera, and on hardware that permits one session at a time the next
     * scan could open nothing. Face-camera opens against closes were 2/0,
     * 1/0, 2/1 and 1/0 across the four phones.
     */
    @Test
    fun the_camera_goes_back_at_the_seal_and_stop_is_only_the_backstop() {
        val kernel = source("Ceremony.kt")
        val seal = kernel.indexOf("private fun trySeal(")
        assertTrue("trySeal is not there to read", seal > 0)
        val afterSeal = kernel.substring(seal, seal + 1200)
        assertTrue(
            "the seal does not give the camera back, so it is held through the proposal and the review",
            afterSeal.contains("AndroidShell.endCapture()"),
        )
        // **and the backstop stays**, for a ceremony that never seals: an
        // abort, a stall, a dismissal
        val stop = kernel.indexOf("fun stopMeet(")
        assertTrue("stopMeet is not there to read", stop > 0)
        assertTrue(
            "nothing releases the camera for a ceremony that never reached a seal",
            kernel.substring(stop, stop + 1400).contains("AndroidShell.endCapture()"),
        )
        // **and every exit from runWindow releases it** [bench, 2026-11-30],
        // via the process-wide FaceCaptureHolder rather than the unscoped
        // Gateway.shell instance (which never held the scoped identity's camera).
        val win = kernel.indexOf("fun runWindow(")
        assertTrue("runWindow is not there to read", win > 0)
        assertTrue(
            "runWindow does not release the camera in a finally block",
            kernel.substring(win, win + 2500).contains("AndroidShell.endCapture()"),
        )
        // **closing twice is what makes two release points safe**, and
        // that is a property of the code rather than of its comment:
        // `close` nulls what it closed, so a second call closes nothing.
        // (`source` strips block comments, so the KDoc saying so is not
        // there to read — which is how this assertion first failed.)
        val cam = source("FaceCamera.kt")
        assertTrue(
            "close does not null what it closed, so a second call would close it twice",
            cam.contains("session = null") && cam.contains("device = null") &&
                cam.contains("reader = null"),
        )
    }

    // functional: UX-030
    @Test
    fun one_identity_comes_off_and_three_cases_refuse() {
        val two = listOf(held(1, "aa".repeat(32), "Marcus"), held(2, "bb".repeat(32)))
        assertEquals("one of two comes off", null, Identities.removable(two, id(2)))

        assertTrue(
            "an identity this device does not hold is refused",
            Identities.removable(two, id(9))!!.contains("not on this device"),
        )
        // **the only one is the device's door, not this one**: a device
        // holding identities always has one that acts
        assertTrue(
            "the last identity is taken off by this door",
            Identities.removable(listOf(held(1)), id(1))!!.contains("only identity"),
        )
        // **and the one whose storage is the top level cannot be singled
        // out**, the index and the provision living there too
        val legacy = listOf(held(1, Identities.LEGACY_SCOPE), held(2, "bb".repeat(32)))
        assertTrue(
            "the pre-index identity is removed as if it had its own storage",
            Identities.removable(legacy, id(1))!!.contains("device's own"),
        )

        val (kept, scope) = Identities.without(two, id(2))
        assertEquals("the other identity stays", listOf(id(1)), kept.map { it.id })
        assertEquals("and its storage is named for deletion", "bb".repeat(32), scope)

        // what the person is told, once, where they decide
        val said = Identities.removes("Marcus")
        assertTrue("names what goes: $said", said.contains("every capture sealed to it"))
        assertTrue("and what does not: $said", said.contains("other identities here are"))
    }

    // functional: UX-028
    @Test
    fun the_nameplate_opens_the_list_and_the_kernel_adds_rather_than_replaces() {
        // **the drawing a JVM test cannot reach**, as `InsetSweepTest` and
        // `ManifestTest` say, so the wiring is read from the source
        val shell = source("ShellActivity.kt")
        assertEquals(
            "both the mark and the plate open the list on a press and hold",
            2,
            Regex("""setOnLongClickListener \{ whichIdentity\(\)""").findAll(shell).count(),
        )
        assertTrue(
            "the list is not drawn from the index and the active choice",
            shell.contains("Identities.listed(held, Identities.activeIdentity())"),
        )
        // **the list and nothing else** [author, 2026-11-10]: no title, no
        // explanation of what an identity is for, no cancel button
        assertFalse(
            "the selector explains itself again",
            shell.contains("setTitle(\"Which identity acts\")") ||
                shell.contains("Identities.words()") ||
                shell.contains("setNegativeButton(\"Keep this one\""),
        )
        // **the list opens whatever the device holds**: the early return
        // that answered one identity with a notice is what made the press
        // and hold do nothing visible on the bench (2026-11-09)
        assertFalse(
            "a device holding one identity is answered with a notice again",
            shell.contains("this device holds one identity"),
        )
        assertTrue(
            "the last row does not reach the door to another identity",
            shell.contains("Identities.adding(held, which)") &&
                shell.contains("putExtra(FirstRunActivity.ADDING, true)"),
        )

        val first = source("FirstRunActivity.kt")
        // **a name owed is owed before the choice is offered again**, or a
        // recreation mid-add reads as a wipe
        assertTrue(
            "the choice is offered before the name step, which a recreation would undo",
            first.indexOf("Gateway.defaultAlias(Identities.focused()) == null -> name()") <
                first.indexOf("intent.getBooleanExtra(ADDING, false) -> choice()"),
        )
        // **and a phrase owed outranks both** [bench, 2026-11-10]: the
        // second identity made on GXV in run `18521b9-new-universe-1` was
        // routed to the name step by a recreation and its phrase, which
        // nothing can show twice, was never displayed
        assertTrue(
            "a phrase owed does not come first, so a recreation can route past it",
            first.indexOf("owedPhrase != null -> shown(") <
                first.indexOf("!Identities.hasIdentity(this) -> choice()"),
        )
        assertTrue(
            "the phrase is not owed before the kernel is touched, so the window is still open",
            first.indexOf("owedPhrase = phrase") < first.indexOf("Identities.createIdentity(this, seeds)"),
        )
        val cleared = Regex("""owedPhrase = null\s+name\(\)""").find(first)?.range?.first ?: -1
        assertTrue(
            "nothing but the person's own acknowledgement clears it",
            first.contains("I have written them down") &&
                first.indexOf("I have written them down") < cleared,
        )
        // **and it is never in the saved state**, a Bundle being written
        // where the system pleases and this being the whole of an identity
        assertFalse(
            "the phrase reaches onSaveInstanceState",
            first.contains("onSaveInstanceState"),
        )
        // **the picker asks which way before anything opens** [author,
        // 2026-11-10], so neither door is offered twice
        assertTrue(
            "the last row does not ask which way to add",
            shell.contains("Generate new ID") && shell.contains("Add ID from seed phrase") &&
                shell.contains("Cancel"),
        )
        assertTrue(
            "the choice does not route straight to its own process",
            first.contains("intent.getBooleanExtra(GENERATE, false) -> create()") &&
                first.contains("intent.getBooleanExtra(RESTORE, false) -> restore()"),
        )
        // **the event loop is a function over one participant** [author,
        // 2026-11-11, step 1 of the browser model]: extracted so a loop
        // can run per identity; bring-up still runs one, for the one that
        // acts, so this step moves code and changes nothing
        val loopSource = source("Attachments.kt")
        assertTrue(
            "the event loop is still inline in bringUp rather than a function per participant",
            loopSource.contains("fun runLoop(p: Participant, id: String)") &&
                loopSource.contains("runLoop(p, id)"),
        )
        // **step 3: a loop and an attach per identity** — the focused one
        // on the kernel thread as always, every other on its own via
        // `launchHeld`, which an identity added at runtime goes through too
        assertEquals(
            "the loop is started from somewhere other than the kernel thread and launchHeld",
            2,
            Regex("""runLoop\(p, """).findAll(loopSource).count(),
        )
        assertTrue(
            "an identity out of focus is not attached and run for itself",
            loopSource.contains("fun launchHeld(id: String, p: Participant, scope: String?)") &&
                loopSource.contains("if (hid != up) launchHeld(hid, hp, index.firstOrNull { it.id == hid }?.scope)"),
        )
        // **the focus is read once in bring-up** [bench, 2026-11-16]: read
        // again after the held identities' attaches, a choice made in
        // between named one identity's loop over another's kernel, and
        // that loop drove a meeting through a kernel holding no ceremony
        val upAt = loopSource.indexOf("val up = Identities.activeId")
        val upEnd = loopSource.indexOf("runLoop(p, up)")
        assertTrue(
            "bring-up reads the focus again after taking its participant",
            upAt >= 0 && upEnd > upAt &&
                !loopSource.substring(upAt + "val up = Identities.activeId".length, upEnd).contains("Identities.activeId"),
        )
        assertTrue(
            "an identity added while the kernel is up gets no loop of its own",
            Regex("""loaded\[(id|newId)\]\?\.let \{ Attachments\.launchHeld\(""").findAll(source("Identities.kt")).count() == 2,
        )
        assertTrue(
            "the network callback reaches only the focused identity",
            loopSource.contains("Gateway.loaded.values.flatMap { q -> q.networkChanged() }"),
        )
        // **step 4: the node an identity agrees to is its own**, so an
        // identity attaches only to one it agreed to and never inherits
        // the device's — the finding that `serveFrom` wrote the device's
        // provision, which with an attach per identity would have joined
        // every identity to a node one of them agreed to
        assertTrue(
            "serveFrom still remembers the node as the device's rather than the focused identity's",
            loopSource.contains("p.agreeTo(node, listOf(address))") && !loopSource.contains("shell.write(SERVING"),
        )
        assertTrue(
            "launchHeld attaches from something other than the identity's own kernel",
            loopSource.contains("val tabs = Gateway.call(\"agreed\", { emptyList() }) { p.agreed() }"),
        )
        assertFalse(
            "an identity out of focus is still handed the device's provision",
            loopSource.contains("launchHeld(hid, hp, provision)"),
        )
        // **step 2: what the loop shares with the device is the meeting,
        // and it is the focused identity's** — read every turn, since
        // focus can move while a loop runs; the instrumentation clock is
        // the loop's own, so one identity's heartbeat cannot hide another's
        // park
        assertTrue(
            "the loop does not read which identity is in focus each turn",
            loopSource.contains("val focused = id == Identities.activeId"),
        )
        // **a meeting is driven by the loop of the identity it is held as**
        // [restructure step 4, 2026-11-14], whichever identity is in focus:
        // the ceremony reads the meeting's own identity, never the focus
        val ceremony = source("Ceremony.kt")
        assertTrue(
            "the tick drives a meeting another identity holds, or reads the focus",
            ceremony.contains("val tick = meet?.takeIf { it.by == id }") &&
                ceremony.contains("turnHeartbeat(diag, tick)") &&
                !ceremony.contains("activeId"),
        )
        assertFalse(
            "the turn clock is still a field of the kernel rather than the loop's own",
            loopSource.contains("@Volatile private var lastEntryAt"),
        )
        // **step 2b: a conversation belongs to an identity**, keyed by it
        // and the peer, and a reply goes out as the one that holds it —
        // refused, not fallen back from, where that identity is not open
        val frontSource = source("Front.kt")
        assertTrue(
            "a thread is keyed by the peer alone, so two identities' conversations with one party collide",
            frontSource.contains("private fun key(by: String, peerKey: String)"),
        )
        assertTrue(
            "a reply goes out as the focused identity rather than the one holding the thread",
            loopSource.contains("fun send(by: String, to: String, text: String)") &&
                loopSource.contains("val p = Gateway.asHolder(by)"),
        )
        assertTrue(
            "an incoming message is not filed under the identity that received it",
            loopSource.contains("Gateway.front.incoming(id, from, who, String(e.bytes))"),
        )
        // **and the removal is on the Options screen**, two steps deep
        assertTrue(
            "no control takes one identity off this device",
            shell.contains("text = \"Remove this identity\"") &&
                shell.contains("removeIdentity()") &&
                shell.contains("Identities.removable(held, chosen.id)") &&
                shell.contains("Identities.removeIdentity(this, chosen.id)"),
        )

        // the kernel, the attachments and the identities: one object until step 4 split it
        val kernel = source("Gateway.kt") + source("Attachments.kt") + source("Identities.kt")
        // **adding, not replacing** [author, 2026-11-07]: an identity
        // already held stays held, which is the whole of "Add an identity"
        assertTrue(
            "a new identity is not written into the index",
            kernel.contains("Identities.encode(index + Identities.Held(id, scope, null))"),
        )
        assertTrue(
            "a new identity does not get storage of its own",
            kernel.contains("AndroidShell(app, scope).seal(Identities.LEGACY_SEEDS, seeds)"),
        )
        assertTrue(
            "the held identities are not opened each on its own scope",
            kernel.contains("AndroidShell(app, h.scope)"),
        )
    }

    // functional: UX-029
    // functional: UX-030
    @Test
    fun a_rotation_makes_a_new_identity_and_owes_the_old_one_a_departure() {
        // **the drawing and the kernel's own flow a JVM test cannot run**,
        // so the three parts of the author's ruling are read from the
        // source: a new archive for the new identity, the same address,
        // and the departure after the adoption
        // the kernel, the attachments and the identities: one object until step 4 split it
        val kernel = source("Gateway.kt") + source("Attachments.kt") + source("Identities.kt")
        assertTrue(
            "the rotation's marks are not sealed in the new identity's own scope",
            kernel.contains("val own = AndroidShell(app, scope)") &&
                kernel.contains("own.seal(Rotation.MARK_PRIOR, priorSeeds)"),
        )
        assertTrue(
            "the new identity is not named in the index, so a start would not open it",
            kernel.contains("Identities.encode(index + Identities.Held(newId, scope, null))"),
        )
        assertTrue(
            "nothing records which key the rotation succeeds",
            kernel.contains("own.seal(Rotation.MARK_SUCCEEDS, priorId.toByteArray())"),
        )
        // **the departure follows the adoption**: the conclusion runs at
        // the end of a meeting and at every start, and does nothing until
        // the new identity holds a line
        assertTrue("the conclusion is not reached when a meeting ends", kernel.contains("concludeRotation()"))
        assertEquals(
            "it runs at the end of a meeting and at every start",
            2,
            Regex("""^\s+(\w+\.)?concludeRotation\(\)""", RegexOption.MULTILINE).findAll(kernel + source("Ceremony.kt")).count(),
        )
        assertTrue(
            "the departure is not the prior key's own act",
            kernel.contains("old.depart(patron, null)"),
        )
        assertTrue(
            "a refused departure does not stay owed",
            kernel.contains("still owed"),
        )
        // and a rotation of a key this device does not hold cannot sign
        // anything, so the mark is spent rather than retried forever
        assertTrue(
            "a succeeded key that is not held leaves the mark for ever",
            kernel.contains("is not on this device, so its departure was not signed"),
        )
    }

    // functional: UX-028
    // functional: UX-031
    @Test
    fun viewing_is_every_identity_s_and_a_meeting_is_the_active_one_s() {
        // **the division, pinned in both directions** [author,
        // 2026-11-07]: a screen that listed merged rows and acted through
        // the identity that happens to be active would act as the wrong
        // key and nothing would refuse it, so the holder has to reach the
        // act — and a meeting or an operator action must *not* be routed
        // by a holder, since those take the active identity.
        val model = source("Model.kt")
        for (noun in listOf("contacts", "subnets", "lines", "resources", "meetings")) {
            assertTrue(
                "$noun is not read across every held identity",
                model.contains("Gateway.${noun}Held()"),
            )
        }
        assertTrue(
            "the merged rows do not carry their holder",
            model.contains("List<Identities.Owned<Subnet>>"),
        )
        // **instances are the exception**, every act on one being an
        // operator action: read from the identity that acts, no holder
        assertTrue("instances are not the active identity's", model.contains("Gateway.instances(Identities.focused())"))
        assertFalse("instances should carry no holder", model.contains("Gateway.instancesHeld()"))

        // acting inside a subnet goes through the row's holder
        assertTrue(
            "leaving a line does not go through the identity that holds it",
            source("LeavingActivity.kt").contains("Gateway.departAs(holder, patron.first)"),
        )
        // **a subnet's launchers open as the identity that holds the
        // subnet** [author, 2026-11-23], whichever one is in focus
        val shell = source("ShellActivity.kt")
        assertTrue(
            "a subnet's launchers are not the holder's",
            shell.contains("launchersOf(it)") && shell.contains("launcher(owned.by, launchers[i]"),
        )
        assertTrue("the holder does not travel to the resource screen", shell.contains(".putExtra(\"by\", by)"))
        assertTrue(
            "the resource screen does not ask as the holder it was given",
            source("ResourceActivity.kt").contains("Gateway.askAs(holder, node, resource, path)"),
        )

        // **and a meeting and an operator action stay the active one's**
        for (screen in listOf("MeetActivity.kt", "OperatorActivity.kt", "RotationActivity.kt")) {
            val text = source(screen)
            assertFalse(
                "$screen reads subnets across identities, but a meeting and an operator action take the active one",
                text.contains("Gateway.subnetsHeld()"),
            )
        }
    }

    @Test
    fun only_the_two_acts_that_need_one_can_be_refused_for_want_of_one() {
        assertTrue(Identities.refusal(Identities.Act.MEETING)!!.contains("meet as"))
        assertTrue(Identities.refusal(Identities.Act.OPERATOR)!!.contains("act as"))
        for (act in listOf(
            Identities.Act.VIEWING,
            Identities.Act.WITHIN_SUBNET,
            Identities.Act.CONVERSATION,
        )) {
            assertNull("$act cannot be refused for want of an identity", Identities.refusal(act))
        }
    }

    /**
     * **Restoring a backup reloads DM threads and re-attaches immediately**
     * [bench, 2026-11-30]: without reloading `Threads` into `Gateway.front`
     * and invoking `Attachments.attachTabs`, a restored phone sits detached
     * with an empty conversation list until manually restarted or re-invited.
     */
    @Test
    fun restore_backup_reloads_threads_and_reattaches_immediately() {
        val text = source("Identities.kt")
        val fn = text.indexOf("fun restoreBackup(")
        assertTrue("restoreBackup is not there to read", fn > 0)
        val body = text.substring(fn, (fn + 1800).coerceAtMost(text.length))
        assertTrue(
            "restoreBackup does not wire thread persistence callbacks before reloading",
            body.contains("Attachments.wireThreads()"),
        )
        assertTrue(
            "restoreBackup does not reload restored DM threads into Gateway.front",
            body.contains("Gateway.front.restore(") && body.contains("Gateway.front.restorePeople("),
        )
        assertTrue(
            "restoreBackup does not re-attach the restored identity to its serving nodes",
            body.contains("Attachments.attachTabs("),
        )
        val att = source("Attachments.kt")
        val tabsFn = att.indexOf("internal fun attachTabs(")
        assertTrue("attachTabs is not there to read", tabsFn > 0)
        val tabsBody = att.substring(tabsFn, (tabsFn + 2200).coerceAtMost(att.length))
        assertTrue(
            "attachTabs must skip already-attached nodes so retrying one offline subnet never tears down healthy tabs",
            tabsBody.contains("p.attachments()"),
        )
        assertTrue(
            "attachTabs must sweep non-infra contacts rather than an empty population",
            tabsBody.contains("p.contacts()"),
        )
    }

    /**
     * **Depth-2+ members served by a grandpatron resolve resources via
     * `servingIn`, and external `fueros://install` deep links resolve the
     * active identity** [bench, 2026-11-30].
     */
    @Test
    fun subnet_resources_resolve_serving_node_and_offering_deep_links_resolve_identity() {
        val shell = source("ShellActivity.kt")
        assertTrue(
            "ShellActivity must resolve each subnet's serving node via servingIn so grandpatron-served members see granted resources",
            shell.contains("Gateway.servingIn(o.by, sid)"),
        )
        val offering = source("OfferingActivity.kt")
        assertTrue(
            "OfferingActivity must fall back to Identities.focused() for external fueros://install deep links",
            offering.contains("Identities.focused()"),
        )
    }
}
