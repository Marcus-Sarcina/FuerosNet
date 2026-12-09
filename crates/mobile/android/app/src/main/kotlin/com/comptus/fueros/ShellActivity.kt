package com.comptus.fueros

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextUtils
import android.text.style.StyleSpan
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.TextView
import uniffi.rhtn_shell.hostOf
import uniffi.rhtn_shell.relocationAnswers
import uniffi.rhtn_shell.relocationBlocks
import uniffi.rhtn_shell.relocationOwner
import uniffi.rhtn_shell.relocationQuestion

/**
 * **The shell: one screen, a rail down the left and a bar along the
 * foot** (`Robot/light-client-screens.md`, *the shell*).
 *
 * What this replaced: thirteen Activities, one screen each, no chrome of
 * their own and the system gesture for a way back. The design is a
 * persistent rail and foot with the content between them changing.
 *
 * **The launcher since 2026-10-29** [author]. The old Home — a list of
 * destinations — went with the screens that had no place in this
 * navigation: the Settings placeholder, and People, whose scanner and
 * own-code button are the meeting screen's and whose contacts are the
 * Direct screen's. What survives is reached from where the design puts
 * it: the meeting from the rail's own orb, direct messages from the one
 * above it, the catalog from inside a subnet, the serving node and the
 * operator's instances from Options, and authority from a subnet's own
 * options. So the launcher's duties are this screen's: the kernel is
 * brought up here, a provision arrives here, and the bench's levers land
 * here.
 *
 * **[Chrome] decides and this draws.** Which places keep the chrome, what
 * the rail holds, what the foot says and what an orb's mark is are all
 * there, where a test can hold them; the only decisions here are about
 * pixels.
 *
 * **What it does not do yet**, each one named rather than faked: the
 * content views are partial — a place carries the rows that reach the
 * screens already built and says what it does not hold — and the unseen
 * counts are zero everywhere, nothing in the kernel or this shell
 * tracking read state. **All three crowns are real**, out of
 * `subnet_standing` [2026-10-28].
 */
class ShellActivity : Activity() {

    private lateinit var railColumn: LinearLayout
    private lateinit var content: FrameLayout
    private lateinit var footBar: LinearLayout
    private lateinit var rail: ScrollView
    private lateinit var qrOrb: View
    private val loadingFeed = java.util.concurrent.ConcurrentHashMap.newKeySet<Pair<String, String>>()
    private var drawnFeedDigest: Int = 0
    /** Target `(by, subnetId)` when picking a per-subnet profile picture from 2D Subnet Options. */
    private var pickingProfileFor: Pair<String, String>? = null

    /** Where the person is, and where back goes from there ([History]). */
    private val history = History<Chrome.Place>(Chrome.Place.Home)

    private val place: Chrome.Place get() = history.here

    /** The subnets as the rail last read them, for a place that names one. */
    // **every held identity's subnets, each saying whose it is** [author,
    // 2026-11-07]: the rail shows them all at once, and a screen acting
    // inside one acts through the identity that holds it rather than
    // through whichever one is active ([Identities.Owned])
    private var scopes: List<Identities.Owned<uniffi.rhtn_model.Subnet>> = emptyList()

    /** Live-updated `(prefixLine, TextView)` entries on Options, while Options is shown. */
    private val connections = mutableListOf<Pair<String, TextView>>()

