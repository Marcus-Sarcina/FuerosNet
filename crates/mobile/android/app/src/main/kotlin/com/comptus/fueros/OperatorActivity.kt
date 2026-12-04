package com.comptus.fueros

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle
import android.text.InputType
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import com.comptus.fueros.OperatorStore.Instance
import uniffi.rhtn_shell.hostOf
import uniffi.rhtn_shell.Crowded
import uniffi.rhtn_shell.OfferedRegion
import uniffi.rhtn_shell.OfferedSize
import uniffi.rhtn_shell.launchPickers

/**
 * **H3: the provisioning pages** (`Robot/light-client-screens.md`,
 * `infra-client-requirements.md` §8.3).
 *
 * §8.3 divides the surface: "a node develops and serves its own
 * administration pages; a client provides the frame they are presented
 * in". So the node's own pages are not drawn here — [NodePageActivity]
 * frames them — and what this screen owns is the one thing that cannot be
 * served by a node, because it has to work **before any node exists**: the
 * enrolment.
 *
 * **What this screen asks for is what an instance cannot know.** It minted
 * a transport key and it waits; what it needs is a run signed over that
 * key by the operator whose identity it is to speak as, and the two
 * records §4.4 says it cannot sign for itself. The seed is on this device
 * and nowhere else, which is why this is the device that does it.
 *
 * **The address and the token come from the operator**, out of band (§8.2)
 * — they wrote the token into the instance's configuration, and the
 * address is wherever they put the instance. Later these arrive from a
 * provider's launch flow (H1); nothing here assumes they were typed.
 */
class OperatorActivity : Activity() {

    private lateinit var narration: TextView
    private lateinit var open: Button
    private lateinit var controlKey: Button
    private lateinit var offering: Button
    private lateinit var roll: LinearLayout
    private lateinit var atField: EditText
    private lateinit var tokenField: EditText
    private lateinit var endpointField: EditText
    private lateinit var maintenanceBox: LinearLayout
    private lateinit var maintenanceToggle: Button
    private var pageAt: String? = null
    private var chosen: Meet.Scope? = null
    /** When opened for a single operated node from 2E, show only management & destroy controls for it. */
    private var manageAt: String? = null

    /**
     * **The token minted for an instance at its launch**, kept only
     * until it is enrolled: the fetch's proof is checked against it
     * before the first run is signed (§8.2), and a launch whose node did
     * not start is enrolled with it on a second try. **Nothing after
     * enrolment needs it** [author, 2026-11-28]: an act arrives over the
     * machine's ssh ([Gateway.surface]), and a renewal signs only over a
     * key this identity has already signed for ([Gateway.own]). So it is
     * forgotten once the run is taken.
     */
    /**
     * **The identity this screen acts for**, named by whoever opened it
     * [restructure step 4, 2026-11-14]: never read from the focus here,
     * so a screen opened for one identity cannot act for another.
     */
    private lateinit var by: String

    private fun tokenFor(at: String): String? =
        OperatorStore.tokenFor(this, by, at)

    /** The node address a member was last invited to, where they have
     *  been: what keeps a redrawing of this screen from texting them
     *  again.  Keyed by the member and never by their address, which is
     *  the one thing here that names a person outside this network. */
    private fun invitedTo(who: String): String? =
        OperatorStore.invitedTo(this, by, who)

    private fun rememberInvited(who: String, at: String) {
        OperatorStore.rememberInvited(this, by, who, at)
    }

    private fun rememberToken(at: String, token: String) {
        OperatorStore.rememberToken(this, by, at, token)
    }

    /** The token is spent once the instance holds a run. */
    private fun forgetToken(at: String) {
        OperatorStore.forgetToken(this, by, at)
    }

    private fun instances(): List<Instance> = OperatorStore.instances(this, by)

    private fun remember(i: Instance) = OperatorStore.remember(this, by, i)

    private fun forget(at: String) = OperatorStore.forget(this, by, at)

    companion object {
        /** Optional extra naming a single node (`at`) to open in management-and-destroy-only mode. */
        const val EXTRA_NODE_AT = "node_at"

        /** The one request code this screen opens another app under. */
        private const val COMPOSE_REQUEST = 7447

        /**
         * What joins an instance's label to how its launch stands, where
         * its node has not served yet: the label before it is the
         * instance's own once it does.
         */
        private const val NOT_STARTED = " — "

        /** How a launch that has not served is labelled (`rhtn_launch::silence`). */
        private val STALLED = listOf("launched, its node did not start", "launched, not answering")

        /** Whether `label` is an instance's whose node has not served yet. */
        private fun stalled(label: String): Boolean = STALLED.any { label.endsWith(NOT_STARTED + it) }

        /** What an instance serving no subnet is listed as. */
        private const val NO_SUBNET = "a node serving no subnet"
    }

    /**
     * **The invitations this node owes its members, handed to the
     * messaging app for the operator to send** (`Invite`,
     * `light-client-requirements.md` §1.5).
     *
     * **The composer, and the operator sends** [author, 2026-11-17]: *"The
     * SMS solution should be the same for Android and iOS which means that
     * the light client formats the message in the default messaging app
     * but relies on the user to send it. This is acceptable because in most
     * cases it will be a single click-through upon adoption and in the
     * recovery case it will be at most 10 such click-throughs."* So no
     * `SEND_SMS`, and the number goes from this app to the system's
     * composer and no further.
     *
     * **One at a time.** Each opens the composer over this screen, and the
     * next opens when the operator comes back from it, so an operator with
     * three owed sends three without being asked anything here.
     *
     * **Once per node address, and marked when handed over.** What the
     * operator does in the composer is not reported back, so an invitation
     * counts as given once the composer has it; one marked at an address
     * is not offered again however often this screen is drawn, and a node
     * at a new address owes a new invitation.
     */
    private fun sendInvitations() {
        if (composing) return
        for (inst in instances()) {
            // **nobody is invited to a node that serves no subnet**
            // [author, 2026-11-21]: there is no subnet to invite them into
            if (inst.unassigned) continue
            // **at the address members dial, not the one this screen
            // administers** [2026-11-16], and **keyed to the subnet the
            // instance serves** [author, 2026-11-16], so a member's
            // question lands on that subnet's orb
            val at = "${hostOf(inst.at)}:${Launch.QUIC_PORT}"
            // **the operator's own name rides in the invitation** [author,
            // 2026-11-16]: a member who has fetched nothing of this operator
            // still knows whose server it is, which "the patron" does not
            // say to one under several
            // **a first invitation, or a root's move** [author, 2026-11-17]:
            // any other member learns of a move on its failover session,
            // from the node's own record. A subnet this screen cannot place
            // is treated as a root's, so nobody is left with no carrier
            val rooted = inst.subnet == null ||
                Gateway.subnets(by).firstOrNull { it.id.hex() == inst.subnet }?.patron == null
            val owed = Gateway.invitations(by, at, inst.subnet, Gateway.defaultAlias(by)?.take(120))
                .filter { val prior = invitedTo(it.who); prior != at && (prior == null || rooted) }
            val i = owed.firstOrNull() ?: continue
            val compose = Intent(Intent.ACTION_SENDTO, android.net.Uri.parse("smsto:" + android.net.Uri.encode(i.to)))
                .putExtra("sms_body", i.link)
            try {
                @Suppress("DEPRECATION")
                startActivityForResult(compose, COMPOSE_REQUEST)
            } catch (e: android.content.ActivityNotFoundException) {
                // **nothing is marked for an invitation no app took**: they
                // stay owed, and a code at the next meeting still carries one
                Diag.warn("operator.invite", "state" to "no-composer")
                narration.text = "${owed.size} invitation${if (owed.size == 1) "" else "s"} " +
                    "to send for $at, and this phone has no messaging app to send them from."
                return
            }
            composing = true
            rememberInvited(i.who, at)
            Diag.event("operator.invite", "handed" to 1, "owed" to owed.size)
            return
        }
    }