    /**
     * **The rail and the foot follow the model's copy of the nouns**
     * ([Model]): redrawn when the subnets, the profiles or the connection
     * change, which the kernel says and the model relays — not on every
     * status line, and not by this screen asking the kernel at each
     * `onStart`. The one thing still asked for here is the profiles
     * themselves (`light-client-requirements.md` §4.3), this being the
     * screen that shows names.
     */
    private val watcher = Model.Watcher { nouns ->
        if (nouns.any {
                it == uniffi.rhtn_model.Noun.SUBNETS || it == uniffi.rhtn_model.Noun.PROFILES ||
                    it == uniffi.rhtn_model.Noun.CONNECTION || it == uniffi.rhtn_model.Noun.RESOURCES ||
                    it == uniffi.rhtn_model.Noun.BOARD
            }
        ) {
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                drawFromModel()
                // **and a subnet's page with its cards and its board**,
                // whose counts move under it [author, 2026-11-23]
                val moved = uniffi.rhtn_model.Noun.RESOURCES in nouns || uniffi.rhtn_model.Noun.BOARD in nouns ||
                    uniffi.rhtn_model.Noun.SUBNETS in nouns || uniffi.rhtn_model.Noun.PROFILES in nouns
                if (place is Chrome.Place.Subnet && moved) show(place)
                if (place is Chrome.Place.Home) show(place)
            }
        }
    }

    private fun feedDigest(): Int {
        val ts = Gateway.front.threads()
        var h = ts.size
        for (t in ts) {
            h = 31 * h + t.messages.size
            h = 31 * h + t.unread
            h = 31 * h + t.peerName.hashCode()
        }
        return h
    }

    private val sink = object : Front.Ui {
        override fun render() {
            val line = Gateway.front.status()
            // **the direct-message orb's count, redrawn as it moves**
            val unseen = Gateway.front.unseen()
            val digest = feedDigest()
            runOnUiThread {
                val live = Attach.statusLine(line)
                connections.forEach { (prefix, tv) -> tv.text = "$prefix\n$live" }
                if (unseen != drawnDirect) drawRail(scopes)
                if (place is Chrome.Place.Home && digest != drawnFeedDigest) {
                    drawnFeedDigest = digest
                    show(place)
                }
            }
        }
    }

    /** The direct-message count the rail was last drawn with. */
    private var drawnDirect = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val c = Palette.now
        // **the chrome is the theme's** [2026-10-29]: `@style/Fueros` drops
        // the title bar and colours the system bars once for every screen

        railColumn = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(0, dp(10), 0, dp(10))
        }
        rail = ScrollView(this).apply {
            setBackgroundColor(Palette.RAIL)
            isVerticalScrollBarEnabled = false
            layoutParams = LinearLayout.LayoutParams(dp(RAIL_DP), LinearLayout.LayoutParams.MATCH_PARENT)
            addView(railColumn)
        }
        content = FrameLayout(this).apply {
            setBackgroundColor(c.ground)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT)
                .apply { weight = 1f }
        }
        val middle = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
            ).apply { weight = 1f }
            addView(rail)
            addView(content)
        }
        footBar = foot()

        val mainColumn = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(c.ground)
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            addView(middle)
            addView(footBar)
        }
        // **Multi-purpose QR scanner orb** [author, 2026-12-02]: slightly
        // larger orb at the bottom-right of the screen, sitting on and rising
        // above the foot bar baseline alongside User Options and Identity Picker
        val qrSize = dp(QR_ORB_DP)
        qrOrb = View(this).apply {
            background = Crowns.qrScanner(focusColour(), Palette.RAIL_INK, c.sunken, dp(2))
            contentDescription = "Scan a QR code"
            isClickable = true
            isFocusable = true
            elevation = dp(4).toFloat()
            layoutParams = FrameLayout.LayoutParams(qrSize, qrSize, Gravity.BOTTOM or Gravity.END)
                .apply { setMargins(0, 0, dp(12), dp(6)) }
            setOnClickListener {
                startActivity(Intent(this@ShellActivity, ScanActivity::class.java).putExtra("by", Identities.focused()))
            }
        }
        val root = FrameLayout(this).apply {
            setBackgroundColor(c.ground)
            addView(mainColumn)
            addView(qrOrb)
        }
        Screen.insetting(root)
        setContentView(root)

        // where a provision arrives, and where the kernel is brought up:
        // both are the launcher's, once
        intent.getStringExtra("provision")?.let { Attachments.provision(this, it) }
        // **no identity yet is the first run's screen** [author,
        // 2026-10-29], not a kernel minting one silently: the person
        // chooses new or restored, sees the material and the phrase, and
        // names themselves; this screen is what they land on after
        if (!Identities.hasIdentity(this)) {
            startActivity(Intent(this, FirstRunActivity::class.java))
            finish()
            return
        }
        // the bench's live stream target, taken in the fieldtest flavour
        // alone (`FuerosApp.streamTo`); the releasable never reads it
        Levers.beforeStart(this, intent)
        // **the identity lever is read before the kernel starts**, since
        // the bring-up is what applies it ([Gateway.requestActive]); every
        // other lever needs a kernel that is already up
        Attachments.start(this)
        Levers.apply(intent)
        go(Chrome.Place.Home)
    }

    /**
     * **A second start lands here, not in [onCreate]**: `am start` on a
     * task whose root this activity already is delivers the intent to the
     * running instance (`singleTop`), which is how the bench reached a
     * phone sitting on its Done screen and nothing happened (run
     * `0c8c8f8-a3-node-1`, 2026-10-24).
     */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        Levers.apply(intent)
    }

    override fun onStart() {
        super.onStart()
        Consent.host(this)
        Gateway.bind(sink)
        Model.watch(watcher)
        drawFromModel()
        if (place is Chrome.Place.Home || place is Chrome.Place.Options || place is Chrome.Place.SubnetOptions) show(place)
        // **ask for what each contact and each subnet published**
        // (`light-client-requirements.md` §4.3): this is the screen that
        // shows names, so it is where the asking belongs; what comes back
        // reaches the rail through the model
        Thread({ Gateway.requestProfiles(Identities.focused()) }, "fueros-profiles").start()
    }

    /**
     * **Draw the rail and the foot from the snapshot.** The foot's name is
     * composed by the kernel (a subnet's own name for this person, else
     * the default) and read off the drawing thread; a kernel up with no
     * default name is a first run cut short, and the name step is where
     * this device goes [author, 2026-10-29].
     */
    private fun drawFromModel() {
        val rows = Model.subnets
        scopes = rows
        colours = Identities.identityColours(this)
        drawRail(rows)
        Thread({
            val mine = Gateway.ownAlias(Identities.focused())
            val unnamed = mine.second.isNotEmpty() &&
                Gateway.defaultAlias(Identities.focused()) == null &&
                FirstRunActivity.owedPhrase == null &&
                Ceremony.meet() == null
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                if (unnamed) {
                    startActivity(
                        Intent(this, FirstRunActivity::class.java)
                            .putExtra(FirstRunActivity.NAME_ONLY, true),
                    )
                    finish()
                    return@runOnUiThread
                }
                drawFoot(mine)
            }
        }, "fueros-foot").start()
    }

    /**
     * Go to `where`, as a visit the history records ([History.go]); going
     * to the place already shown redraws it and records nothing.
     */
    private fun go(where: Chrome.Place) {
        history.go(where)
        show(history.here)
    }

    /** Show `where`, and show or hide the chrome as [Chrome] says. */
    private fun show(where: Chrome.Place) {
        val on = Chrome.chrome(where)
        holdBack(history.holding)
        rail.visibility = if (on) View.VISIBLE else View.GONE
        footBar.visibility = if (on) View.VISIBLE else View.GONE
        qrOrb.visibility = if (on) View.VISIBLE else View.GONE
        connections.clear()
        content.removeAllViews()
        content.addView(view(where))
    }

    /**
     * **Back is the history's while it holds anything** ([History.back]):
     * the previous place, else Home. False is back left to the system,
     * which from Home with nothing behind it leaves the app.
     */
    private fun back(): Boolean {
        val to = history.back() ?: return false
        show(to)
        return true
    }

    /**
     * **API 33 and up: back reaches the shell by a callback**, held only
     * while the history has somewhere to go ([History.holding]), so that
     * from Home with nothing behind it the system's own back, which leaves
     * the app with its predictive animation, is untouched. An app
     * targeting API 36 is not sent [onBackPressed] on an API 36 device
     * at all, so without this back left the app from anywhere. Typed
     * loosely so that no API 33 class is named in a field an API 31
     * device loads.
     */
    private var backCallback: Any? = null

    private fun holdBack(on: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val held = backCallback as android.window.OnBackInvokedCallback?
        if (on && held == null) {
            val callback = android.window.OnBackInvokedCallback { back() }
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                callback,
            )
            backCallback = callback
        } else if (!on && held != null) {
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(held)
            backCallback = null
        }
    }

    /**
     * **Where the callback is not used, back still arrives here**: below
     * API 33, which has no callback, and on 33 to 35, where the platform
     * ignores one unless the manifest opts in. The same rule as [back].
     * Lint asks for AndroidX's dispatcher instead; that would be this
     * shell's first AndroidX runtime library, for what the platform's
     * own callback already does from 33 up.
     */
    @Deprecated("the platform's own, which this overrides deliberately")
    @SuppressLint("GestureBackNavigation")
    override fun onBackPressed() {
        if (!back()) {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }

    // ---- the rail ------------------------------------------------------

    /** Each identity's colour, read with the model and drawn by the rail and the foot. */
    private var colours: Map<String, Int> = emptyMap()

    /** The colour of the identity in focus. */
    private fun focusColour(): Int = Identities.colourOf(colours, Identities.activeIdentity())

    private fun drawRail(subnets: List<Identities.Owned<uniffi.rhtn_model.Subnet>>) {
        railColumn.removeAllViews()
        drawnDirect = Gateway.front.unseen()
        val focusedId = Identities.activeIdentity()
        val suggestSecond = focusedId?.takeIf { Chrome.suggestingSecondPatron(Gateway.lines(it).size) }
        val rungs = Chrome.rail(
            // **what arrived unseen on every thread not muted** [author,
            // 2026-11-23: *"unread DMs should show up as a notification
            // counter on the DM orb"*]
            unseenDirect = drawnDirect,
            // **the rail is every identity's subnets together** [author,
            // 2026-11-07]: a subnet is a place this device belongs to,
            // and which of its identities holds it is not the rail's
            // question — it is the question of whatever acts there
            subnets = subnets.map { o ->
                Chrome.Rung.Subnet(
                    id = o.row.id.hex(),
                    alias = o.row.alias,
                    // **a move of its node to answer marks the orb**
                    // [author, 2026-11-16], and what its resources ask
                    // that waits rolls up into it [author, 2026-11-23]
                    // and what is unread on its board, the client's own count
                    unseen = Chrome.unseen(relocationBlocks(o.row.relocation), launchersOf(o), unreadOn(o)),
                    by = o.by,
                    crown = Chrome.crown(
                        root = o.row.rank.root,
                        operator = o.row.rank.operator,
                        hasSubordinate = o.row.rank.subordinates > 0u,
                    ),
                )
            },
            suggestSecondPatronFor = suggestSecond,
        )
        for (rung in rungs) railColumn.addView(rungView(rung))
    }

    /**
     * **Two orbs open a screen of their own rather than a place**, until
     * the content views land: direct messages are still the
     * conversations screen, and a meeting owns the screen in any case.
     */
    private fun rungView(rung: Chrome.Rung): View = when (rung) {
        is Chrome.Rung.Divider -> View(this).apply {
            setBackgroundColor(Palette.RAIL_DIVIDER)
            layoutParams = LinearLayout.LayoutParams(dp(30), dp(1))
                .apply { setMargins(0, dp(3), 0, dp(13)) }
        }
        // AUTHOR COPY [author, 2026-12-02]
        is Chrome.Rung.Direct -> orb(rung, "Msg.") {
            startActivity(Intent(this, ConversationsActivity::class.java))
        }
        // **Rubin's vase silhouette** [author, 2026-12-02]: no central device
        is Chrome.Rung.Meet -> orb(rung, "") {
            startActivity(Intent(this, MeetActivity::class.java).putExtra("by", Identities.focused()))
        }
        is Chrome.Rung.Subnet -> orb(rung, Chrome.mark(rung.alias, rung.id)) {
            go(Chrome.Place.Subnet(rung.id))
            sweep(rung.id)
        }
        // **Second-patron indicator orb** (PRD-04) [author, 2026-12-02]
        is Chrome.Rung.SecondPatron -> orb(rung, "!") {
            showSecondPatronDialog()
        }
    }

    /** Pop-up explaining single-patron reachability (PRD-04) [author, 2026-12-02]. */
    private fun showSecondPatronDialog() {
        val said = Disclosure.words(Disclosure.Topic.SECOND_PATRON).joinToString("\n\n")
        if (said.isEmpty()) return
        AlertDialog.Builder(this)
            .setMessage(said)
            .setPositiveButton("OK", null)
            .show()
    }

    /**
     * One orb, with its crown beneath it and its count above.
     *
     * **The orb fills the rail less a hair each side** [author,
     * 2026-10-27], and the crown is smaller than the orb and low, so the
     * mark appears to flower out of it rather than be ringed by it.
     */
    private fun orb(rung: Chrome.Rung, mark: String, go: () -> Unit): View {
        val d = dp(RAIL_DP - 2)
        val slot = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(d, d)
                .apply { setMargins(0, 0, 0, dp(11)) }
            contentDescription = Chrome.said(rung)
            isClickable = true
            setOnClickListener { go() }
        }
        val crown = when (rung) {
            is Chrome.Rung.Subnet -> rung.crown
            else -> Chrome.Crown.NONE
        }
        slot.addView(
            View(this).apply {
                background = Crowns.behind(crown)
                layoutParams = FrameLayout.LayoutParams(d, d)
            },
        )
        // **the orb's colour is its identity's** [author, 2026-11-12]:
        // the meeting's that of the one in focus, a subnet's that of
        // the one holding it; direct messages span them all and wear a
        // narrow outline in the active identity's colour [author, 2026-12-02]
        val fillColour = when (rung) {
            is Chrome.Rung.Meet -> focusColour()
            is Chrome.Rung.Subnet -> Identities.colourOf(colours, rung.by)
            else -> Palette.RAIL_ORB
        }
        val face = when (rung) {
            is Chrome.Rung.Meet -> Crowns.rubinVase(fillColour)
            is Chrome.Rung.Direct -> Crowns.outlinedDisc(Palette.RAIL_ORB, focusColour(), dp(2))
            else -> Crowns.disc(fillColour)
        }
        slot.addView(
            TextView(this).apply {
                text = mark
                textSize = when (rung) {
                    is Chrome.Rung.Direct -> 15f
                    is Chrome.Rung.SecondPatron -> 28f
                    else -> 21f
                }
                typeface = Type.bold
                setTextColor(
                    if (rung is Chrome.Rung.SecondPatron) Palette.ALERT else Palette.RAIL_INK,
                )
                gravity = Gravity.CENTER
                background = face
                layoutParams = FrameLayout.LayoutParams(d, d)
            },
        )
        slot.addView(
            View(this).apply {
                background = Crowns.front(crown)
                layoutParams = FrameLayout.LayoutParams(d, d)
            },
        )
        Chrome.badge(unseenOf(rung))?.let { n ->
            slot.addView(
                TextView(this).apply {
                    text = n
                    textSize = 10f
                    typeface = Type.bold
                    setTextColor(Palette.RAIL_INK)
                    gravity = Gravity.CENTER
                    background = Crowns.disc(Palette.COUNT)
                    layoutParams = FrameLayout.LayoutParams(dp(18), dp(18), Gravity.TOP or Gravity.END)
                },
            )
        }
        return slot
    }

    /**
     * **The node actually serving `o`'s holder in this subnet**
     * (`light-client-requirements.md` §4, SES-002) [bench, 2026-11-30]:
     * a member two or more hops down (under a patron who runs no node) is
     * served by an ancestor's node, not by its direct patron. Consults the
     * kernel's `serving_in(subnet)` first and falls back to `patron ?: me`.
     */
    private fun servingNodeOf(o: Identities.Owned<uniffi.rhtn_model.Subnet>): String? {
        val sid = o.row.id.hex()
        return Model.servingNodes[o.by to sid]
            ?: Gateway.servingIn(o.by, sid)?.node
            ?: o.row.patron?.hex()
            ?: Gateway.keyhash(o.by)
    }

    /**
     * **What a subnet's serving node offers its holder**: resolved through
     * [servingNodeOf] so depth-2+ members served by a grandpatron see every
     * granted resource hosted on that node.
     */
    private fun launchersOf(o: Identities.Owned<uniffi.rhtn_model.Subnet>): List<Chrome.Launcher> {
        val node = servingNodeOf(o) ?: return emptyList()
        return Chrome.launchers(Gateway.resourcesHeld().filter { it.by == o.by }.map { it.row }, node)
    }

    /**
     * **Opening a subnet sweeps the node serving it** [author, 2026-11-23:
     * *"Sweep when the user opens the subnet"*], as the identity that holds
     * it; what that found reaches the page through the model. A refusal
     * goes to the diagnostics, since the person's attention is not drawn
     * to the node.
     */
    private fun sweep(id: String) {
        val o = scopes.firstOrNull { it.row.id.hex() == id } ?: return
        val node = servingNodeOf(o) ?: return
        Thread({
            Gateway.browse(o.by, node)
            Model.refresh(setOf(uniffi.rhtn_model.Noun.RESOURCES))
        }, "fueros-sweep").start()
    }

    /** How many posts of a subnet's board its holder has not been shown. */
    private fun unreadOn(o: Identities.Owned<uniffi.rhtn_model.Subnet>): Int =
        Chrome.boardUnread(Model.boards[Chrome.boardKey(o.by, o.row.id.hex())].orEmpty())

    /**
     * **A subnet's board on its page** [author, 2026-12-02]: no heading; a
     * `New thread` action card styled like the launchers above (with no
     * subtitle), followed by the threads the holder's pool keeps.
     */
    private fun board(o: Identities.Owned<uniffi.rhtn_model.Subnet>): List<View> {
        val c = Palette.now
        val subnet = o.row.id.hex()
        val open = { thread: String? ->
            startActivity(
                Intent(this, BoardActivity::class.java)
                    .putExtra("by", o.by)
                    .putExtra("subnet", subnet)
                    .putExtra("thread", thread),
            )
        }
        val threads = Model.boards[Chrome.boardKey(o.by, subnet)].orEmpty()
        val now = System.currentTimeMillis() / 1000
        val newThreadCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(14), dp(8), dp(14), dp(8))
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(dp(1), c.rule)
                cornerRadius = dp(10).toFloat()
            }
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(dp(12), dp(2), dp(12), dp(6)) }
            isClickable = true
            isFocusable = true
            setOnClickListener { open(null) }
            addView(
                TextView(this@ShellActivity).apply {
                    text = ">"
                    textSize = 16f
                    typeface = Type.bold
                    setTextColor(Identities.colourOf(colours, o.by))
                    setPadding(0, 0, dp(8), 0)
                    maxLines = 1
                },
            )
            addView(
                TextView(this@ShellActivity).apply {
                    text = "New thread"
                    textSize = 16f
                    typeface = Type.bold
                    setTextColor(c.ink)
                    maxLines = 1
                },
            )
        }
        val out = mutableListOf<View>(newThreadCard)
        if (threads.isEmpty()) out += owed("Nothing posted yet that reaches you here.")
        threads.forEach { t ->
            val (title, under) = Chrome.threadRow(t, t.beganBy?.let { Model.aliases[it.hex()] }, now)
            out += row(title, under) { open(t.id.hex()) }
        }
        return out
    }

    /** **One launcher card** (sized to sit cleanly in a 2-column grid):
     *  the resource's icon (or its mark), its name, its unseen waiting badge
     *  above its top-right corner, and opening it on a tap. */
    private fun launcher(by: String, l: Chrome.Launcher, minRowHeight: Int = 0): View {
        val c = Palette.now
        val card = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                0,
                LinearLayout.LayoutParams.WRAP_CONTENT,
                1f,
            ).apply { setMargins(dp(4), dp(4), dp(4), dp(4)) }
            contentDescription = l.name + (Chrome.badge(l.unseen)?.let { ", $it waiting" } ?: "")
            isClickable = true
            setOnClickListener {
                startActivity(
                    Intent(this@ShellActivity, ResourceActivity::class.java)
                        .putExtra("by", by)
                        .putExtra("node", l.node)
                        .putExtra("resource", l.resource)
                        .putExtra("name", l.name)
                        .putExtra("path", "/"),
                )
            }
            setOnLongClickListener {
                showLauncherOptions(by, l)
                true
            }
        }
        val face = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = minRowHeight
            setPadding(dp(10), dp(10), dp(10), dp(10))
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(dp(1), c.rule)
                cornerRadius = dp(10).toFloat()
            }
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
            )
        }
        // **badged with the resource's icon** [author, 2026-11-23], which
        // its node hands from what the package's installation delivered
        // [author, 2026-11-25], decoded by the platform from the format the
        // kernel took; its mark where there is none, as an orb's
        val bitmap = l.icon?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
        face.addView(
            if (bitmap != null) {
                android.widget.ImageView(this).apply {
                    setImageBitmap(bitmap)
                    scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
                    layoutParams = LinearLayout.LayoutParams(dp(36), dp(36))
                }
            } else {
                TextView(this).apply {
                    text = Chrome.mark(l.name, l.resource)
                    textSize = 14f
                    typeface = Type.bold
                    setTextColor(Palette.RAIL_INK)
                    gravity = Gravity.CENTER
                    background = Crowns.rounded(Palette.RAIL_ORB, dp(10))
                    layoutParams = LinearLayout.LayoutParams(dp(36), dp(36))
                }
            },
        )
        face.addView(
            TextView(this).apply {
                text = l.name
                textSize = 15f
                typeface = Type.bold
                setTextColor(c.ink)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
                setPadding(dp(10), 0, 0, 0)
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            },
        )
        card.addView(face)
        Chrome.badge(l.unseen)?.let { n ->
            card.addView(
                TextView(this).apply {
                    text = n
                    textSize = 10f
                    typeface = Type.bold
                    setTextColor(Palette.RAIL_INK)
                    gravity = Gravity.CENTER
                    background = Crowns.disc(Palette.COUNT)
                    layoutParams = FrameLayout.LayoutParams(dp(20), dp(20), Gravity.TOP or Gravity.END)
                },
            )
        }
        return card
    }

    /** Long-press menu for a launcher card: copy link, forget storage/permissions, or revoke notifications. */
    private fun showLauncherOptions(by: String, l: Chrome.Launcher) {
        val items = mutableListOf(
            "Copy link",
            "Forget this resource (clear storage & permissions)",
        )
        val notifyOn = Notify.allowed(this, l.resource)
        if (notifyOn) items += "Revoke notification permission"
        android.app.AlertDialog.Builder(this)
            .setTitle(l.name.ifBlank { "Resource options" })
            .setItems(items.toTypedArray()) { _, which ->
                when (which) {
                    0 -> {
                        val link = uniffi.rhtn_shell.richBuildResourceLink(
                            uniffi.rhtn_shell.ResourceLink(
                                node = l.node,
                                resource = l.resource,
                                path = "/",
                                subnet = null,
                                label = l.name.takeIf { it.isNotBlank() },
                                mime = null,
                            ),
                        )
                        if (link != null) {
                            val cm = getSystemService(android.content.ClipboardManager::class.java)
                            cm?.setPrimaryClip(android.content.ClipData.newPlainText("Fueros resource link", link))
                            android.widget.Toast.makeText(
                                this,
                                "Copied Fueros resource link.",
                                android.widget.Toast.LENGTH_SHORT,
                            ).show()
                        } else {
                            android.widget.Toast.makeText(
                                this,
                                "Cannot build link for this resource.",
                                android.widget.Toast.LENGTH_SHORT,
                            ).show()
                        }
                    }
                    1 -> {
                        val ids = (Identities.identities(this).map { it.id } + by).distinct()
                        Frames.forget(this, l.resource, ids)
                        Notify.forget(this, l.resource)
                        android.widget.Toast.makeText(
                            this,
                            "Forgot local storage and permissions for this resource.",
                            android.widget.Toast.LENGTH_SHORT,
                        ).show()
                    }
                    2 -> {
                        Notify.forget(this, l.resource)
                        android.widget.Toast.makeText(
                            this,
                            "Notification permission revoked for this resource.",
                            android.widget.Toast.LENGTH_SHORT,
                        ).show()
                    }
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun unseenOf(rung: Chrome.Rung): Int = when (rung) {
        is Chrome.Rung.Direct -> rung.unseen
        is Chrome.Rung.Subnet -> rung.unseen
        else -> 0
    }

    // ---- the foot ------------------------------------------------------

    private fun foot(): LinearLayout {
        val c = Palette.now
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(c.sunken)
            // Reserve space on the right for the slightly larger QR scanner orb
            setPadding(dp(10), dp(8), dp(QR_ORB_DP + 24), dp(8))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            )
        }
    }

    /**
     * **Which identity acts** ([Identities]; author, 2026-11-07): the
     * list the nameplate opens on a press and hold, marked at the one a
     * meeting and an operator action use.
     *
     * **It says what is concurrent and what is not** before the list,
     * because the division is not visible from a list of names: every
     * identity reads and acts in its own subnets at once, a conversation
     * stays with the identity it started in, and only this choice moves.
     */
    private fun whichIdentity() {
        val held = Identities.identities(this)
        // **the list always opens, because it always has something to
        // offer** [author, 2026-11-09]: its last row is the door to
        // another identity ([Identities.ANOTHER]), so a device holding
        // one is not answered with a notice and nothing shown.
        val rows = Identities.listed(held, Identities.activeIdentity()).toTypedArray()
        // **the list and nothing else** [author, 2026-11-10]: *"I want no
        // narrative and I want a drop down that just says '[identity
        // alias]' and '<New Identity>' as options."* No title, no
        // explanation, no cancel: a tap outside dismisses it.
        AlertDialog.Builder(this)
            .setItems(rows) { _, which ->
                if (Identities.adding(held, which)) {
                    howToAdd()
                    return@setItems
                }
                val chosen = held.getOrNull(which) ?: return@setItems
                if (Identities.chooseActive(this, chosen.id)) {
                    // the foot carries the name, so the place is redrawn
                    // under the identity that now acts
                    drawFromModel()
                    go(place)
                } else {
                    Gateway.front.note("· that identity is not open on this device")
                }
            }
            .show()
    }

    /**
     * **The question a moved node puts to the person, over its subnet's
     * page** [author, 2026-11-16]. Not dismissable: the page behind it is
     * not reached until it is answered, and "Do not connect" goes back
     * Home with the question still standing. Accepting makes the new
     * address the agreement and attaches there.
     */
    private fun relocation(by: String, subnet: uniffi.rhtn_model.Subnet, r: uniffi.rhtn_model.Relocation) {
        // **one question at a time** [bench, 2026-11-16]: the page is drawn
        // more than once as the model refreshes, and each drawing posted
        // its own, so the person answered the same question twice
        if (asking) return
        // **and only over the page it is for**: the question is posted, and
        // the person may have left that page before it runs
        val here = place
        if (here !is Chrome.Place.Subnet || here.id != subnet.id.hex()) return
        asking = true
        val nodeHex = Gateway.hex(r.node)
        // **whose server it is, by name** [author, 2026-11-16]: the name
        // this identity's records hold, else the one the invitation
        // carried, else the key — never "your patron", which says nothing
        // to someone under several. Two levels down it is the node's
        // owner, not the patron this line is under
        val patron = relocationOwner(Gateway.aliasOfHeld(by, nodeHex), r.label, nodeHex)
        val name = subnet.alias ?: "subnet"
        val home = { go(Chrome.Place.Home) }
        val dialog = AlertDialog.Builder(this).setCancelable(false)
        val answers = relocationAnswers()
        // **asked again only once the answer is in the model** [bench,
        // 2026-11-17]: cleared when the dialog closed, the page drawn from
        // the copy from before the answer put the same question again, and
        // every answer took two taps
        dialog.setMessage(relocationQuestion(patron, name, r.from.firstOrNull() ?: "", r.to))
            .setPositiveButton(answers.accept) { _, _ ->
                Thread({
                    val p = Gateway.loaded[by]
                    val to = p?.let { Gateway.call("acceptRelocation", { e -> Gateway.front.note("· not accepted: ${e.reason}"); null }) { it.acceptRelocation(r.node) } }
                    if (to != null) Attachments.attachTo(by, nodeHex, to)
                    Model.refreshHere(uniffi.rhtn_model.Noun.entries.toSet())
                    runOnUiThread { asking = false; drawFromModel(); go(place) }
                }, "fueros-relocate").start()
            }
            .setNegativeButton(answers.refuse) { _, _ ->
                Thread({
                    Gateway.loaded[by]?.let { p ->
                        if (r.standing == uniffi.rhtn_model.Standing.PROVED) {
                            Gateway.call("declineRelocation", { e -> Gateway.front.note("· ${e.reason}") }) { p.declineRelocation(r.node) }
                        }
                    }
                    Model.refreshHere(uniffi.rhtn_model.Noun.entries.toSet())
                    runOnUiThread { asking = false; home(); drawFromModel() }
                }, "fueros-relocate").start()
            }
            .show()
    }

    /** Whether a relocation's question is up now. */
    private var asking = false

    /**
     * **Which way to add one** [author, 2026-11-10]: the picker's last row
     * opens this rather than a screen, so the two ways in and the way out
     * are one choice. Each row goes straight to its own process; nothing
     * in between explains itself.
     */
    /** The colour of the identity in focus, chosen from the active 24-hue palette with swatches. */
    private fun chooseColour() {
        val me = Identities.activeIdentity() ?: return
        val now = focusColour()
        val entries = Palette.IDENTITY
        val adapter = object : ArrayAdapter<Pair<String, Int>>(this, 0, entries) {
            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val (name, colour) = entries[position]
                val row = LinearLayout(this@ShellActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dp(20), dp(12), dp(20), dp(12))
                }
                row.addView(
                    View(this@ShellActivity).apply {
                        background = Crowns.disc(colour)
                        layoutParams = LinearLayout.LayoutParams(dp(22), dp(22))
                            .apply { setMargins(0, 0, dp(14), 0) }
                    },
                )
                row.addView(
                    TextView(this@ShellActivity).apply {
                        text = (if (colour == now) "● " else "") + name
                        textSize = 16f
                        setTextColor(Palette.now.ink)
                    },
                )
                return row
            }
        }
        AlertDialog.Builder(this)
            .setTitle("Identity color (${Palette.scheme.label})")
            .setAdapter(adapter) { _, which ->
                val (_, c) = entries.getOrNull(which) ?: return@setAdapter
                Identities.setIdentityColour(this, me, c)
                drawFromModel()
                go(place)
            }
            .show()
    }

    /** Choose the global colour palette (Standard or Colourblind-friendly) [author, 2026-12-02]. */
    private fun choosePalette() {
        val schemes = Palette.Scheme.entries
        val rows = schemes.map { (if (it == Palette.scheme) "● " else "") + it.label }.toTypedArray()
        AlertDialog.Builder(this)
            .setTitle("Color palette")
            .setItems(rows) { _, which ->
                val chosen = schemes.getOrNull(which) ?: return@setItems
                Palette.save(this, chosen)
                drawFromModel()
                go(place)
            }
            .show()
    }

    /** Edit the focused identity's default display name from User Options [author, 2026-12-02]. */
    private fun editDisplayName() {
        val current = Gateway.defaultAlias(Identities.focused()) ?: ""
        val field = EditText(this).apply {
            hint = "a name"
            setSingleLine()
            setText(current)
            setSelection(current.length)
        }
        val wrap = FrameLayout(this).apply {
            setPadding(dp(20), dp(8), dp(20), 0)
            addView(field)
        }
        AlertDialog.Builder(this)
            .setTitle("Display name")
            .setView(wrap)
            .setPositiveButton("Save") { _, _ ->
                val typed = field.text.toString().trim()
                val refusal = Identity.aliasRefusal(typed)
                if (refusal != null) {
                    Gateway.front.note("· $refusal")
                    return@setPositiveButton
                }
                Thread({
                    val why = Gateway.setDefaultAlias(typed)
                    runOnUiThread {
                        if (isFinishing) return@runOnUiThread
                        if (why != null) {
                            Gateway.front.note("· $why")
                        } else {
                            drawFromModel()
                            go(place)
                        }
                    }
                }, "fueros-rename").start()
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    /** The bound the focused identity's boards are held under. */
    private fun focusPool(): Long =
        Identities.activeIdentity()?.let { Identities.boardPoolSet(this, it) } ?: (50L * 1024 * 1024)

    /**
     * **How much each subnet's board keeps on this phone**, the person's
     * to set (`light-client-requirements.md` §4.5): lowered, the oldest
     * posts go at once.
     */
    private fun choosePool() {
        val me = Identities.activeIdentity() ?: return
        val now = focusPool()
        val choices = Identities.POOL_CHOICES.map { it * 1024 * 1024 }
        val rows = choices.map { (if (it == now) "● " else "") + Identities.poolName(it) }.toTypedArray()
        AlertDialog.Builder(this)
            .setTitle("Board storage, each subnet")
            .setItems(rows) { _, which ->
                val bytes = choices.getOrNull(which) ?: return@setItems
                Identities.setBoardPool(this, me, bytes)?.let { Gateway.front.note("· $it") }
                go(place)
            }
            .show()
    }

    private fun howToAdd() {
        val ways = arrayOf("Generate new ID", "Add ID from seed phrase", "Cancel")
        AlertDialog.Builder(this)
            .setItems(ways) { _, which ->
                val extra = when (which) {
                    0 -> FirstRunActivity.GENERATE
                    1 -> FirstRunActivity.RESTORE
                    else -> return@setItems
                }
                startActivity(
                    Intent(this, FirstRunActivity::class.java)
                        .putExtra(FirstRunActivity.ADDING, true)
                        .putExtra(extra, true),
                )
            }
            .show()
    }

    /**
     * **Taking one identity off this device** [author, 2026-11-10], from
     * the Options screen. The list is what the device holds; the one that
     * acts is marked, as the picker marks it.
     *
     * Two steps, because it cannot be undone: the identity, then what
     * removing it takes ([Identities.removes]).
     */
    private fun removeIdentity() {
        val held = Identities.identities(this)
        val rows = held.map { (if (it.id == Identities.activeIdentity()) "● " else "") + Identities.label(it) }
        AlertDialog.Builder(this)
            .setItems(rows.toTypedArray()) { _, which ->
                val chosen = held.getOrNull(which) ?: return@setItems
                Identities.removable(held, chosen.id)?.let {
                    Gateway.front.note("· $it")
                    return@setItems
                }
                AlertDialog.Builder(this)
                    .setMessage(Identities.removes(Identities.label(chosen)))
                    .setPositiveButton("Remove") { _, _ ->
                        Identities.removeIdentity(this, chosen.id)?.let { Gateway.front.note("· $it") }
                        drawFromModel()
                        go(place)
                    }
                    .setNegativeButton("Cancel", null)
                    .show()
            }
            .show()
    }

    private fun drawFoot(mine: Pair<String?, String>) {
        val c = Palette.now
        val (alias, me) = mine
        val (name, says) = Chrome.foot(alias, me)
        qrOrb.background = Crowns.qrScanner(focusColour(), Palette.RAIL_INK, c.sunken, dp(2))
        footBar.removeAllViews()
        footBar.addView(
            TextView(this).apply {
                text = Chrome.mark(alias, me)
                textSize = 14f
                typeface = Type.bold
                setTextColor(Palette.RAIL_INK)
                gravity = Gravity.CENTER
                // the options orb and the nameplate wear the colour of the
                // identity in focus [author, 2026-11-12]
                background = Crowns.rounded(focusColour(), dp(13))
                layoutParams = LinearLayout.LayoutParams(dp(40), dp(40))
                contentDescription = "You, and this device's options"
                isClickable = true
                setOnClickListener { go(Chrome.Place.Options) }
                setOnLongClickListener { whichIdentity(); true }
            },
        )
        footBar.addView(
            LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = Crowns.rounded(focusColour(), dp(12))
                setPadding(dp(12), dp(10), dp(12), dp(10))
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT)
                    .apply { weight = 1f; setMargins(dp(10), 0, 0, 0) }
                isClickable = true
                setOnClickListener { go(Chrome.Place.Home) }
                // **press and hold for which identity acts** [author,
                // 2026-11-07]: "selectable by press-and-hold the
                // nameplate/home button at the bottom of the home
                // screen to open a scrollable list of identities"
                setOnLongClickListener { whichIdentity(); true }
                addView(
                    TextView(this@ShellActivity).apply {
                        text = name
                        textSize = 14f
                        typeface = Type.bold
                        setTextColor(Palette.RAIL_INK)
                        layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT)
                            .apply { weight = 1f }
                    },
                )
                addView(
                    TextView(this@ShellActivity).apply {
                        text = says
                        textSize = 11f
                        setTextColor(Palette.RAIL_INK)
                    },
                )
            },
        )
    }

    // ---- the content region --------------------------------------------

    /**
     * **The Home backup button, pinned to the bottom of the content frame**
     * [author, 2026-12-02]: button only (no surrounding copy on Home). Reads
     * `"Make a Backup"` before any backup is taken, hides for 7 days after a
     * backup is taken, and returns as `"Refresh your Backup"`.
     */
    private fun homeBackupButton(): View? {
        val prefs = getSharedPreferences("backup", MODE_PRIVATE)
        val kept = prefs.getString("where", null)
        val whenMs = prefs.getLong("when_ms", 0L).takeIf { it > 0L }
        val present = kept != null && runCatching {
            contentResolver.openInputStream(android.net.Uri.parse(kept))?.use { true } ?: false
        }.getOrDefault(false)
        val label = Backup.buttonLabel(whenMs, System.currentTimeMillis(), present) ?: return null
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(8), dp(QR_ORB_DP + 24), dp(10))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            )
            addView(
                Button(this@ShellActivity).apply {
                    text = label
                    layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT,
                    )
                    setOnClickListener {
                        startActivity(
                            Intent(this@ShellActivity, BackupActivity::class.java)
                                .putExtra("by", Identities.focused()),
                        )
                    }
                },
            )
        }
    }

    /** Which identity holds a feed item, said only when the device holds more than one. */
    private fun holderLabel(by: String): String {
        val held = Identities.identities(this)
        if (held.size <= 1) return ""
        val h = held.firstOrNull { it.id == by } ?: return ""
        return " · " + Identities.label(h)
    }

    /** Framed card styled identically to DM cards: `2 dp` border in the owning identity's colour. */
    private fun feedCard(
        by: String,
        leading: View,
        title: String,
        subtitle: String,
        unseen: Int,
        muted: Boolean = false,
        onClick: () -> Unit,
    ): View {
        val c = Palette.now
        val head = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(
                TextView(this@ShellActivity).apply {
                    text = title
                    textSize = 16f
                    typeface = Type.bold
                    setTextColor(c.ink)
                    maxLines = 1
                },
                LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f),
            )
            Chrome.badge(unseen)?.let { n ->
                addView(
                    TextView(this@ShellActivity).apply {
                        text = n
                        textSize = 11f
                        typeface = Type.bold
                        setTextColor(Palette.RAIL_INK)
                        gravity = Gravity.CENTER
                        background = Crowns.disc(if (muted) c.muted else Palette.COUNT)
                        layoutParams = LinearLayout.LayoutParams(dp(22), dp(22))
                    },
                )
            }
        }
        val textCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(head)
            addView(
                TextView(this@ShellActivity).apply {
                    text = subtitle
                    textSize = 13f
                    setTextColor(c.muted)
                    maxLines = 2
                },
            )
        }
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(12), dp(10), dp(14), dp(10))
            background = GradientDrawable().apply {
                cornerRadius = dp(12).toFloat()
                setColor(c.sunken)
                setStroke(dp(2), Identities.colourOf(colours, by))
            }
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(dp(12), 0, dp(12), dp(10)) }
            isClickable = true
            addView(leading)
            addView(textCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            setOnClickListener { onClick() }
        }
    }

    /**
     * **Home content: unified most-recent-first feed across all DMs and
     * subnets** [author, 2026-12-02], each framed in the owning identity's
     * full-chroma colour, with the Backup button pinned to the bottom.
     */
    private fun homeView(): View {
        val c = Palette.now
        val now = System.currentTimeMillis() / 1000
        drawnFeedDigest = feedDigest()
        val items = mutableListOf<Pair<Long, View>>()

        // 1. Direct message threads across all held identities
        val known = Gateway.contactsHeld().associateBy { it.by to it.row.keyhash.hex() }
        for (t in Gateway.front.threads()) {
            val person = Gateway.front.person(t.by, t.peerKey)
            if (person.blocked) continue
            if (!t.loaded && loadingFeed.add(t.by to t.peerKey)) {
                Thread { Gateway.front.open(t.by, t.peerKey) }.start()
            }
            val name = Gateway.aliasOfHeld(t.by, t.peerKey) ?: t.peerName
            val last = t.messages.lastOrNull()
            val snippet = when {
                last == null && t.unread > 0 -> "${t.unread} unread"
                last == null && !t.loaded -> "open to read"
                last == null -> "no messages yet"
                last.mine -> "me: ${last.text}"
                else -> last.text
            }
            val orbView = People.orb(this, t.by, t.peerKey, name, known[t.by to t.peerKey]?.row, dp(40))
            (orbView.layoutParams as LinearLayout.LayoutParams).setMargins(0, 0, dp(12), 0)
            val stamp = if (t.lastAtSec > 0L) t.lastAtSec else if (t.unread > 0) now - 1 else 1L
            items += stamp to feedCard(
                by = t.by,
                leading = orbView,
                title = "$name · DM${holderLabel(t.by)}",
                subtitle = snippet,
                unseen = t.unread,
                muted = person.muted,
            ) {
                startActivity(
                    Intent(this, ConversationActivity::class.java)
                        .putExtra("peer", t.peerKey)
                        .putExtra("by", t.by),
                )
            }
        }

        // 2. Subnet board threads, pending relocations, and waiting resource asks
        for (o in scopes) {
            val subnetId = o.row.id.hex()
            val subnetName = o.row.alias ?: "subnet ${subnetId.take(8)}…"
            val idColour = Identities.colourOf(colours, o.by)

            fun subnetBadge(label: String): View = TextView(this).apply {
                text = label
                textSize = 14f
                typeface = Type.bold
                setTextColor(Palette.RAIL_INK)
                gravity = Gravity.CENTER
                background = Crowns.disc(idColour)
                layoutParams = LinearLayout.LayoutParams(dp(40), dp(40))
                    .apply { setMargins(0, 0, dp(12), 0) }
            }

            if (relocationBlocks(o.row.relocation)) {
                items += (now + 1000L) to feedCard(
                    by = o.by,
                    leading = subnetBadge(Chrome.mark(o.row.alias, subnetId)),
                    title = "$subnetName · Node moved${holderLabel(o.by)}",
                    subtitle = "Tap to review and answer the new serving node address",
                    unseen = 1,
                ) {
                    go(Chrome.Place.Subnet(subnetId))
                }
            }

            for (l in launchersOf(o)) {
                if (l.unseen <= 0) continue
                items += now to feedCard(
                    by = o.by,
                    leading = subnetBadge(Chrome.mark(l.name, l.resource)),
                    title = "${l.name} · $subnetName${holderLabel(o.by)}",
                    subtitle = "${l.unseen} waiting",
                    unseen = l.unseen,
                ) {
                    startActivity(
                        Intent(this, ResourceActivity::class.java)
                            .putExtra("by", o.by)
                            .putExtra("node", l.node)
                            .putExtra("resource", l.resource)
                            .putExtra("name", l.name)
                            .putExtra("path", "/"),
                    )
                }
            }

            val threads = Model.boards[Chrome.boardKey(o.by, subnetId)].orEmpty()
            for (bt in threads) {
                val (bTitle, bUnder) = Chrome.threadRow(
                    bt,
                    bt.beganBy?.let { Model.aliases[it.hex()] },
                    now,
                )
                items += bt.latest.toLong() to feedCard(
                    by = o.by,
                    leading = subnetBadge(Chrome.mark(o.row.alias, subnetId)),
                    title = "$bTitle${holderLabel(o.by)}",
                    subtitle = "$subnetName · $bUnder",
                    unseen = bt.unread.toInt(),
                ) {
                    startActivity(
                        Intent(this, BoardActivity::class.java)
                            .putExtra("by", o.by)
                            .putExtra("subnet", subnetId)
                            .putExtra("thread", bt.id.hex()),
                    )
                }
            }
        }

        val feedList = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, dp(12), 0, dp(12))
        }
        if (items.isEmpty()) {
            feedList.addView(
                TextView(this).apply {
                    text = "No messages or subnet activity yet."
                    textSize = 14f
                    setTextColor(c.muted)
                    setPadding(dp(16), dp(20), dp(16), dp(16))
                },
            )
        } else {
            items.sortedByDescending { it.first }.forEach { (_, card) -> feedList.addView(card) }
        }

        val scroll = ScrollView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
            addView(feedList)
        }
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            addView(scroll)
            homeBackupButton()?.let { addView(it) }
        }
    }

    /** Compose the 2C header title `<patron's alias>'s <subnet alias>` (or `<subnet alias>` if root). */
    private fun subnetHeaderTitle(owned: Identities.Owned<uniffi.rhtn_model.Subnet>?, subnetId: String): String {
        val scope = owned?.row
        val patronHex = scope?.patron?.hex()
        val patronAlias = if (owned != null && patronHex != null) {
            Gateway.aliasOfHeld(owned.by, patronHex)
                ?: Model.aliases[patronHex]
                ?: patronHex.take(8)
        } else {
            null
        }
        return Chrome.subnetHeader(patronAlias, scope?.alias, subnetId)
    }

    /**
     * **2C — Subnet View** [author, 2026-12-02]:
     * - Clickable header bar `<patron's alias>'s <subnet alias>` with options affordance.
     * - 2-column launcher grid (up to 3 rows ~40% content height; vertically scrollable with
     *   fade hint when > 6 resources).
     * - Centred 80%-wide thin crown-gold divider (`Palette.CROWN_GOLD`).
     * - Board section below (no heading, launcher-styled `New thread` card with no subtitle,
     *   and scrollable thread list).
     */
    private fun subnetView(where: Chrome.Place.Subnet): View {
        val c = Palette.now
        val owned = scopes.firstOrNull { it.row.id.hex() == where.id }
        val scope = owned?.row
        // **the page waits behind the question** [author,
        // 2026-11-16]: a subnet whose node moved, or was answered
        // for by something else, is not reached until it is settled
        scope?.relocation?.takeIf { relocationBlocks(it) }?.let { r ->
            content.post { relocation(owned.by, scope, r) }
        }

        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
        }

        // Clickable header bar with clear affordance opening 2D Subnet Options
        page.addView(
            bar(
                title = subnetHeaderTitle(owned, where.id),
                back = null,
                trailing = "⚙  ›",
            ) {
                go(Chrome.Place.SubnetOptions(where.id))
            }.apply { contentDescription = "This subnet's options" },
        )
        page.addView(
            View(this).apply {
                setBackgroundColor(c.rule)
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    dp(1),
                )
            },
        )

        val launchers = owned?.let { launchersOf(it) }.orEmpty()
        if (owned != null && launchers.isNotEmpty()) {
            val contentH = content.height.takeIf { it > 0 }
                ?: (resources.displayMetrics.heightPixels - dp(160))
            // At 3 rows of launchers, the launcher section occupies ~40% of the content area
            val threeRowH = (contentH * 0.40f).toInt().coerceAtLeast(dp(186))
            val minRowH = ((threeRowH - dp(24)) / 3).coerceAtLeast(dp(54))

            val grid = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(8), dp(6), dp(8), dp(6))
            }
            for (i in launchers.indices step 2) {
                val rowView = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT,
                    )
                }
                rowView.addView(launcher(owned.by, launchers[i], minRowH))
                if (i + 1 < launchers.size) {
                    rowView.addView(launcher(owned.by, launchers[i + 1], minRowH))
                } else {
                    rowView.addView(
                        View(this).apply {
                            layoutParams = LinearLayout.LayoutParams(0, 0, 1f)
                                .apply { setMargins(dp(4), dp(4), dp(4), dp(4)) }
                        },
                    )
                }
                grid.addView(rowView)
            }

            // Scrollable with edge fade hint when > 6 resources (more than 3 rows)
            val launcherScroll = ScrollView(this).apply {
                isVerticalFadingEdgeEnabled = true
                setFadingEdgeLength(dp(32))
                isVerticalScrollBarEnabled = false
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    if (launchers.size > 6) threeRowH else LinearLayout.LayoutParams.WRAP_CONTENT,
                )
                addView(grid)
            }
            page.addView(launcherScroll)
        }

        // Centred 80%-wide thin horizontal divider matching the FN crown logo gold
        page.addView(
            LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_HORIZONTAL
                weightSum = 10f
                setPadding(0, dp(10), 0, dp(10))
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                )
                addView(
                    View(this@ShellActivity).apply {
                        setBackgroundColor(Palette.CROWN_GOLD)
                        layoutParams = LinearLayout.LayoutParams(0, maxOf(2, dp(1)), 8f)
                    },
                )
            },
        )

        // Board section below the divider (scrollable, no heading, launcher-styled New thread card)
        val boardColumn = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, 0, 0, dp(16))
        }
        owned?.let { o -> board(o).forEach { boardColumn.addView(it) } }
        page.addView(
            ScrollView(this).apply {
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    0,
                    1f,
                )
                addView(boardColumn)
            },
        )
        return page
    }

    /** Edit this identity's per-subnet alias (`publish_profile` kind 0) while preserving any chosen picture. */
    private fun editSubnetOwnAlias(by: String, subnetId: String, currentOwnAlias: String?) {
        val current = currentOwnAlias ?: Gateway.defaultAlias(by) ?: ""
        val field = EditText(this).apply {
            hint = "your alias in this subnet"
            setSingleLine()
            setText(current)
            setSelection(current.length)
        }
        val wrap = FrameLayout(this).apply {
            setPadding(dp(20), dp(8), dp(20), 0)
            addView(field)
        }
        AlertDialog.Builder(this)
            .setTitle("Your alias in this subnet")
            .setView(wrap)
            .setPositiveButton("Publish") { _, _ ->
                val typed = field.text.toString().trim()
                val refusal = Identity.aliasRefusal(typed)
                if (refusal != null) {
                    Gateway.front.note("· $refusal")
                    return@setPositiveButton
                }
                val img = Identities.profileImage(this, by, subnetId)
                Thread({
                    val why = Gateway.publishOwnProfile(
                        by = by,
                        subnetHex = subnetId,
                        alias = typed,
                        imageFormat = if (img != null) 2uL else null,
                        image = img,
                    )
                    runOnUiThread {
                        if (isFinishing) return@runOnUiThread
                        if (why != null) {
                            Gateway.front.note("· alias not published: $why")
                        } else {
                            Model.refresh(setOf(uniffi.rhtn_model.Noun.SUBNETS, uniffi.rhtn_model.Noun.PROFILES))
                            go(place)
                        }
                    }
                }, "fueros-subnet-own-alias").start()
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    /** Launch system document picker to choose a per-subnet profile picture. */
    private fun pickSubnetProfileImage(by: String, subnetId: String) {
        pickingProfileFor = by to subnetId
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("image/*")
        runCatching {
            @Suppress("DEPRECATION")
            startActivityForResult(intent, PICK_PROFILE_IMAGE)
        }.onFailure {
            pickingProfileFor = null
            Gateway.front.note("· this device offers no image picker")
        }
    }

    /** Clear this identity's per-subnet profile picture and republish alias-only profile. */
    private fun clearSubnetProfileImage(by: String, subnetId: String, currentOwnAlias: String?) {
        val alias = currentOwnAlias?.takeIf { it.isNotBlank() }
            ?: Gateway.defaultAlias(by)?.takeIf { it.isNotBlank() }
            ?: by.take(8)
        Identities.setProfileImage(this, by, subnetId, null)
        Thread({
            val why = Gateway.publishOwnProfile(by, subnetId, alias, null, null)
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                if (why != null) Gateway.front.note("· picture not cleared: $why")
                Model.refresh(setOf(uniffi.rhtn_model.Noun.SUBNETS, uniffi.rhtn_model.Noun.PROFILES))
                go(place)
            }
        }, "fueros-subnet-clear-pic").start()
    }

    /** Square centre-crop and compress a picked image into JPEG <= 64 KiB (`wire-format.md` §7.11). */
    private fun encodeProfileJpeg(uri: android.net.Uri): ByteArray? {
        val raw = runCatching {
            contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it) }
        }.getOrNull() ?: return null
        val side = minOf(raw.width, raw.height)
        val x0 = (raw.width - side) / 2
        val y0 = (raw.height - side) / 2
        val square = Bitmap.createBitmap(raw, x0, y0, side, side)
        if (square !== raw) raw.recycle()
        val maxBytes = 64 * 1024
        for (dim in listOf(256, 192, 128)) {
            val scaled = if (square.width > dim) {
                Bitmap.createScaledBitmap(square, dim, dim, true)
            } else {
                square
            }
            for (q in listOf(85, 72, 58, 45)) {
                val out = java.io.ByteArrayOutputStream()
                scaled.compress(Bitmap.CompressFormat.JPEG, q, out)
                val bytes = out.toByteArray()
                if (bytes.size <= maxBytes) {
                    if (scaled !== square) scaled.recycle()
                    square.recycle()
                    return bytes
                }
            }
            if (scaled !== square) scaled.recycle()
        }
        square.recycle()
        return null
    }

    @Deprecated("the shell is on startActivityForResult throughout")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != PICK_PROFILE_IMAGE) return
        val target = pickingProfileFor
        pickingProfileFor = null
        val uri = data?.data ?: return
        if (target == null) return
        val (by, subnetId) = target
        val owned = scopes.firstOrNull { it.by == by && it.row.id.hex() == subnetId }
        val alias = owned?.row?.ownAlias?.takeIf { it.isNotBlank() }
            ?: Gateway.defaultAlias(by)?.takeIf { it.isNotBlank() }
            ?: by.take(8)
        Thread({
            val jpeg = encodeProfileJpeg(uri)
            if (jpeg == null) {
                runOnUiThread { Gateway.front.note("· that image could not be encoded within 64 KiB") }
                return@Thread
            }
            Identities.setProfileImage(this, by, subnetId, jpeg)
            val why = Gateway.publishOwnProfile(by, subnetId, alias, 2uL, jpeg)
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                if (why != null) {
                    Gateway.front.note("· picture not published: $why")
                } else {
                    Model.refresh(setOf(uniffi.rhtn_model.Noun.SUBNETS, uniffi.rhtn_model.Noun.PROFILES))
                    go(place)
                }
            }
        }, "fueros-subnet-pic").start()
    }

    /**
     * **2D Rotation identity selector** [author, 2026-12-03]: lists every
     * held identity excluding the current identity for this subnet (`currentBy`)
     * plus `Create a new identity`. If a new identity is chosen, its seed
     * phrase & key material page is held until after the rotation meeting
     * succeeds; for all selections, launches [MeetActivity] straight onto the
     * rotation proposal QR screen.
     */
    private fun chooseRotationIdentity(
        currentBy: String,
        patronAlias: String,
        subnetAlias: String,
    ) {
        val others = Identities.identities(this).filter { it.id != currentBy }
        val rows = (others.map { Identities.label(it) } + "Create a new identity").toTypedArray()
        AlertDialog.Builder(this)
            .setTitle("Rotate ID in $subnetAlias")
            .setItems(rows) { _, which ->
                if (which < others.size) {
                    val target = others[which]
                    if (!Identities.prepareExistingRotation(this, target.id, currentBy)) {
                        Gateway.front.note("· could not prepare that identity for rotation")
                        return@setItems
                    }
                    startActivity(
                        Intent(this, MeetActivity::class.java)
                            .putExtra("by", target.id)
                            .putExtra(MeetActivity.EXTRA_ROTATION_PATRON, patronAlias)
                            .putExtra(MeetActivity.EXTRA_ROTATION_SUBNET, subnetAlias)
                            .putExtra(MeetActivity.EXTRA_ROTATION_NEW_ID, false),
                    )
                } else {
                    val wordlist = runCatching {
                        assets.open("bip39/english.txt").bufferedReader().useLines { Identity.wordlist(it) }
                    }.getOrDefault(emptyList())
                    if (wordlist.size != Identity.LIST) {
                        Gateway.front.note("· wordlist unavailable; cannot create a new identity")
                        return@setItems
                    }
                    val prior = Identities.heldSeedsForRotation(this, currentBy)
                    if (prior == null) {
                        Gateway.front.note("· this device holds no seeds for the current identity")
                        return@setItems
                    }
                    val master = ByteArray(Identity.ENTROPY_BYTES).also {
                        java.security.SecureRandom().nextBytes(it)
                    }
                    val phrase = Identity.phrase(master, wordlist)
                    val fresh = Identity.seeds(master)
                    master.fill(0)
                    // Hold the phrase until after the rotation meeting succeeds
                    FirstRunActivity.owedPhrase = phrase
                    val newId = Identities.beginRotationFor(this, fresh, prior)
                    if (newId == null) {
                        FirstRunActivity.owedPhrase = null
                        Gateway.front.note("· this device's storage refused the new rotation identity")
                        return@setItems
                    }
                    startActivity(
                        Intent(this, MeetActivity::class.java)
                            .putExtra("by", newId)
                            .putExtra(MeetActivity.EXTRA_ROTATION_PATRON, patronAlias)
                            .putExtra(MeetActivity.EXTRA_ROTATION_SUBNET, subnetAlias)
                            .putExtra(MeetActivity.EXTRA_ROTATION_NEW_ID, true),
                    )
                }
            }
            .show()
    }

    /** Section heading used on 2D Subnet Options. */
    private fun sectionHeading(text: String): View = TextView(this).apply {
        this.text = text
        textSize = 13f
        typeface = Type.bold
        setTextColor(Palette.now.muted)
        setPadding(dp(16), dp(18), dp(16), dp(4))
    }

    /**
     * One framed node block with a narrow color-coded outline in the focused identity's
     * color, carrying a monospace live-updated subtitle (2E Serving node & Nodes you run).
     */
    private fun nodeBlock(
        strokeColor: Int,
        text: String,
        mono: Boolean = true,
        registerPrefix: String? = null,
        onClick: () -> Unit,
    ): View {
        val c = Palette.now
        val card = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(dp(2), strokeColor)
                cornerRadius = dp(10).toFloat()
            }
            setPadding(dp(12), dp(10), dp(12), dp(10))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(dp(16), dp(4), dp(16), dp(4)) }
            isClickable = true
            isFocusable = true
            setOnClickListener { onClick() }
        }
        val tv = TextView(this).apply {
            this.text = text
            textSize = if (mono) 12f else 13f
            if (mono) typeface = Type.mono
            setTextColor(c.ink)
        }
        card.addView(tv)
        if (registerPrefix != null) {
            connections += registerPrefix to tv
        }
        return card
    }

    /**
     * Wraps a list of node blocks; caps height to at most 3 visible blocks with
     * fade-edge vertical scrolling when more than 3 blocks are present [author, 2026-12-03].
     */
    @SuppressLint("ClickableViewAccessibility")
    private fun nodeBlockWindow(blocks: List<View>): View {
        val list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            blocks.forEach { addView(it) }
        }
        if (blocks.size <= 3) return list
        val scroll = ScrollView(this).apply {
            isVerticalFadingEdgeEnabled = true
            setFadingEdgeLength(dp(24))
            isVerticalScrollBarEnabled = true
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(234),
            )
            addView(list)
            setOnTouchListener { v, ev ->
                if (ev.action == MotionEvent.ACTION_DOWN || ev.action == MotionEvent.ACTION_MOVE) {
                    v.parent?.requestDisallowInterceptTouchEvent(true)
                } else if (ev.action == MotionEvent.ACTION_UP || ev.action == MotionEvent.ACTION_CANCEL) {
                    v.parent?.requestDisallowInterceptTouchEvent(false)
                }
                false
            }
        }
        list.viewTreeObserver.addOnGlobalLayoutListener(object : android.view.ViewTreeObserver.OnGlobalLayoutListener {
            override fun onGlobalLayout() {
                if (list.childCount < 3) return
                val thirdBottom = list.getChildAt(2).bottom + dp(8)
                if (thirdBottom > 0) {
                    scroll.layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT,
                        thirdBottom,
                    )
                    list.viewTreeObserver.removeOnGlobalLayoutListener(this)
                }
            }
        })
        return scroll
    }

    /**
     * **2E — User Options** [author, 2026-12-03]: pinned header bar in the left-gutter
     * colour (`Palette.RAIL`) over a scrolling list of identity, palette/6×4 color grid,
     * backup, serving node(s), operated node(s), unified mobile/desktop pairing, board
     * storage, and muted-red/gold-pinstripe identity removal.
     */
    private fun optionsView(): View {
        val c = Palette.now
        val focused = Identities.focused()
        val myColor = focusColour()
        val defaultAlias = Gateway.defaultAlias(focused)
        val activeAlias = defaultAlias?.takeIf { it.isNotBlank() } ?: focused.take(8)
        val liveStatus = Attach.statusLine(Gateway.front.status())

        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, dp(4), 0, dp(24))
        }

        // 1. Display name for the current active identity
        column.addView(
            row("Display name for the current active identity", defaultAlias ?: "Not set") {
                editDisplayName()
            },
        )

        // 2. Color palette (inline radio buttons)
        val paletteBlock = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(10))
            addView(
                TextView(this@ShellActivity).apply {
                    text = "Color palette"
                    textSize = 16f
                    setTextColor(c.ink)
                },
            )
            addView(
                TextView(this@ShellActivity).apply {
                    // AUTHOR COPY [author, 2026-12-03]
                    text = "This color indicates subnets, chats, and actions which will be taken as " +
                        "$activeAlias as opposed to any others you may be using on this device."
                    textSize = 12f
                    setTextColor(c.sub)
                    setPadding(0, dp(4), 0, dp(8))
                },
            )
        }
        val paletteGroup = RadioGroup(this).apply {
            orientation = RadioGroup.VERTICAL
            Palette.Scheme.entries.forEachIndexed { idx, scheme ->
                val rb = RadioButton(this@ShellActivity).apply {
                    id = 1000 + idx
                    text = scheme.label
                    textSize = 14f
                    setTextColor(c.ink)
                    isChecked = (scheme == Palette.scheme)
                    setOnClickListener {
                        if (Palette.scheme != scheme) {
                            Palette.save(this@ShellActivity, scheme)
                            drawFromModel()
                            show(place)
                        }
                    }
                }
                addView(rb)
            }
        }
        paletteBlock.addView(paletteGroup)
        column.addView(paletteBlock)

        // 3. Color (inline 6x4 swatch grid for active palette)
        val colorBlock = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(10), dp(16), dp(14))
            addView(
                TextView(this@ShellActivity).apply {
                    text = "Color"
                    textSize = 16f
                    setTextColor(c.ink)
                },
            )
            addView(
                TextView(this@ShellActivity).apply {
                    text = Identities.colourName(myColor)
                    textSize = 12f
                    setTextColor(c.sub)
                    setPadding(0, dp(3), 0, dp(10))
                },
            )
        }
        val swatches = Palette.IDENTITY
        val cols = 6
        val rows = (swatches.size + cols - 1) / cols
        for (r in 0 until rows) {
            val rowLayout = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                ).apply { setMargins(0, dp(4), 0, dp(4)) }
            }
            for (col in 0 until cols) {
                val idx = r * cols + col
                val cell = FrameLayout(this).apply {
                    layoutParams = LinearLayout.LayoutParams(0, dp(44), 1f)
                }
                if (idx < swatches.size) {
                    val (name, swatchColor) = swatches[idx]
                    val selected = swatchColor == myColor
                    val dot = TextView(this).apply {
                        text = if (selected) "✓" else ""
                        textSize = 16f
                        typeface = Type.bold
                        setTextColor(Palette.RAIL_INK)
                        gravity = Gravity.CENTER
                        background = Crowns.colorSwatch(swatchColor, selected, c.ink, dp(2))
                        contentDescription = name
                        isClickable = true
                        isFocusable = true
                        setOnClickListener {
                            Identities.setIdentityColour(this@ShellActivity, focused, swatchColor)
                            drawFromModel()
                            show(place)
                        }
                    }
                    cell.addView(dot, FrameLayout.LayoutParams(dp(38), dp(38), Gravity.CENTER))
                }
                rowLayout.addView(cell)
            }
            colorBlock.addView(rowLayout)
        }
        column.addView(colorBlock)

        // 4. Backup
        val backupPrefs = getSharedPreferences("backup", MODE_PRIVATE)
        val backupKept = backupPrefs.getString("where", null)
        val backupWhenMs = backupPrefs.getLong("when_ms", 0L).takeIf { it > 0L }
        val backupPresent = backupKept != null && runCatching {
            contentResolver.openInputStream(android.net.Uri.parse(backupKept))?.use { true } ?: false
        }.getOrDefault(false)
        val backupBlock = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(12))
            addView(
                TextView(this@ShellActivity).apply {
                    text = "Backup"
                    textSize = 16f
                    setTextColor(c.ink)
                },
            )
            addView(
                TextView(this@ShellActivity).apply {
                    text = Backup.statusSummary(backupWhenMs, System.currentTimeMillis(), backupPresent)
                    textSize = 12f
                    setTextColor(c.sub)
                    setPadding(0, dp(3), 0, dp(8))
                },
            )
            addView(
                Button(this@ShellActivity).apply {
                    text = "Make a backup"
                    layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT,
                    )
                    setOnClickListener {
                        startActivity(Intent(this@ShellActivity, BackupActivity::class.java).putExtra("by", focused))
                    }
                },
            )
        }
        column.addView(backupBlock)

        // 5. Serving node (one color-outlined block per subnet membership, max 3 visible before fade scroll)
        column.addView(sectionHeading("Serving node"))
        val mySubnets = scopes.filter { it.by == focused }
        val operated = OperatorStore.instances(this, focused)
        val servingBlocks = mutableListOf<View>()
        if (mySubnets.isEmpty()) {
            val prefix = "Not attached to any subnet"
            servingBlocks += nodeBlock(
                strokeColor = myColor,
                text = "$prefix\n$liveStatus",
                mono = true,
                registerPrefix = prefix,
            ) {
                startActivity(Intent(this, AttachActivity::class.java).putExtra("by", focused))
            }
        } else {
            for (o in mySubnets) {
                val sid = o.row.id.hex()
                val subnetAlias = o.row.alias?.takeIf { it.isNotBlank() } ?: "subnet ${sid.take(8)}…"
                val carried = Model.servingInfo[focused to sid]
                val ownInst = operated.firstOrNull {
                    !it.unassigned && (it.subnet == sid || (it.subnet == null && o.row.rank.root))
                }
                val ip = carried?.at?.let { hostOf(it).ifEmpty { it } }
                    ?: ownInst?.at?.let { hostOf(it).ifEmpty { it } }
                    ?: "Unattached"
                val opAlias = when {
                    carried?.node == focused -> activeAlias
                    carried != null -> Gateway.aliasOfHeld(focused, carried.node)
                        ?: Model.aliases[carried.node]
                        ?: carried.node.take(8)
                    o.row.patron != null -> {
                        val ph = o.row.patron!!.hex()
                        Gateway.aliasOfHeld(focused, ph) ?: Model.aliases[ph] ?: ph.take(8)
                    }
                    o.row.rank.root -> activeAlias
                    else -> "unknown"
                }
                val prefix = "$ip serving $subnetAlias operated by $opAlias"
                servingBlocks += nodeBlock(
                    strokeColor = myColor,
                    text = "$prefix\n$liveStatus",
                    mono = true,
                    registerPrefix = prefix,
                ) {
                    startActivity(Intent(this, AttachActivity::class.java).putExtra("by", focused))
                }
            }
        }
        column.addView(nodeBlockWindow(servingBlocks))

        // 6. Nodes you run as <active identity alias>
        column.addView(sectionHeading("Nodes you run as $activeAlias"))
        val operatedBlocks = operated.map { inst ->
            val ip = hostOf(inst.at).ifEmpty { inst.at }
            val subnetAlias = when {
                inst.unassigned -> "no subnet"
                inst.subnet != null -> mySubnets.firstOrNull { it.row.id.hex() == inst.subnet }
                    ?.row?.alias?.takeIf { it.isNotBlank() }
                    ?: inst.label.ifBlank { "subnet ${inst.subnet.take(8)}…" }
                else -> inst.label.ifBlank { "unnamed subnet" }
            }
            val prefix = "$ip serving $subnetAlias operated by you as $activeAlias"
            nodeBlock(
                strokeColor = myColor,
                text = "$prefix\n$liveStatus",
                mono = true,
                registerPrefix = prefix,
            ) {
                startActivity(
                    Intent(this, OperatorActivity::class.java)
                        .putExtra("by", focused)
                        .putExtra(OperatorActivity.EXTRA_NODE_AT, inst.at),
                )
            }
        }
        if (operatedBlocks.isNotEmpty()) {
            column.addView(nodeBlockWindow(operatedBlocks))
        }
        // Additional block at the end of the list to enroll or launch a node
        column.addView(
            nodeBlock(
                strokeColor = myColor,
                text = "Enroll an existing unattached node or launch a fresh node at a provider",
                mono = false,
            ) {
                startActivity(Intent(this, OperatorActivity::class.java).putExtra("by", focused))
            },
        )

        // 7. Pair a new device to this identity (unified mobile + desktop)
        column.addView(
            row(
                "Pair a new device to this identity",
                "Attach this identity to a new mobile or desktop client and sync that device to this device's data.",
            ) {
                startActivity(Intent(this, PairingActivity::class.java).putExtra("by", focused))
            },
        )

        // 8. Board storage
        column.addView(
            row(
                "Board storage",
                "${Identities.poolName(focusPool())} on this phone for each subnet's board, oldest posts are deleted first",
            ) {
                choosePool()
            },
        )

        // 9. Remove this identity (muted red with FN Gold dexter pinstripe)
        val removeCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = Crowns.dangerPinstripe(
                ground = Palette.DANGER_GROUND,
                stripe = Palette.CROWN_GOLD,
                radiusPx = dp(10),
                strokePx = dp(2),
                spacingPx = dp(14),
            )
            setPadding(dp(16), dp(14), dp(16), dp(14))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(dp(16), dp(18), dp(16), dp(12)) }
            isClickable = true
            isFocusable = true
            setOnClickListener { removeIdentity() }
            addView(
                TextView(this@ShellActivity).apply {
                    text = "Remove this identity"
                    textSize = 16f
                    typeface = Type.bold
                    setTextColor(Palette.RAIL_INK)
                },
            )
        }
        column.addView(removeCard)

        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            addView(Screen.pinnedHeader(this@ShellActivity, "User Options") { if (!back()) go(Chrome.Place.Home) })
            addView(
                ScrollView(this@ShellActivity).apply { addView(column) },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f),
            )
        }
    }

    private fun view(where: Chrome.Place): View {
        if (where is Chrome.Place.Home) return homeView()
        if (where is Chrome.Place.Subnet) return subnetView(where)
        if (where is Chrome.Place.Options) return optionsView()
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        var pinnedTitle: String? = null
        var pinnedBack: Chrome.Place? = null
        when (where) {
            is Chrome.Place.Home, is Chrome.Place.Subnet, is Chrome.Place.Options -> { /* handled above */ }
            is Chrome.Place.Direct -> {
                // not reached: the rail's orb opens the conversations
                // screen until the Direct view is built
            }
            is Chrome.Place.SubnetOptions -> {
                val c = Palette.now
                val holder = scopes.firstOrNull { it.row.id.hex() == where.id }
                val by = holder?.by ?: Identities.focused()
                val scope = holder?.row
                val s = scope?.rank
                val subnetName = scope?.alias?.takeIf { it.isNotBlank() } ?: "subnet ${where.id.take(8)}…"
                val patronHex = scope?.patron?.hex()
                val patronName = patronHex?.let { ph ->
                    Gateway.aliasOfHeld(by, ph) ?: Model.aliases[ph] ?: ph.take(8)
                }
                pinnedTitle = subnetHeaderTitle(holder, where.id)
                pinnedBack = Chrome.Place.Subnet(where.id)

                // 1. Per-subnet avatar & alias [author, 2026-12-03]
                column.addView(sectionHeading("Your avatar in $subnetName"))
                val defAlias = Gateway.defaultAlias(by)
                val ownAlias = scope?.ownAlias?.takeIf { it.isNotBlank() }
                val effectiveName = ownAlias ?: defAlias ?: by.take(8)
                val aliasSummary = ownAlias ?: (defAlias?.let { "$it (default)" } ?: "Not set")
                val picBytes = Identities.profileImage(this, by, where.id)
                val picBitmap = picBytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }

                val picRow = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dp(16), dp(8), dp(16), dp(8))
                }
                picRow.addView(
                    TextView(this).apply {
                        if (picBitmap != null) {
                            background = Crowns.picture(picBitmap)
                        } else {
                            text = effectiveName.trim().take(1).uppercase()
                            textSize = 36f
                            typeface = Type.bold
                            setTextColor(Palette.RAIL_INK)
                            gravity = Gravity.CENTER
                            background = Crowns.disc(Identities.colourOf(colours, by))
                        }
                        layoutParams = LinearLayout.LayoutParams(dp(104), dp(104))
                            .apply { setMargins(0, 0, dp(16), 0) }
                        contentDescription = "Your avatar in $subnetName"
                    },
                )
                val picButtons = LinearLayout(this).apply {
                    orientation = LinearLayout.VERTICAL
                    addView(
                        Button(this@ShellActivity).apply {
                            text = if (picBitmap == null) "Choose picture" else "Change picture"
                            setOnClickListener { pickSubnetProfileImage(by, where.id) }
                        },
                    )
                    if (picBitmap != null) {
                        addView(
                            Button(this@ShellActivity).apply {
                                text = "Clear"
                                layoutParams = LinearLayout.LayoutParams(
                                    LinearLayout.LayoutParams.WRAP_CONTENT,
                                    LinearLayout.LayoutParams.WRAP_CONTENT,
                                ).apply { setMargins(0, dp(6), 0, 0) }
                                setOnClickListener { clearSubnetProfileImage(by, where.id, ownAlias) }
                            },
                        )
                    }
                }
                picRow.addView(picButtons)
                column.addView(picRow)
                column.addView(
                    row("Your alias in $subnetName", aliasSummary) {
                        editSubnetOwnAlias(by, where.id, ownAlias)
                    },
                )

                // 2. Authority & Rotation [author, 2026-12-03]
                column.addView(sectionHeading("Authority"))
                if (patronHex != null && patronName != null) {
                    val line = Gateway.lines(by).firstOrNull {
                        it.anchor.hex() == where.id && it.patron.hex() == patronHex
                    } ?: Gateway.lines(by).firstOrNull { it.patron.hex() == patronHex }
                    val adoptedAtSec = line?.adoptedAt?.toLong() ?: 0L

                    val leaveBlock = LinearLayout(this).apply {
                        orientation = LinearLayout.VERTICAL
                        setPadding(dp(16), dp(10), dp(16), dp(10))
                        addView(
                            TextView(this@ShellActivity).apply {
                                // AUTHOR COPY [author, 2026-12-03]
                                text = Chrome.clientSinceLine(patronName, subnetName, adoptedAtSec)
                                textSize = 15f
                                setTextColor(c.ink)
                                setPadding(0, 0, 0, dp(8))
                            },
                        )
                        addView(
                            Button(this@ShellActivity).apply {
                                // AUTHOR COPY [author, 2026-12-03]
                                text = "Leave this subnet"
                                layoutParams = LinearLayout.LayoutParams(
                                    LinearLayout.LayoutParams.MATCH_PARENT,
                                    LinearLayout.LayoutParams.WRAP_CONTENT,
                                )
                                setOnClickListener {
                                    startActivity(Intent(this@ShellActivity, LeavingActivity::class.java).putExtra("by", by))
                                }
                            },
                        )
                    }
                    column.addView(leaveBlock)

                    val rotateBlock = LinearLayout(this).apply {
                        orientation = LinearLayout.VERTICAL
                        setPadding(dp(16), dp(12), dp(16), dp(10))
                        addView(
                            TextView(this@ShellActivity).apply {
                                // AUTHOR COPY [author, 2026-12-03]
                                text = "Rotate the ID you use in $subnetName"
                                textSize = 15f
                                typeface = Type.bold
                                setTextColor(c.ink)
                            },
                        )
                        addView(
                            TextView(this@ShellActivity).apply {
                                // AUTHOR COPY [author, 2026-12-03]
                                text = "Meet with $patronName to be re-adopted under a different ID. " +
                                    "Your data and connections will be preserved."
                                textSize = 13f
                                setTextColor(c.sub)
                                setPadding(0, dp(4), 0, dp(8))
                            },
                        )
                        addView(
                            Button(this@ShellActivity).apply {
                                // AUTHOR COPY [author, 2026-12-03]
                                text = "Meet with $patronName"
                                layoutParams = LinearLayout.LayoutParams(
                                    LinearLayout.LayoutParams.MATCH_PARENT,
                                    LinearLayout.LayoutParams.WRAP_CONTENT,
                                )
                                setOnClickListener {
                                    chooseRotationIdentity(by, patronName, subnetName)
                                }
                            },
                        )
                    }
                    column.addView(rotateBlock)
                } else {
                    column.addView(owed("You are the root of $subnetName."))
                }

                // 3. Members & downline list [author, 2026-12-02]
                column.addView(sectionHeading("Members & downline"))
                column.addView(owed(Shell.downline(s)))
                val members = Gateway.contactsHeld()
                    .filter { it.by == by && it.row.subnet?.hex() == where.id }
                    .sortedWith(
                        compareBy<Identities.Owned<uniffi.rhtn_model.Contact>>(
                            { Chrome.memberSortKey(it.row.inLine, it.row.offset) },
                            { -(it.row.offset ?: 0) },
                            { (it.row.alias ?: it.row.keyhash.hex()).lowercase() },
                        ),
                    )
                if (members.isEmpty()) {
                    column.addView(owed("No other members in your horizon here yet."))
                } else {
                    for (m in members) {
                        val key = m.row.keyhash.hex()
                        val display = m.row.alias?.takeIf { it.isNotBlank() } ?: "${key.take(8)}…"
                        val role = Chrome.memberRole(m.row.inLine, m.row.offset)
                        val meta = SpannableStringBuilder(role)
                        Chrome.standing(m.row.offset)?.let { st ->
                            meta.append(" · ")
                            val from = meta.length
                            meta.append(st)
                            if (m.row.inLine) {
                                meta.setSpan(StyleSpan(Typeface.BOLD), from, meta.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                            }
                        }
                        val orbView = People.orb(this, by, key, display, m.row, dp(38))
                        (orbView.layoutParams as LinearLayout.LayoutParams).setMargins(0, 0, dp(12), 0)
                        val memberRow = LinearLayout(this).apply {
                            orientation = LinearLayout.HORIZONTAL
                            gravity = Gravity.CENTER_VERTICAL
                            setPadding(dp(16), dp(8), dp(16), dp(8))
                            isClickable = m.row.sealable
                            if (m.row.sealable) {
                                setOnClickListener {
                                    startActivity(
                                        Intent(this@ShellActivity, ConversationActivity::class.java)
                                            .putExtra("peer", key)
                                            .putExtra("by", by),
                                    )
                                }
                            }
                            addView(orbView)
                            addView(
                                LinearLayout(this@ShellActivity).apply {
                                    orientation = LinearLayout.VERTICAL
                                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                                    addView(
                                        TextView(this@ShellActivity).apply {
                                            text = display
                                            textSize = 15f
                                            typeface = Type.bold
                                            setTextColor(c.ink)
                                            maxLines = 1
                                        },
                                    )
                                    addView(
                                        TextView(this@ShellActivity).apply {
                                            text = meta
                                            textSize = 12f
                                            setTextColor(c.muted)
                                            maxLines = 1
                                        },
                                    )
                                },
                            )
                        }
                        column.addView(memberRow)
                    }
                }

                // 4. Root-only subnet naming & Operator-only instance link
                if (s?.root == true) {
                    column.addView(sectionHeading("Subnet name"))
                    column.addView(nameSubnet(by, where.id, scope.alias))
                }
                if (s?.operator == true) {
                    column.addView(sectionHeading("Operator"))
                    column.addView(
                        row("Your node here", "its administration pages, through the operator's own section") {
                            startActivity(Intent(this, OperatorActivity::class.java).putExtra("by", by))
                        },
                    )
                }
            }
            is Chrome.Place.Thread -> column.addView(owed("One thread, full screen."))
            is Chrome.Place.Resource -> column.addView(owed("A resource's page, in its frame."))
            is Chrome.Place.Meet -> column.addView(owed("Meeting somebody."))
        }
        val scroll = ScrollView(this).apply { addView(column) }
        val title = pinnedTitle ?: return scroll
        val fallback = pinnedBack ?: Chrome.Place.Home
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            addView(Screen.pinnedHeader(this@ShellActivity, title) { if (!back()) go(fallback) })
            addView(scroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
        }
    }

    /**
     * A place's title, with a back control where the chrome is hidden
     * ([Chrome.back]) and nothing where it is not; `go` is what tapping
     * the title does, where it does anything, and `trailing` provides a
     * visual affordance on clickable headers (e.g. `⚙  ›`).
     *
     * **The `‹` is back** [author, 2026-11-20]: it steps the history as the
     * platform's back does, and `back` is where it goes only if the
     * history has nowhere to go, which a place with no chrome never is.
     */
    private fun bar(
        title: String,
        back: Chrome.Place?,
        trailing: String? = null,
        go: (() -> Unit)? = null,
    ): View {
        val c = Palette.now
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(14), dp(16), dp(10))
            if (back != null) {
                addView(
                    TextView(this@ShellActivity).apply {
                        text = "‹"
                        textSize = 26f
                        setTextColor(c.ink)
                        setPadding(dp(8), 0, dp(14), dp(2))
                        contentDescription = "Back"
                        isClickable = true
                        setOnClickListener {
                            if (!this@ShellActivity.back()) this@ShellActivity.go(back)
                        }
                    },
                )
            } else {
                setPadding(dp(16), dp(14), dp(16), dp(10))
            }
            if (go != null) {
                isClickable = true
                isFocusable = true
                setOnClickListener { go() }
            }
            addView(
                TextView(this@ShellActivity).apply {
                    text = title
                    textSize = 19f
                    typeface = Type.bold
                    setTextColor(c.ink)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                },
            )
            if (trailing != null) {
                addView(
                    TextView(this@ShellActivity).apply {
                        text = trailing
                        textSize = 16f
                        setTextColor(c.muted)
                        setPadding(dp(8), 0, 0, 0)
                    },
                )
            }
        }
    }

    /** One row that goes somewhere: a label, and beneath it what that is. */
    private fun row(label: String, sub: String?, subView: TextView? = null, go: () -> Unit): View {
        val c = Palette.now
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(14))
            isClickable = true
            setOnClickListener { go() }
            addView(
                TextView(this@ShellActivity).apply {
                    text = label
                    textSize = 16f
                    setTextColor(c.ink)
                },
            )
            val under = subView ?: sub?.let {
                TextView(this@ShellActivity).apply {
                    text = it
                    textSize = 12f
                    setTextColor(c.sub)
                }
            }
            under?.let { addView(it.apply { setPadding(0, dp(3), 0, 0) }) }
        }
    }

    /**
     * **The root names the subnet** (`Robot/light-client-screens.md`,
     * subnet options: *the subnet's name becomes editable* for the root)
     * — by convention, which `light-client-requirements.md` §4.4 makes
     * the root's while nothing enforces it, so the row says so. The same
     * publication the Done screen asks for at formation; here for a
     * subnet formed before that prompt existed, or renamed.
     */
    private fun nameSubnet(by: String, id: String, current: String?): View {
        val c = Palette.now
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(10), dp(16), dp(10))
        }
        val field = android.widget.EditText(this).apply {
            hint = current ?: "the subnet's name"
            textSize = 16f
            setSingleLine()
        }
        val said = TextView(this).apply {
            textSize = 12f
            setTextColor(c.sub)
            text = "You are its root, so you can set its name by convention (this is not enforced)."
        }
        column.addView(said)
        column.addView(field)
        column.addView(
            android.widget.Button(this).apply {
                text = if (current == null) "Name the subnet" else "Rename the subnet"
                setOnClickListener {
                    val typed = field.text.toString().trim()
                    Identity.aliasRefusal(typed)?.let { said.text = it; return@setOnClickListener }
                    said.text = "publishing…"
                    Thread({
                        val why = Gateway.publishSubnetAlias(by, id, typed)
                        runOnUiThread {
                            if (isFinishing) return@runOnUiThread
                            said.text = why?.let { "not published: $it" } ?: "Named $typed; published to your node."
                            if (why == null) Model.refresh(setOf(uniffi.rhtn_model.Noun.SUBNETS))
                        }
                    }, "fueros-subnet-name").start()
                }
            },
        )
        return column
    }

    /** What a place does not hold yet, said in the muted ink. */
    private fun owed(what: String): View = TextView(this).apply {
        text = what
        textSize = 14f
        setTextColor(Palette.now.muted)
        setPadding(dp(16), dp(12), dp(16), dp(16))
    }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private companion object {
        /** The rail's width, which the orbs fill less a hair each side. */
        const val RAIL_DP = 68

        /** The bottom-right multi-purpose QR scanner orb diameter (slightly larger than foot controls). */
        const val QR_ORB_DP = 58

        /** Request code for picking a per-subnet profile picture on 2D Subnet Options. */
        const val PICK_PROFILE_IMAGE = 7452
    }
}

/**
 * **The rail's shapes, drawn rather than drawable** — the shell carries no
 * XML, so an orb and its crown are a `Path` on a `Canvas`.
 *
 * The crown is in two halves: the band's back passes behind the orb's
 * foot, and its front sweep crosses just over it, so the orb sits in it as
 * in a stand [author, 2026-10-27]. Only the full crown has points, and
 * only its three frontmost show.
 */
object Crowns {

    /** A picture cropped cleanly to a circular avatar. */
    fun picture(bitmap: Bitmap): Drawable = object : Drawable() {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        override fun draw(canvas: Canvas) {
            val b = bounds
            val side = minOf(bitmap.width, bitmap.height).toFloat()
            val scale = minOf(b.width(), b.height()) / side
            paint.shader = BitmapShader(bitmap, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
                setLocalMatrix(
                    Matrix().apply {
                        setScale(scale, scale)
                        postTranslate(
                            b.left - (bitmap.width - side) / 2f * scale,
                            b.top - (bitmap.height - side) / 2f * scale,
                        )
                    },
                )
            }
            canvas.drawCircle(b.exactCenterX(), b.exactCenterY(), minOf(b.width(), b.height()) / 2f, paint)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /** A filled circle, for an orb or a count. */
    fun disc(colour: Int): Drawable = object : Drawable() {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = colour }
        override fun draw(canvas: Canvas) {
            val b = bounds
            canvas.drawCircle(b.exactCenterX(), b.exactCenterY(), minOf(b.width(), b.height()) / 2f, paint)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /** A filled circle with a narrow coloured outline (`Msg.` orb) [author, 2026-12-02]. */
    fun outlinedDisc(fillColour: Int, strokeColour: Int, strokePx: Int): Drawable = object : Drawable() {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = fillColour
        }
        private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = strokeColour
            strokeWidth = strokePx.toFloat()
        }
        override fun draw(canvas: Canvas) {
            val b = bounds
            val r = minOf(b.width(), b.height()) / 2f - stroke.strokeWidth / 2f
            canvas.drawCircle(b.exactCenterX(), b.exactCenterY(), r, fill)
            canvas.drawCircle(b.exactCenterX(), b.exactCenterY(), r, stroke)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /**
     * **Rubin's vase silhouette for the Meet orb** [author, 2026-12-02]:
     * retains the exact circular size and outline of the other rail orbs, with
     * the Rubin vase defined by subtracting two facing human profiles (negative
     * space) from the left and right flanks of that circular disc.
     */
    fun rubinVase(colour: Int): Drawable = object : Drawable() {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = colour
        }
        override fun draw(canvas: Canvas) {
            val b = bounds
            val cx = b.exactCenterX()
            val cy = b.exactCenterY()
            val d = minOf(b.width(), b.height()).toFloat()
            val l = cx - d / 2f
            val t = cy - d / 2f
            fun x(u: Float) = l + d * u
            fun y(v: Float) = t + d * v

            val circle = Path().apply {
                addCircle(cx, cy, d / 2f, Path.Direction.CW)
            }
            fun facePath(mirror: Boolean): Path {
                fun fx(u: Float) = x(if (mirror) 1f - u else u)
                return Path().apply {
                    moveTo(fx(1.10f), y(0.12f))
                    lineTo(fx(0.87f), y(0.15f))
                    // Forehead curving inward to brow
                    cubicTo(fx(0.76f), y(0.17f), fx(0.68f), y(0.21f), fx(0.66f), y(0.28f))
                    // Brow to eye-socket indent
                    quadTo(fx(0.73f), y(0.32f), fx(0.71f), y(0.35f))
                    // Nose bridge to crisp tip and underside
                    lineTo(fx(0.56f), y(0.44f))
                    lineTo(fx(0.70f), y(0.48f))
                    // Upper lip
                    quadTo(fx(0.62f), y(0.51f), fx(0.71f), y(0.55f))
                    // Lower lip
                    quadTo(fx(0.64f), y(0.59f), fx(0.72f), y(0.63f))
                    // Rounded chin & jaw sweeping cleanly out past the circle edge
                    cubicTo(fx(0.62f), y(0.67f), fx(0.64f), y(0.74f), fx(0.77f), y(0.78f))
                    quadTo(fx(0.84f), y(0.80f), fx(0.87f), y(0.85f))
                    lineTo(fx(1.10f), y(0.88f))
                    close()
                }
            }
            val vase = Path(circle)
            vase.op(facePath(mirror = false), Path.Op.DIFFERENCE)
            vase.op(facePath(mirror = true), Path.Op.DIFFERENCE)
            canvas.drawPath(vase, fill)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /**
     * **Multi-purpose QR scanner orb** [author, 2026-12-02]: filled circle
     * with a crisp viewfinder bracket + QR finder-square glyph.
     */
    fun qrScanner(fillColour: Int, inkColour: Int, ringColour: Int, ringPx: Int): Drawable = object : Drawable() {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = fillColour
        }
        private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = ringColour
            strokeWidth = ringPx.toFloat()
        }
        private val glyphStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = inkColour
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        private val glyphFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = inkColour
        }
        override fun draw(canvas: Canvas) {
            val b = bounds
            val cx = b.exactCenterX()
            val cy = b.exactCenterY()
            val side = minOf(b.width(), b.height()).toFloat()
            val r = side / 2f - ring.strokeWidth / 2f
            canvas.drawCircle(cx, cy, r, fill)
            canvas.drawCircle(cx, cy, r, ring)

            val l = cx - side * 0.25f
            val t = cy - side * 0.25f
            val u = side * 0.50f
            glyphStroke.strokeWidth = side * 0.048f

            // Outer viewfinder corners
            val arm = u * 0.26f
            fun corner(x0: Float, y0: Float, dx: Float, dy: Float) {
                val p = Path().apply {
                    moveTo(x0, y0 + dy)
                    lineTo(x0, y0)
                    lineTo(x0 + dx, y0)
                }
                canvas.drawPath(p, glyphStroke)
            }
            corner(l, t, arm, arm)
            corner(l + u, t, -arm, arm)
            corner(l, t + u, arm, -arm)
            corner(l + u, t + u, -arm, -arm)

            // Three miniature QR finder squares + bottom-right dots
            val pad = u * 0.16f
            val sq = u * 0.26f
            val innerStroke = Paint(glyphStroke).apply { strokeWidth = side * 0.036f }
            canvas.drawRect(l + pad, t + pad, l + pad + sq, t + pad + sq, innerStroke)
            canvas.drawRect(l + u - pad - sq, t + pad, l + u - pad, t + pad + sq, innerStroke)
            canvas.drawRect(l + pad, t + u - pad - sq, l + pad + sq, t + u - pad, innerStroke)
            val dot = sq * 0.42f
            val bx = l + u - pad - sq
            val by = t + u - pad - sq
            canvas.drawRect(bx, by, bx + dot, by + dot, glyphFill)
            canvas.drawRect(bx + sq - dot, by + sq - dot, bx + sq, by + sq, glyphFill)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /** A rounded rectangle, for the foot's bar and its icon. */
    fun rounded(colour: Int, radius: Int): Drawable = object : Drawable() {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = colour }
        override fun draw(canvas: Canvas) {
            val b = bounds
            canvas.drawRoundRect(
                b.left.toFloat(), b.top.toFloat(), b.right.toFloat(), b.bottom.toFloat(),
                radius.toFloat(), radius.toFloat(), paint,
            )
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /**
     * **Inline 6×4 palette swatch** [author, 2026-12-03]: filled circle in the
     * hue, surrounded by an outer contrast ring when selected.
     */
    fun colorSwatch(fillColour: Int, selected: Boolean, ringColour: Int, ringPx: Int): Drawable = object : Drawable() {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = fillColour
        }
        private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = ringColour
            strokeWidth = ringPx.toFloat()
        }
        override fun draw(canvas: Canvas) {
            val b = bounds
            val cx = b.exactCenterX()
            val cy = b.exactCenterY()
            val half = minOf(b.width(), b.height()) / 2f
            if (selected) {
                val outerR = half - ringPx / 2f
                val innerR = half - ringPx * 2.4f
                canvas.drawCircle(cx, cy, innerR.coerceAtLeast(1f), fill)
                canvas.drawCircle(cx, cy, outerR.coerceAtLeast(1f), ring)
            } else {
                canvas.drawCircle(cx, cy, (half - ringPx).coerceAtLeast(1f), fill)
            }
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /**
     * **Muted red background with FN Gold dexter pinstripes** [author, 2026-12-03]:
     * thin parallel diagonal pinstripes running top-left to bottom-right (bend dexter)
     * clipped to rounded corners, with a crisp FN Gold hairline border.
     */
    fun dangerPinstripe(
        ground: Int,
        stripe: Int,
        radiusPx: Int,
        strokePx: Int,
        spacingPx: Int,
    ): Drawable = object : Drawable() {
        private val bg = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = ground
        }
        private val pin = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = (stripe and 0x00FFFFFF) or 0x77000000
            strokeWidth = strokePx * 0.85f
        }
        private val border = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = stripe
            strokeWidth = strokePx.toFloat()
        }
        override fun draw(canvas: Canvas) {
            val b = bounds
            val rect = RectF(
                b.left + strokePx / 2f,
                b.top + strokePx / 2f,
                b.right - strokePx / 2f,
                b.bottom - strokePx / 2f,
            )
            val clip = Path().apply {
                addRoundRect(rect, radiusPx.toFloat(), radiusPx.toFloat(), Path.Direction.CW)
            }
            val saved = canvas.save()
            canvas.clipPath(clip)
            canvas.drawRoundRect(rect, radiusPx.toFloat(), radiusPx.toFloat(), bg)
            val h = rect.height()
            val step = spacingPx.coerceAtLeast(4).toFloat()
            var x = rect.left - h
            while (x < rect.right + step) {
                canvas.drawLine(x, rect.top, x + h, rect.bottom, pin)
                x += step
            }
            canvas.restoreToCount(saved)
            canvas.drawRoundRect(rect, radiusPx.toFloat(), radiusPx.toFloat(), border)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /** The half of the band that passes behind the orb. */
    fun behind(crown: Chrome.Crown): Drawable = band(crown, front = false)

    /** The sweep that crosses in front of its foot, with the points. */
    fun front(crown: Chrome.Crown): Drawable = band(crown, front = true)

    private fun colourOf(crown: Chrome.Crown): Int? = when (crown) {
        Chrome.Crown.NONE -> null
        Chrome.Crown.SILVER -> Palette.SILVER
        Chrome.Crown.GOLD, Chrome.Crown.FULL -> Palette.GOLD
    }

    private fun band(crown: Chrome.Crown, front: Boolean): Drawable = object : Drawable() {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
        }
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

        override fun draw(canvas: Canvas) {
            val colour = colourOf(crown) ?: return
            paint.color = colour
            fill.color = colour
            val b = bounds
            val w = b.width().toFloat()
            val h = b.height().toFloat()
            paint.strokeWidth = if (crown == Chrome.Crown.SILVER) w * 0.023f else w * 0.030f
            // the band's ends sit on the orb's lower third, and it bows
            // away from the orb behind and across it in front
            val x0 = b.left + w * 0.197f
            val x1 = b.left + w * 0.803f
            val y = b.top + h * 0.788f
            val bow = if (front) b.top + h * 1.0f else b.top + h * 0.576f
            val p = Path().apply {
                moveTo(x0, y)
                quadTo(b.exactCenterX(), bow, x1, y)
            }
            if (front && crown == Chrome.Crown.FULL) {
                // the three frontmost of eight points; the rest are behind
                // an orb much larger than the crown
                for ((a, b2, c) in POINTS) {
                    canvas.drawPath(
                        Path().apply {
                            moveTo(b.left + w * a.first, b.top + h * a.second)
                            lineTo(b.left + w * b2.first, b.top + h * b2.second)
                            lineTo(b.left + w * c.first, b.top + h * c.second)
                            close()
                        },
                        fill,
                    )
                }
            }
            canvas.drawPath(p, paint)
        }

        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(f: android.graphics.ColorFilter?) {}
        @Deprecated("the platform's own abstract member")
        override fun getOpacity(): Int = android.graphics.PixelFormat.TRANSLUCENT
    }

    /**
     * The three visible points, as fractions of the orb's box: each a
     * plain filled triangle whose base follows the band.
     *
     * **Lowered after seeing them on a phone** [2026-10-28]: the middle
     * point peaked at 0.65 of the orb and reached into the mark's
     * glyphs, which is more than *only the lowermost part of the circle*
     * [author, 2026-10-27]. The peaks sit a sixteenth lower, clear of a
     * centred mark.
     */
    private val POINTS = listOf(
        Triple(0.203f to 0.792f, 0.286f to 0.757f, 0.370f to 0.874f),
        Triple(0.409f to 0.885f, 0.500f to 0.712f, 0.591f to 0.885f),
        Triple(0.630f to 0.874f, 0.714f to 0.757f, 0.797f to 0.792f),
    )
}