    /** A composer is open over this screen: one invitation at a time. */
    private var composing = false

    @Deprecated("the shell is on startActivityForResult throughout")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(request, result, data)
        if (request != COMPOSE_REQUEST) return
        composing = false
        sendInvitations()
    }

    private fun drawInstances() {
        roll.removeAllViews()
        val allHeld = instances()
        val held = manageAt?.let { target -> allHeld.filter { it.at == target } } ?: allHeld
        // **what its instances are owed is not a thing a screen remembers
        // to do** [2026-11-04; 2026-11-28]: the run renewed, the horizon
        // told and the records re-signed where the address moved all run
        // when this identity attaches ([Upkeep]), looked at or not. The
        // screen asks for the same visit now, and is told only what could
        // not be done.
        Upkeep.now(this, by) { lines ->
            runOnUiThread { narration.text = (listOf(narration.text.toString()) + lines).filter { it.isNotBlank() }.joinToString("\n") }
        }
        // **and the invitations the same way**, for the same reason the
        // horizon is caught up here rather than hung off a button. The one
        // difference is that a message is outward and costs its reader
        // something, so it goes **once per node address** and not once per
        // drawing, and a node at a new address is a new invitation — which
        // is the case that prompted the feature, an operator not owning
        // their address space [author, 2026-11-04].
        sendInvitations()
        if (held.isEmpty()) {
            roll.addView(
                TextView(this).apply {
                    textSize = 13f
                    setTextColor(Palette.now.sub)
                    text = if (manageAt != null) {
                        "This node is no longer registered on this device."
                    } else {
                        "none yet — a node serves one subnet, and this is where every one you run is administered"
                    }
                },
            )
            return
        }
        // what an instance serving no subnet can be assigned to, asked of
        // the kernel once for the whole list
        val assignable = if (OperatorStore.unassigned(held).isEmpty()) {
            emptyList()
        } else {
            OperatorStore.assignable(Gateway.subnets(by).map(Meet.Scope::of))
        }
        held.forEach { i ->
            roll.addView(
                TextView(this).apply {
                    textSize = 15f
                    typeface = Type.bold
                    text = i.label
                },
            )
            roll.addView(
                TextView(this).apply {
                    textSize = 13f
                    typeface = Type.mono
                    setTextColor(Palette.now.sub)
                    text = i.at
                },
            )
            if (i.unassigned) assignControl(i, assignable)
            roll.addView(
                Button(this).apply {
                    text = "Open its administration page"
                    setOnClickListener {
                        startActivity(
                            Intent(this@OperatorActivity, NodePageActivity::class.java).putExtra("by", by)
                                .putExtra("at", i.at),
                        )
                    }
                },
            )
            // **a machine whose node did not start is tried again from
            // here** [author, 2026-11-28]: its first boot run again, and
            // enrolled when its node answers
            if (i.remoteId.isNotEmpty() && stalled(i.label)) {
                roll.addView(
                    Button(this).apply {
                        text = "Try again"
                        setOnClickListener { tryAgain(i, this) }
                    },
                )
            }
            // **enrol a launched/unenrolled instance directly from its row**
            // (`Robot/future-features.md` §3): fills address, token, and endpoint
            // and opens the Maintenance section.
            val savedToken = tokenFor(i.at)
            if (savedToken != null || stalled(i.label)) {
                roll.addView(
                    Button(this).apply {
                        text = "Enroll"
                        setOnClickListener {
                            atField.setText(i.at)
                            if (savedToken != null) tokenField.setText(savedToken)
                            if (i.endpoint.isNotEmpty()) endpointField.setText(i.endpoint)
                            maintenanceBox.visibility = View.VISIBLE
                            maintenanceToggle.text = "Maintenance ▾"
                            narration.text = "Filled enrollment fields for ${i.at}; review and tap \"Check the proof, then enroll\"."
                        }
                    },
                )
            }
            roll.addView(
                Button(this).apply {
                    text = "Forget it here"
                    setOnClickListener {
                        forget(i.at)
                        drawInstances()
                    }
                },
            )
            // the machine itself, where this client launched it (H1)
            if (i.remoteId.isNotEmpty()) {
                roll.addView(
                    Button(this).apply {
                        text = "Move it to a new machine"
                        setOnClickListener { move(i, this) }
                    },
                )
                roll.addView(
                    Button(this).apply {
                        text = "Destroy the machine at ${i.provider}"
                        setOnClickListener { confirmDestroy(i) }
                    },
                )
            }
        }
    }

    /**
     * **Assign an instance serving no subnet, here** [author, 2026-11-21:
     * "Both A and B until all nodes are assigned"]: one button per subnet
     * this key holds a position in, labelled as the scope chooser labels
     * it, beside the question every adoption as patron asks. Holding none,
     * it says so and offers nothing: a subnet comes from an adoption.
     * Choosing one signs both records on that subnet's line
     * ([OperatorStore.assign]), and the list is drawn again from what the
     * record says then.
     */
    private fun assignControl(i: Instance, to: List<Meet.Scope>) {
        roll.addView(
            TextView(this).apply {
                textSize = 13f
                setTextColor(Palette.now.sub)
                text = if (to.isEmpty()) {
                    "serves no subnet yet: you hold a position in none, and a subnet comes from an adoption, " +
                        "which asks whether this node serves it"
                } else {
                    "serves no subnet yet: choose one of yours here, or answer an adoption's question as its patron"
                }
            },
        )
        to.forEach { s ->
            roll.addView(
                Button(this).apply {
                    text = "Serve ${s.label()}"
                    setOnClickListener {
                        isEnabled = false
                        narration.text = "signing its records for ${s.label()}…"
                        Thread {
                            // the record as it stands, so a second press
                            // after the first went signs nothing again
                            val now = instances().firstOrNull { it.at == i.at }?.takeIf { it.unassigned }
                            val said = if (now == null) {
                                "${i.at} no longer serves no subnet here, so nothing was signed"
                            } else {
                                val placed = OperatorStore.assign(this@OperatorActivity, by, now, s)
                                val state = if (placed.taken) "assigned" else "refused"
                                Diag.event("operator.assign", "state" to state, "subnet" to s.id.take(8))
                                (if (placed.taken) "it serves ${s.label()}: " else "it was not assigned, and serves no subnet yet: ") +
                                    placed.said.joinToString("; ")
                            }
                            runOnUiThread {
                                if (isFinishing) return@runOnUiThread
                                narration.text = said
                                isEnabled = true
                                drawInstances()
                            }
                        }.start()
                    }
                },
            )
        }
    }

    /**
     * **The key that controls the machines this identity launched.**  The
     * public line first, because that is what is already on them; then
     * the private half on asking again, with what holding it means said
     * before it appears rather than after.
     */
    private fun showControlKey() {
        val line = Gateway.hostControlPublicKey(by)
        if (line == null) {
            narration.text = "this device holds no seed, so it derives no key"
            return
        }
        AlertDialog.Builder(this)
            .setTitle("Node-control ssh key")
            .setMessage(
                "This is on every machine you have launched, in root's " +
                    "authorized_keys:\n\n$line\n\n" +
                    "The private half is what ssh needs. Anyone who has it has a " +
                    "shell on those machines. It is derived from this identity, so " +
                    "it is not stored anywhere and a device restored from your " +
                    "phrase derives it again.",
            )
            .setPositiveButton("Copy the public line") { _, _ -> copy("the public line", line) }
            .setNeutralButton("Show the private key") { _, _ -> showPrivateKey() }
            .setNegativeButton("Close", null)
            .show()
    }

    private fun showPrivateKey() {
        val key = Gateway.hostControlPrivateKey(by)
        if (key == null) {
            narration.text = "this device holds no seed, so it derives no key"
            return
        }
        val text = TextView(this).apply {
            textSize = 10f
            typeface = Type.mono
            setTextIsSelectable(true)
            this.text = key
            setPadding(Screen.gutter(context), 12, Screen.gutter(context), 12)
        }
        AlertDialog.Builder(this)
            .setTitle("The private key — a secret")
            .setView(ScrollView(this).apply { addView(text) })
            .setPositiveButton("Copy") { _, _ -> copy("the private key", key) }
            .setNegativeButton("Close", null)
            .show()
        Diag.event("operator", "op" to "control-key", "state" to "shown")
    }

    private fun copy(what: String, value: String) {
        val clip = getSystemService(android.content.ClipboardManager::class.java)
        if (clip == null) {
            narration.text = "this device offers no clipboard"
            return
        }
        clip.setPrimaryClip(android.content.ClipData.newPlainText("rhtn-host-control", value))
        narration.text = "$what is on the clipboard"
    }

    private fun field(hint: String, value: String = "", numeric: Boolean = false, secret: Boolean = false): EditText =
        EditText(this).apply {
            this.hint = hint
            setText(value)
            textSize = 15f
            if (numeric) {
                inputType = InputType.TYPE_CLASS_NUMBER
            } else if (secret) {
                // a provider's token is a key: not shown, not suggested,
                // not read off the screen by a dump
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            } else {
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                typeface = Type.mono
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by") ?: run {
            Diag.warn("operator.opened", "why" to "no identity named")
            finish()
            return
        }
        manageAt = intent.getStringExtra(EXTRA_NODE_AT)?.takeIf { it.isNotBlank() }

        val at = field("the node's machine — its address")
        val token = field("its enrollment token — 64 hex digits")
        val credentials = field("credentials, 48 hours each", "7", numeric = true)
        val endpoint = field("the address to publish — host:port, or blank")
        atField = at
        tokenField = token
        endpointField = endpoint

        narration = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.sub)
            text = ""
        }
        // **the operator's own key, shown on the one screen that is about
        // their machines** (`rhtn_crypto::ssh`): the public line is what a
        // launch installs, and the private half is a secret this shell
        // shows and never writes. It is derived, so showing it again is
        // not a second copy of anything.
        controlKey = Button(this).apply {
            text = "Show this identity's node-control ssh key"
            setOnClickListener { showControlKey() }
        }
        // **a package offered for installation** [author, 2026-11-02]: a
        // link opens this client on its own (the manifest's intent
        // filter), and this is the way in for one that arrived by some
        // route with no handler — a page read on a desktop, a code
        // somebody read out. It authorises nothing either way
        // ([OfferingActivity]).
        offering = Button(this).apply {
            text = "Install a package from an offering"
            setOnClickListener {
                startActivity(Intent(this@OperatorActivity, OfferingActivity::class.java).putExtra("by", by))
            }
        }
        open = Button(this).apply {
            text = "Open its administration page"
            isEnabled = false
            setOnClickListener {
                pageAt?.let {
                    startActivity(
                        Intent(this@OperatorActivity, NodePageActivity::class.java).putExtra("by", by)
                            .putExtra("at", it),
                    )
                }
            }
        }
        // **which subnet the instance serves** [author, 2026-10-15]: one
        // it holds a position in, chosen here; where it holds one, that one
        val scopes = Gateway.subnets(by).map(Meet.Scope::of)
        chosen = scopes.singleOrNull()
        val choice = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            // **one chooser for both ways of enrolling** [author, 2026-10-25]:
            // the launch below needs this choice too, and when it sat in the
            // by-hand section it looked like the by-hand section's alone
            if (scopes.size <= 1) {
                addView(
                    TextView(this@OperatorActivity).apply {
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        text = when (val s = scopes.singleOrNull()) {
                            null -> "you hold a position in no subnet yet; a node enrolled now serves none"
                            else -> "your one subnet, ${s.label()}: a node enrolled here serves it"
                        }
                    },
                )
            }
            if (scopes.size > 1) {
                addView(
                    TextView(this@OperatorActivity).apply {
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        text = "You hold positions in several; choose which one this node serves:"
                    },
                )
                val group = android.widget.RadioGroup(this@OperatorActivity)
                scopes.forEachIndexed { n, s ->
                    group.addView(
                        android.widget.RadioButton(this@OperatorActivity).apply {
                            id = n + 1
                            text = s.label()
                            setOnClickListener { chosen = s }
                        },
                    )
                }
                addView(group)
            }
        }

        val go = Button(this).apply {
            text = "Check the proof, then enroll"
            setOnClickListener {
                if (scopes.size > 1 && chosen == null) {
                    narration.text = "choose which subnet the node serves first"
                    return@setOnClickListener
                }
                isEnabled = false
                narration.text = "asking ${at.text}…"
                open.isEnabled = false
                val ask = Ask(
                    at = at.text.toString().trim(),
                    token = token.text.toString().trim(),
                    credentials = credentials.text.toString().trim().toIntOrNull() ?: 7,
                    endpoint = endpoint.text.toString().trim().ifEmpty { null },
                    // the line the records are signed on (§7.6)
                    subnet = chosen?.id?.takeIf { it.length == 64 },
                )
                // **off the main thread**: this is several round trips to a
                // host that may not answer, and a screen that froze while
                // waiting would tell its operator nothing
                Thread {
                    val enrolled = Gateway.enrol(
                        by,
                        ask.at,
                        ask.token,
                        ask.credentials,
                        ask.endpoint,
                        ask.subnet,
                    )
                    val said = enrolled.said
                    runOnUiThread {
                        narration.text = said.joinToString("\n")
                        isEnabled = true
                        // the page is offered only where every required object landed
                        pageAt = ask.at.takeIf { enrolled.ok }
                        open.isEnabled = pageAt != null
                        // and an instance that took its run is one this
                        // operator administers from now, under its subnet
                        if (pageAt != null) {
                            val s = chosen
                            val none = said.contains(Gateway.SERVES_NONE)
                            remember(
                                Instance(
                                    ask.at,
                                    s?.id,
                                    if (none) NO_SUBNET else s?.label() ?: "a node (subnet not named)",
                                    unassigned = none,
                                    endpoint = ask.endpoint.orEmpty(),
                                ),
                            )
                            forgetToken(ask.at)
                            drawInstances()
                            // **and it is told who is in the horizon it
                            // serves** [author, 2026-11-04]: a node learns
                            // its members from the table its operator
                            // maintains, not from a replay it has no reach
                            // to judge. Off this thread, since it is a row
                            // per member over the network, and the operator
                            // is told the count rather than asked anything.
                            assertHorizon(ask.at, narration)
                            // **and this device serves from it** [bench,
                            // 2026-11-30]: the manual / "Enrol" button path
                            // previously omitted `serveFrom`, leaving an
                            // operator who destroyed an old droplet and
                            // enrolled a replacement stuck re-dialling the
                            // destroyed IP.
                            val ep = ask.endpoint?.takeIf { it.isNotBlank() }
                            if (ep != null) {
                                Gateway.keyhash(by)?.let { me ->
                                    Attachments.serveFrom(by, this@OperatorActivity, me, ep)
                                }
                            }
                        }
                    }
                }.start()
            }
        }

        val singleNode = manageAt != null
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(Screen.gutter(context), 24, Screen.gutter(context), 48)
            if (!singleNode) {
                addView(
                    TextView(this@OperatorActivity).apply {
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        setPadding(0, 0, 0, 24)
                        text = "A node holds no seed. It mints a transport key and waits for a " +
                            "run you sign over it — and for the endpoint record and anchor entry it " +
                            "cannot sign for itself. Nothing is signed until the proof checks that " +
                            "the key is that node's."
                    },
                )
            }
            addView(
                TextView(this@OperatorActivity).apply {
                    setPadding(0, 8, 0, 8)
                    textSize = 12f
                    typeface = Type.bold
                    setTextColor(Palette.now.sub)
                    text = if (singleNode) "Selected node" else "Nodes you run"
                },
            )
            roll = LinearLayout(this@OperatorActivity).apply { orientation = LinearLayout.VERTICAL }
            addView(roll)
            if (!singleNode) {
                addView(
                    TextView(this@OperatorActivity).apply {
                        setPadding(0, 32, 0, 8)
                        textSize = 12f
                        typeface = Type.bold
                        setTextColor(Palette.now.sub)
                        text = "Which of your subnets the node serves"
                    },
                )
                addView(choice)
                addView(
                    TextView(this@OperatorActivity).apply {
                        setPadding(0, 32, 0, 8)
                        textSize = 12f
                        typeface = Type.bold
                        setTextColor(Palette.now.sub)
                        text = "Launch one at a provider"
                    },
                )
                addView(launchSection(credentials, at, token, endpoint))
            }
            addView(
                TextView(this@OperatorActivity).apply {
                    setPadding(0, 32, 0, 8)
                    textSize = 12f
                    typeface = Type.mono
                    setTextColor(Palette.now.sub)
                    text = "A package's distributor publishes one link or code carrying the " +
                        "image, a suggested authority and port, and the package's own " +
                        "manifest. Opening one fills this screen's install and nothing more: " +
                        "the resource is minted here, the owner is you, and which node it " +
                        "goes on is your choice."
                },
            )
            addView(offering)
            // **Maintenance: manual enrolment and derived SSH key** — tucked behind
            // one toggle so routine operators stay on the guided launch path.
            maintenanceBox = LinearLayout(this@OperatorActivity).apply {
                orientation = LinearLayout.VERTICAL
                visibility = View.GONE
                if (!singleNode) {
                    addView(
                        TextView(this@OperatorActivity).apply {
                            setPadding(0, 16, 0, 8)
                            textSize = 12f
                            typeface = Type.bold
                            setTextColor(Palette.now.sub)
                            text = "Enroll one by hand"
                        },
                    )
                    listOf(at, token, credentials, endpoint).forEach { addView(it) }
                    addView(go)
                    addView(open)
                }
                addView(
                    TextView(this@OperatorActivity).apply {
                        setPadding(0, 24, 0, 8)
                        textSize = 12f
                        typeface = Type.bold
                        setTextColor(Palette.now.sub)
                        text = "Your way in to the machines you rent"
                    },
                )
                addView(
                    TextView(this@OperatorActivity).apply {
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        text = "Every machine you launch takes an ssh key this identity " +
                            "derives, so you have a shell on it. It is derived from your own " +
                            "signing key: restore this identity from its phrase on any device " +
                            "and the same key comes back, which is how a machine outlives the " +
                            "phone that launched it."
                    },
                )
                addView(controlKey)
            }
            maintenanceToggle = Button(this@OperatorActivity).apply {
                text = if (singleNode) "SSH key ▸" else "Maintenance ▸"
                setOnClickListener {
                    val opening = maintenanceBox.visibility != View.VISIBLE
                    maintenanceBox.visibility = if (opening) View.VISIBLE else View.GONE
                    text = if (singleNode) {
                        if (opening) "SSH key ▾" else "SSH key ▸"
                    } else {
                        if (opening) "Maintenance ▾" else "Maintenance ▸"
                    }
                }
            }
            addView(maintenanceToggle)
            addView(maintenanceBox)
            addView(
                TextView(this@OperatorActivity).apply {
                    setPadding(0, 32, 0, 8)
                    textSize = 12f
                    typeface = Type.bold
                    setTextColor(Palette.now.sub)
                    text = "What happened"
                },
            )
            addView(narration)
            drawInstances()
        }
        val headerTitle = if (singleNode) {
            "Manage node (${hostOf(manageAt!!).ifEmpty { manageAt!! }})"
        } else {
            "Operator"
        }
        setContentView(Screen.pinnedPage(this, headerTitle, body))
    }

    /**
     * **H1, the launch** (`Launch`; `light-client-requirements.md` §10): a
     * provider and the credential the operator holds there, a region and a
     * size, then one button that launches the machine, waits for its
     * address and its surface, and runs the enrolment above with the
     * token this client minted. Each step is narrated as the enrolment's
     * are, and a step that fails stops the rest — a machine left running
     * with no run signed is said so, with its id, so it can be destroyed.
     */
    private fun launchSection(
        credentials: EditText,
        atField: EditText,
        tokenField: EditText,
        endpointField: EditText,
    ): LinearLayout {
        // **every provider this build drives, least crowded first**
        // (PRD-11; `light-client-requirements.md` §6): the ordering speaks
        // to this operator's own redundancy rather than the network's, it
        // hides none and it scores none
        val all = Launch.providers().sortedBy { Gateway.crowded(by, it.asn).first }
        var provider = all.first()
        // **and the ordering says what it is** (PRD-11), in the author's
        // own words rather than this screen's: what the table holds is
        // fixed by the kind of thing being disclosed, so the sentence
        // lives in [Disclosure] and is rendered here
        val ordering = TextView(this).apply {
            textSize = 13f
            setTextColor(Palette.now.sub)
            text = Disclosure.words(Disclosure.Topic.PROVISIONING).joinToString("\n\n")
        }
        val heldFor = { p: Launch.Provider -> Gateway.providerCredentials(by)[p.name.lowercase()] ?: "" }
        val credential = field("${provider.name} API token", heldFor(provider), secret = true)
        // the token is the operator's own, made at the provider's page:
        // open it, and say the steps there
        val getToken = Button(this).apply {
            text = "Get a token at ${provider.name}"
            setOnClickListener {
                narration.text = provider.tokenWalkthrough.withIndex()
                    .joinToString("\n") { (n, step) -> "${n + 1}. $step" }
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(provider.tokenPage))) }
                    .onFailure { narration.text = "no browser opened; the page is ${provider.tokenPage}\n\n${narration.text}" }
            }
        }
        val registry = field("registry to pull the node image from", Launch.REGISTRY_DEFAULT)
        val tag = field("image tag", Launch.TAG_DEFAULT)
        val regions = android.widget.Spinner(this)
        val sizes = android.widget.Spinner(this)
        var regionRows: List<Launch.Region> = listOf()
        var sizeRows: List<Launch.Size> = listOf()
        movePick = {
            val region = regionRows.getOrNull(regions.selectedItemPosition)
            val size = sizeRows.getOrNull(sizes.selectedItemPosition)
            if (region == null || size == null) {
                null
            } else {
                Triple(
                    provider,
                    Launch.Plan(region.slug, size.slug, registry = registry.text.toString().trim(), tag = tag.text.toString().trim()),
                    credential.text.toString().trim(),
                )
            }
        }
        // everything the provider offers, before either picker narrows it
        var allRegions: List<Launch.Region> = listOf()
        var allSizes: List<Launch.Size> = listOf()
        // **and how crowded each of this provider's zones already is**
        // (PRD-11), fetched once per provider's region list rather than
        // per draw: the count is of this operator's own horizon and does
        // not change while the screen is open
        var crowding: Map<String, Pair<Int, Boolean>> = mapOf()
        // what the person has settled on; whichever was chosen first stays
        var heldRegion: String? = null
        var heldSize: String? = null

        val about = TextView(this).apply {
            textSize = 13f
            setTextColor(Palette.now.sub)
        }

        /**
         * **Draw both pickers against each other**, and say what the
         * ordering and the marks mean.
         *
         * A region chosen narrows the sizes to those offered there; a size
         * chosen narrows the regions to those offering it. Regions that
         * cannot host a node at all are shown **last and not hidden**,
         * because an operator may know better than this screen, and
         * `light-client-requirements.md` §9's rule is that a refusal
         * renders its reason — a silent reordering is a refusal in
         * disguise.
         */
        fun narrowPickers(regions: android.widget.Spinner, sizes: android.widget.Spinner) {
            // **the order, the narrowing, the marks and the words are
            // `rhtn-shell`'s** [author, 2026-11-29], so every shell draws
            // the same two lists; what is this screen's is the widgets
            val drawn = launchPickers(
                allRegions.map { OfferedRegion(it.slug, it.name) },
                allSizes.map {
                    OfferedSize(it.slug, it.memoryMb.toULong(), it.vcpus.toULong(), it.monthly, it.regions)
                },
                heldSize,
                heldRegion,
                crowding.map { (zone, held) -> Crowded(zone, held.first.toUInt(), held.second) },
            )
            regionRows = drawn.regions.mapNotNull { row -> allRegions.firstOrNull { it.slug == row.slug } }
            sizeRows = drawn.sizes.mapNotNull { row -> allSizes.firstOrNull { it.slug == row.slug } }
            regions.adapter = android.widget.ArrayAdapter(
                this@OperatorActivity,
                android.R.layout.simple_spinner_dropdown_item,
                drawn.regions.map { it.label },
            )
            sizes.adapter = android.widget.ArrayAdapter(
                this@OperatorActivity,
                android.R.layout.simple_spinner_dropdown_item,
                drawn.sizes.map { it.label },
            )
            about.text = drawn.about
        }
        fun describe() {
            val (count, crowded) = Gateway.crowded(by, provider.asn)
            about.text = "${provider.name} (AS${provider.asn}): " +
                (if (crowded) "$count of the parties in your horizon already run there — crowded, though you may still choose it. " else "nobody in your horizon runs there. ") +
                "That speaks to your own redundancy, not the network's."
        }
        describe()
        // **which one of them**, chosen here: a build driving two
        // providers and offering one would be choosing for the operator
        val chooser = android.widget.Spinner(this).apply {
            adapter = android.widget.ArrayAdapter(
                this@OperatorActivity,
                android.R.layout.simple_spinner_dropdown_item,
                all.map { p ->
                    val (count, crowded) = Gateway.crowded(by, p.asn)
                    "${p.name} (AS${p.asn})" + if (crowded) "  — $count in your horizon" else ""
                },
            )
            onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
                override fun onItemSelected(
                    parent: android.widget.AdapterView<*>?,
                    view: android.view.View?,
                    position: Int,
                    id: Long,
                ) {
                    provider = all[position]
                    describe()
                    getToken.text = "Get a token at ${provider.name}"
                    credential.hint = "${provider.name} API token"
                    credential.setText(heldFor(provider))
                    // what was fetched was the provider chosen then: a
                    // region of one provider is not a region of another
                    regionRows = listOf()
                    sizeRows = listOf()
                    // a zone label is this provider's own word, so the
                    // counts go with its list (design §3.4)
                    crowding = mapOf()
                    val empty = android.widget.ArrayAdapter(
                        this@OperatorActivity,
                        android.R.layout.simple_spinner_dropdown_item,
                        listOf<String>(),
                    )
                    regions.adapter = empty
                    sizes.adapter = empty
                }

                override fun onNothingSelected(parent: android.widget.AdapterView<*>?) {}
            }
        }
        val fetch = Button(this).apply {
            text = "Fetch regions and sizes"
            setOnClickListener {
                val cred = credential.text.toString().trim()
                if (cred.isEmpty()) { narration.text = "paste the ${provider.name} API token first"; return@setOnClickListener }
                isEnabled = false
                narration.text = "asking ${provider.name}…"
                Thread {
                    val r = provider.regions(cred)
                    val s = provider.sizes(cred)
                    runOnUiThread {
                        isEnabled = true
                        if (r.isFailure || s.isFailure) {
                            val why = (r.exceptionOrNull() ?: s.exceptionOrNull())?.message
                            narration.text = tokenRefused(provider, why) ?: why ?: "refused"
                            return@runOnUiThread
                        }
                        allRegions = r.getOrThrow().filter { it.available }
                        allSizes = s.getOrThrow().sortedBy { it.monthly }
                        // **the zone half of PRD-11** [author,
                        // 2026-11-06]: the provider chooser above orders
                        // by ASN, and this orders that provider's own
                        // places, the pair being what disperses
                        crowding = Gateway.crowdedZones(by, provider.asn, allRegions.map { it.slug })
                        // **the two pickers constrain each other**
                        // (`Robot/future-features.md` entry 2): both lists
                        // already knew how they intersect — a size carries
                        // the regions it is offered in — and the screen
                        // populated them independently, so many pairs a
                        // person could choose were refused at creation.
                        narrowPickers(regions, sizes)
                        // **whichever was chosen first stays chosen**
                        // (entry 2): a listener that re-narrowed on every
                        // redraw would move the selection under the
                        // person's thumb
                        regions.onItemSelectedListener =
                            object : android.widget.AdapterView.OnItemSelectedListener {
                                override fun onItemSelected(
                                    parent: android.widget.AdapterView<*>?,
                                    view: android.view.View?,
                                    position: Int,
                                    id: Long,
                                ) {
                                    val picked = regionRows.getOrNull(position) ?: return
                                    if (heldRegion == picked.slug) return
                                    heldRegion = picked.slug
                                    heldSize = null
                                    narrowPickers(regions, sizes)
                                }

                                override fun onNothingSelected(p: android.widget.AdapterView<*>?) = Unit
                            }
                        sizes.onItemSelectedListener =
                            object : android.widget.AdapterView.OnItemSelectedListener {
                                override fun onItemSelected(
                                    parent: android.widget.AdapterView<*>?,
                                    view: android.view.View?,
                                    position: Int,
                                    id: Long,
                                ) {
                                    val picked = sizeRows.getOrNull(position) ?: return
                                    if (heldSize == picked.slug) return
                                    // a size chosen while a region is held
                                    // narrows nothing further: the region
                                    // already decided this list
                                    if (heldRegion != null) return
                                    heldSize = picked.slug
                                    narrowPickers(regions, sizes)
                                }

                                override fun onNothingSelected(p: android.widget.AdapterView<*>?) = Unit
                            }
                        // the credential is kept once it has worked, and
                        // travels in the backup from here
                        Gateway.holdProviderCredential(by, provider.name.lowercase(), cred)?.let { narration.text = it }
                            ?: run { narration.text = "${regionRows.size} regions, ${sizeRows.size} sizes" }
                    }
                }.start()
            }
        }
        val go = Button(this).apply {
            text = "Launch, wait for it, then enroll"
            setOnClickListener {
                val cred = credential.text.toString().trim()
                val region = regionRows.getOrNull(regions.selectedItemPosition)
                val size = sizeRows.getOrNull(sizes.selectedItemPosition)
                if (cred.isEmpty() || region == null || size == null) {
                    narration.text = "fetch the regions and sizes first, and pick one of each"
                    return@setOnClickListener
                }
                val scopes = Gateway.subnets(by).map(Meet.Scope::of)
                if (scopes.size > 1 && chosen == null) {
                    narration.text = "choose which subnet the node serves first"
                    return@setOnClickListener
                }
                val material = Gateway.materialHex(by) ?: run { narration.text = "the kernel is not running"; return@setOnClickListener }
                isEnabled = false
                val plan = Launch.Plan(region.slug, size.slug, registry = registry.text.toString().trim(), tag = tag.text.toString().trim())
                val minted = Launch.token()
                // **the machine's ssh host key is minted here and pinned
                // before anything reaches it** [author, 2026-11-27]: the
                // surface is reached over that ssh, so the first session
                // already knows the machine it is talking to
                // (`rhtn_launch::host_key_section`)
                val hostKey = uniffi.rhtn_ffi.launchHostKey()
                val creds = credentials.text.toString().trim().toIntOrNull() ?: 7
                val subnet = chosen?.id?.takeIf { it.length == 64 }
                val label = chosen?.label() ?: "a node (subnet not named)"
                Thread {
                    val said = mutableListOf<String>()
                    fun show() = runOnUiThread { narration.text = said.joinToString("\n") }
                    val launched = provider.launch(cred, plan, "rhtn-${minted.take(8)}", Launch.userData(by, material, minted, plan.registry, plan.tag, hostKey = hostKey))
                    val id = launched.getOrElse {
                        said += tokenRefused(provider, it.message) ?: "launch refused: ${it.message}"; show(); runOnUiThread { isEnabled = true }; return@Thread
                    }.id
                    said += "${provider.name} created machine $id in ${region.slug}; waiting for its address"; show()
                    var ip: String? = null
                    val deadline = System.currentTimeMillis() + 5 * 60_000
                    while (ip == null && System.currentTimeMillis() < deadline) {
                        Thread.sleep(5_000)
                        val st = provider.standing(cred, id).getOrNull() ?: continue
                        if (st.status == "active" && st.ipv4 != null) ip = st.ipv4
                    }
                    if (ip == null) {
                        said += "no address within five minutes; the machine $id is running at ${provider.name} and can be destroyed from the list"
                        remember(Instance("", subnet, "$label — launching, no address", provider.name.lowercase(), id, Launch.RUNNER_VERSION))
                        show(); runOnUiThread { isEnabled = true; drawInstances() }; return@Thread
                    }
                    // an instance is named by its machine's address: its
                    // surface is a socket there, behind the machine's ssh
                    val surface = ip
                    OperatorStore.pinHostKey(this@OperatorActivity, by, surface, hostKey.publicLine)
                    said += "address $ip; waiting for the node to install, pull the image and open its surface"; show()
                    val began = System.currentTimeMillis()
                    val up = began + 8 * 60_000
                    var answered = false
                    // **the wait says what it is waiting for, and stops as
                    // soon as the answer is known** [author, 2026-11-02].
                    // **What the machine is doing is read from the
                    // machine** [author, 2026-11-28]: its own record of
                    // its first boot, over its ssh ([Launch.boot]), so a
                    // step that failed for good ends the wait with what
                    // it said. A machine that answers ssh and keeps no
                    // record has had its engine and its pull by the end
                    // of a first boot's time ([Launch.silence]).
                    var reachedSsh = false
                    var waited = 0L
                    var boot: Launch.Boot? = null
                    while (!answered && System.currentTimeMillis() < up) {
                        Thread.sleep(10_000)
                        waited = (System.currentTimeMillis() - began) / 1000
                        answered = Provision.fetch(by, surface).isSuccess
                        if (answered) break
                        reachedSsh = Launch.reachable(ip, 22)
                        boot = if (reachedSsh) Launch.boot(by, surface, provider.name, id) else null
                        if (boot?.failed == true) break
                        if (boot == null && reachedSsh && waited >= Launch.firstBootSeconds()) break
                        // one progress line, replaced rather than piled up
                        if (said.isNotEmpty() && said.last().startsWith("waiting ")) {
                            said.removeAt(said.size - 1)
                        }
                        said += boot?.lines ?: Launch.silence(reachedSsh, false, waited, false, surface, provider.name, id)
                        show()
                    }
                    if (!answered) {
                        // **what it was, in the machine's own words where
                        // it kept them**, and remembered with what a
                        // second try needs to enrol it ([tryAgain])
                        if (said.isNotEmpty() && said.last().startsWith("waiting ")) {
                            said.removeAt(said.size - 1)
                        }
                        said += boot?.takeIf { it.failed }?.lines
                            ?: Launch.silence(reachedSsh, false, waited, true, surface, provider.name, id)
                        val how = boot?.takeIf { it.failed }?.label ?: Launch.silenceLabel(reachedSsh, false, waited, true)
                        remember(
                            Instance(
                                surface, subnet, "$label$NOT_STARTED$how", provider.name.lowercase(), id, Launch.RUNNER_VERSION,
                                endpoint = "$ip:${Launch.QUIC_PORT}", asn = provider.asn, zone = region.slug,
                            ),
                        )
                        rememberToken(surface, minted)
                        show(); runOnUiThread { isEnabled = true; drawInstances() }; return@Thread
                    }
                    said += "its surface answers; enrolling"; show()
                    // **the launch knows where it put the machine, so the
                    // records it signs say so** [author, 2026-11-06]: the
                    // ASN and the provider's own zone label ride in the
                    // endpoint record and the anchor entry, which is what
                    // the next operator's ordering reads
                    // (`light-client-requirements.md` §6)
                    val enrolled = Gateway.enrol(
                        by,
                        surface, minted, creds, "$ip:${Launch.QUIC_PORT}", subnet,
                        provider.asn, region.slug,
                    )
                    said += enrolled.said
                    val took = enrolled.ok
                    runOnUiThread {
                        narration.text = said.joinToString("\n")
                        isEnabled = true
                        if (took) {
                            val none = said.contains(Gateway.SERVES_NONE)
                            remember(
                                Instance(
                                    surface, subnet, if (none) NO_SUBNET else label, provider.name.lowercase(), id,
                                    Launch.RUNNER_VERSION,
                                    unassigned = none,
                                    endpoint = "$ip:${Launch.QUIC_PORT}",
                                    asn = provider.asn,
                                    zone = region.slug,
                                ),
                            )
                            forgetToken(surface)
                            // **the launch enrols too, and this is the path
                            // a new machine actually takes** [2026-11-04]:
                            // the first wiring of this put it only on the
                            // separate enrolment flow, so a node launched
                            // from here was never told its horizon.
                            assertHorizon(surface, narration)
                            // **and this device serves from it, without
                            // being asked** [author, 2026-11-04]:
                            // "attachment is not a separate act. The
                            // operator should attach upon launch". The key
                            // is this device's own, because an operator's
                            // node speaks as its operator; the address is
                            // the machine it just launched.
                            Gateway.keyhash(by)?.let { me ->
                                Attachments.serveFrom(by, this@OperatorActivity, me, "$ip:${Launch.QUIC_PORT}")
                            }
                            atField.setText(surface)
                            tokenField.setText(minted)
                            endpointField.setText("$ip:${Launch.QUIC_PORT}")
                            pageAt = surface
                            open.isEnabled = true
                            drawInstances()
                        } else {
                            // keep the instance and token so "Try again" can finish enrolment
                            remember(
                                Instance(
                                    surface, subnet, "$label${NOT_STARTED}${STALLED.last()}", provider.name.lowercase(), id,
                                    Launch.RUNNER_VERSION,
                                    endpoint = "$ip:${Launch.QUIC_PORT}",
                                    asn = provider.asn,
                                    zone = region.slug,
                                ),
                            )
                            rememberToken(surface, minted)
                            drawInstances()
                        }
                    }
                }.start()
            }
        }
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(TextView(this@OperatorActivity).apply { textSize = 12f; setTextColor(Palette.now.sub); text = "Provider" })
            // **what the ordering below means, before the list of it**
            // (PRD-11): a person reading a sorted list is owed the basis
            // of the sort before they act on it
            addView(ordering)
            addView(chooser)
            addView(about)
            addView(getToken)
            addView(credential)
            addView(fetch)
            addView(TextView(this@OperatorActivity).apply { textSize = 12f; setTextColor(Palette.now.sub); text = "Region" })
            addView(regions)
            addView(TextView(this@OperatorActivity).apply { textSize = 12f; setTextColor(Palette.now.sub); text = "Size" })
            addView(sizes)
            addView(registry)
            addView(tag)
            addView(go)
        }
    }

    /**
     * **Destroy a machine this client launched**, at the provider, with
     * the credential held there: the one lifecycle act beyond enrol and
     * renew that H1 gives an operator, and only for what H1 launched.
     */
    /**
     * **Move a node to a new machine, its state and its blocks with it**
     * (`infra-client-requirements.md` §9.4) [author, 2026-11-16: "a
     * deliberate re-homing of the node"]: launch the machine the launch
     * section below is set to, with a host key minted here; ask the node
     * to send itself there, pinned to that key; wait for the node to
     * answer at the new machine; sign its records for the new
     * address; then let the old machine go. The members are invited at
     * the new address when the list is drawn, as for any new address.
     *
     * **A fresh node after an outage is not this**: a machine launched and
     * enrolled anew is invited the same way, and its members accept it
     * because it is signed by this operator.
     */
    private fun move(drawn: Instance, button: Button) {
        // **the record as it stands, not as the row was drawn** [bench,
        // 2026-11-17]: a runner given since the list was drawn is in the
        // store and not in the row, and the move refused a machine that
        // had just taken runner 3
        val i = instances().firstOrNull { it.at == drawn.at } ?: drawn
        val pick = movePick?.invoke() ?: run {
            narration.text = "choose where it goes in the launch section: a provider, a region and a size"
            return
        }
        val (provider, plan, cred) = pick
        if (cred.isEmpty()) {
            narration.text = "no ${provider.name} credential is held; paste it in the launch section first"
            return
        }
        // **a machine launched before moves existed cannot be brought up to
        // one** [author, 2026-11-17]: what it can do instead is a fresh node,
        // whose members accept it because this operator signed it
        if (i.runner == 1) {
            narration.text = Runner.EARLIER
            return
        }
        val oldCred = Gateway.providerCredentials(by)[i.provider]
        val oldProvider = Launch.providers().firstOrNull { it.name.lowercase() == i.provider }
        val material = Gateway.materialHex(by) ?: run { narration.text = "the kernel is not running"; return }
        button.isEnabled = false
        Thread {
            val said = mutableListOf<String>()
            fun show() = runOnUiThread { narration.text = said.joinToString("\n") }
            fun stop(why: String) { said += why; show(); runOnUiThread { button.isEnabled = true; drawInstances() } }
            // **the machine being left is brought up to a move first**,
            // before anything is launched, and nothing names that to the
            // operator unless it fails
            Runner.bring(this, by, i.at)?.let { why ->
                return@Thread stop("the machine at ${i.at} could not be readied to move: $why; nothing moved")
            }
            val hostKey = uniffi.rhtn_ffi.launchHostKey()
            val fresh = Launch.token()
            val launched = provider.launch(
                cred,
                plan,
                "rhtn-${fresh.take(8)}",
                Launch.userData(by, material, fresh, plan.registry, plan.tag, hostKey = hostKey),
            )
            val id = launched.getOrElse {
                return@Thread stop((Launch.credentialSaid(it.message) ?: "launch refused: ${it.message}.") + " Nothing moved.")
            }.id
            said += "${provider.name} created machine $id in ${plan.region}; waiting for its address"; show()
            var ip: String? = null
            val deadline = System.currentTimeMillis() + 5 * 60_000
            while (ip == null && System.currentTimeMillis() < deadline) {
                Thread.sleep(5_000)
                val st = provider.standing(cred, id).getOrNull() ?: continue
                if (st.status == "active" && st.ipv4 != null) ip = st.ipv4
            }
            if (ip == null) return@Thread stop("no address within five minutes; machine $id is running at ${provider.name} and nothing moved")
            val surface = ip
            // the key minted for it above is the one it is known by
            OperatorStore.pinHostKey(this, by, surface, hostKey.publicLine)
            said += "address $ip; waiting for it to install"; show()
            // **its own fresh node answering is what says it is ready to
            // receive**: the engine is in, the runner is written
            val up = System.currentTimeMillis() + 8 * 60_000
            while (Provision.fetch(by, surface).isFailure && System.currentTimeMillis() < up) Thread.sleep(10_000)
            if (Provision.fetch(by, surface).isFailure) return@Thread stop("$surface never answered; nothing moved, and machine $id can be destroyed")
            val key = Gateway.hostRunnerPrivateKey(by) ?: return@Thread stop("this device could not derive the key for the machine; nothing moved")
            said += "sending the node to $ip"; show()
            val sent = Provision.act(by, i.at, "move", listOf("to" to ip, "host" to hostKey.publicLine, "key" to key))
            if (sent.isFailure) {
                // **the machine launched for it goes too**: nothing was sent
                // to it, and a machine left running is the operator's cost
                val gone = provider.destroy(cred, id).isSuccess
                if (gone) forget(surface)
                return@Thread stop(
                    "the node would not move: ${sent.exceptionOrNull()?.message}; it still serves at ${i.at}" +
                        if (gone) ", and machine $id is destroyed" else ", and machine $id is still running",
                )
            }
            // **arrived means the node it was is answering there**: it
            // shows a credential this identity signed over the key it
            // offers, which the fresh node it replaced holds none of
            // ([Gateway.own])
            fun arrived(): Boolean = Gateway.own(by, surface).isSuccess
            val landed = System.currentTimeMillis() + 10 * 60_000
            while (!arrived() && System.currentTimeMillis() < landed) Thread.sleep(10_000)
            if (!arrived()) {
                return@Thread stop("the node did not arrive at $ip within ten minutes; if the send failed it is started again at ${i.at}")
            }
            said += "it answers at $ip; signing its records for the new address"; show()
            val point = Gateway.point("$ip:${Launch.QUIC_PORT}", provider.asn, plan.region)
            said += if (i.unassigned) {
                // **a node that serves no subnet has no records to move**
                // [author, 2026-11-21]: its assignment signs them where it
                // is then
                listOf("it serves no subnet yet, so it has no records to sign for the new address")
            } else if (point == null) {
                listOf("$ip is not an address a record can name")
            } else {
                Gateway.readdress(by, surface, listOf(point), i.subnet)
            }
            remember(
                i.copy(
                    at = surface,
                    provider = provider.name.lowercase(),
                    remoteId = id,
                    runner = Launch.RUNNER_VERSION,
                    endpoint = "$ip:${Launch.QUIC_PORT}",
                    asn = provider.asn,
                    zone = plan.region,
                ),
            )
            forget(i.at)
            Gateway.keyhash(by)?.let { me -> Attachments.serveFrom(by, this@OperatorActivity, me, "$ip:${Launch.QUIC_PORT}") }
            if (oldProvider != null && oldCred != null) {
                val gone = oldProvider.destroy(oldCred, i.remoteId)
                said += gone.fold({ "the old machine ${i.remoteId} is destroyed" }, { "the old machine ${i.remoteId} was not destroyed: ${it.message}" })
            }
            said += "moved. Your members are invited at $ip."
            show()
            runOnUiThread { button.isEnabled = true; drawInstances() }
        }.start()
    }

    /**
     * **Run a machine's first boot again, and enrol its node when it
     * answers** [author, 2026-11-28]: for a machine whose node did not
     * start. The wait reads the machine's own record as the launch's did,
     * and ends with what the failing step said where it fails again.
     */
    private fun tryAgain(i: Instance, button: Button) {
        val token = tokenFor(i.at) ?: run {
            narration.text = "this phone did not launch that machine, so it holds nothing to enroll it with"
            return
        }
        button.isEnabled = false
        Thread {
            val said = mutableListOf<String>()
            fun show() = runOnUiThread { narration.text = said.joinToString("\n") }
            fun stop(lines: List<String>) { said += lines; show(); runOnUiThread { button.isEnabled = true; drawInstances() } }
            // **Probe the surface BEFORE restarting first-boot [bench,
            // 2026-11-30]:** calling `Launch.bootAgain` unconditionally when
            // `rhtnd` was already up spawned `rhtn-first-boot` asynchronously
            // (~10 s `podman pull`, then `podman rm -f rhtnd` + `podman run`).
            // The poll loop's `Provision.fetch` immediately hit the *old*
            // container milliseconds before `podman rm -f` killed it, so
            // `Gateway.enrol` ran straight across the 230 ms container restart
            // gap — landing `endpoint-record`, dropping `anchor-entry` and
            // credentials #1–#3 with `ConnectFailed`, and landing #4–#7 on
            // the new container. Check `Provision.fetch` first and only run
            // `bootAgain` when the surface is actually down.
            var answered = Provision.fetch(by, i.at).isSuccess
            var boot: Launch.Boot? = null
            if (!answered) {
                if (!Launch.bootAgain(by, i.at)) {
                    return@Thread stop(listOf("the machine at ${hostOf(i.at)} did not answer, so nothing was tried"))
                }
                said += "waiting for ${hostOf(i.at)}: trying again"; show()
                val up = System.currentTimeMillis() + 10 * 60_000
                while (!answered && System.currentTimeMillis() < up) {
                    Thread.sleep(10_000)
                    answered = Provision.fetch(by, i.at).isSuccess
                    if (answered) break
                    boot = Launch.boot(by, i.at, i.provider, i.remoteId)
                    if (boot?.failed == true) break
                    if (said.isNotEmpty() && said.last().startsWith("waiting ")) said.removeAt(said.size - 1)
                    said += boot?.lines ?: listOf("waiting for ${hostOf(i.at)}")
                    show()
                }
                if (said.isNotEmpty() && said.last().startsWith("waiting ")) said.removeAt(said.size - 1)
                if (!answered) {
                    return@Thread stop(
                        boot?.takeIf { it.failed }?.lines
                            ?: listOf("the node on ${hostOf(i.at)} has not answered yet; try again, or destroy the machine"),
                    )
                }
            }
            said += "its node answers; enrolling"; show()
            val enrolled = Gateway.enrol(by, i.at, token, 7, i.endpoint.ifEmpty { null }, i.subnet, i.asn, i.zone.ifEmpty { null })
            said += enrolled.said
            if (enrolled.ok) {
                val none = said.contains(Gateway.SERVES_NONE)
                remember(i.copy(label = if (none) NO_SUBNET else i.label.substringBeforeLast(NOT_STARTED), unassigned = none))
                forgetToken(i.at)
                assertHorizon(i.at, narration)
                if (i.endpoint.isNotEmpty()) {
                    Gateway.keyhash(by)?.let { me -> Attachments.serveFrom(by, this@OperatorActivity, me, i.endpoint) }
                }
            }
            stop(emptyList())
        }.start()
    }

    /**
     * Where a move goes: the provider, the plan and its credential as the
     * launch section is set now, read when the move begins.
     */
    private var movePick: (() -> Triple<Launch.Provider, Launch.Plan, String>?)? = null

    /**
     * **Asked once before it goes** [author, 2026-11-17]: one tap destroyed
     * a machine, and nothing at the provider brings one back.
     */
    private fun confirmDestroy(i: Instance) {
        AlertDialog.Builder(this)
            .setMessage(
                "Destroy the ${i.label} machine at ${i.at.substringBefore(':')}? " +
                    "Everything on it is gone and cannot be brought back.",
            )
            .setPositiveButton("Destroy") { _, _ -> destroy(i) }
            .setNegativeButton("Keep it", null)
            .show()
    }

    private fun destroy(i: Instance) {
        val provider = Launch.providers().firstOrNull { it.name.lowercase() == i.provider } ?: return
        val cred = Gateway.providerCredentials(by)[i.provider] ?: run {
            narration.text = "no ${provider.name} credential is held; paste it above first"
            return
        }
        narration.text = "destroying machine ${i.remoteId} at ${provider.name}…"
        Thread {
            val r = provider.destroy(cred, i.remoteId)
            runOnUiThread {
                narration.text = r.fold({ "destroyed machine ${i.remoteId}" }, { Launch.credentialSaid(it.message) ?: "destroy refused: ${it.message}" })
                if (r.isSuccess) { forget(i.at); drawInstances() }
            }
        }.start()
    }

    /**
     * **A provider's refusal of the token itself, said as that, with the
     * steps for making another** [author, 2026-11-28]
     * (`light-client-requirements.md` §10): a token expires, and the
     * remedy is a new one from the provider's own page, which the button
     * beside the field opens. Null for any other refusal.
     */
    private fun tokenRefused(provider: Launch.Provider, refusal: String?): String? {
        val said = Launch.credentialSaid(refusal) ?: return null
        return said + "\n\n" + provider.tokenWalkthrough.withIndex()
            .joinToString("\n") { (n, step) -> "${n + 1}. $step" }
    }

    /** What the screen was asked to do, so the thread carries no views. */
    private data class Ask(
        val at: String,
        val token: String,
        val credentials: Int,
        val endpoint: String?,
        val subnet: String?,
    )

    /**
     * **Tell a node this operator administers who is in the horizon it
     * serves**, a row per member (`Robot/deferred-decisions.md`, the
     * horizon as a table its operator maintains).
     *
     * **What the operator is told is a count, and what was refused.** They
     * are not asked anything: a node runs under their authority, and the
     * rows are hex they have no reason to read. A member left out for want
     * of key material is the kernel's decision and is not reported here as
     * a failure, because nothing failed.
     */
    private fun assertHorizon(at: String, narration: TextView) {
        Thread {
            val rows = Gateway.horizonRows(by)
            if (rows.isEmpty()) {
                return@Thread
            }
            val said = Provision.assertHorizon(by, at, rows).fold(
                onSuccess = { p ->
                    val refused = if (p.refused.isEmpty()) {
                        ""
                    } else {
                        "\n" + p.refused.joinToString("\n") { "  refused — $it" }
                    }
                    "the node holds ${p.taken} of ${rows.size} member(s) of its horizon$refused"
                },
                onFailure = { "the horizon could not be sent: ${it.message ?: "refused"}" },
            )
            runOnUiThread { narration.text = "${narration.text}\n$said" }
        }.start()
    }
}
