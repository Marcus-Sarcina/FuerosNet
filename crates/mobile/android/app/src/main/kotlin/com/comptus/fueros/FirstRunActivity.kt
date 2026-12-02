package com.comptus.fueros

import android.app.Activity
import android.content.Intent
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.view.Gravity
import android.view.WindowManager
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.MultiAutoCompleteTextView
import android.widget.ScrollView
import android.widget.TextView
import java.security.SecureRandom

/**
 * **The first run: a new identity, or one restored from its phrase**
 * [author, 2026-10-29] (the screens sheet's A1–A2;
 * `light-client-requirements.md` §9).
 *
 * The shell minted the seeds silently at the first start until now. The
 * author's ruling replaces that with a choice, and makes the key material
 * and the phrase the thing the person sees first — which is also where
 * the bench reads a fresh phone's material from, the Conversations screen
 * that showed it having gone with the old Home.
 *
 * **Three steps, one screen each.**
 *
 *  - **The choice**: start a new identity, or restore one from its seed
 *    phrase, above the FuerosNet crown.
 *  - **New**: 32 bytes are minted here, the kernel's two seeds derived
 *    from them ([Identity.seeds]) and sealed under the shell's own
 *    custody, the kernel brought up on them, and the screen shows the
 *    24 words — **once**, as §9 requires; nothing redisplays them —
 *    followed by the expandable public key material. **Restore**: the
 *    words typed with the standard list completing each, read back into
 *    the same master and the same seeds, then an optional backup import.
 *  - **The name**: a default alias, required, which the kernel keeps and
 *    publishes to every subnet the person has not named themselves
 *    differently in (pre-filled when restored from a backup that carried
 *    one).
 */
class FirstRunActivity : Activity() {

    private lateinit var body: LinearLayout
    private var words: List<String> = emptyList()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(Screen.gutter(context), 48, Screen.gutter(context), 48)
        }
        val frame = ScrollView(this).apply {
            isFillViewport = true
            addView(
                body,
                FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.WRAP_CONTENT,
                ),
            )
        }
        Screen.insetting(frame)
        setContentView(frame)
        words = runCatching {
            assets.open("bip39/english.txt").bufferedReader().useLines { Identity.wordlist(it) }
        }.getOrDefault(emptyList())
        // **an identity with no name yet lands on the name step** [2026-10-29]:
        // the seeds are sealed before the material is shown, so a process
        // killed between that screen and the name — the bench's restart
        // does exactly this — has an identity and owes the name still.
        // **Decided by what the device holds, not by the intent that first
        // opened this screen** [bench, 2026-10-30]: the keyboard's
        // appearance recreates this activity on the TCLs, and a restored
        // identity sitting on the name step came back as the choice of new
        // or restored, which reads as a wipe
        // **A phrase owed outranks everything** ([owedPhrase]): it is the
        // one thing here that cannot be shown again, and every other
        // branch reads device state that a recreation reads the same way.
        // **[ADDING] is tried after the name step**, for the matching
        // reason: the intent survives a recreation, so an add that had
        // reached the name would come back as the choice of new or
        // restored and read as a wipe.
        when {
            owedPhrase != null -> shown(Gateway.materialHex(Identities.focused()), owedPhrase)
            !Identities.hasIdentity(this) -> choice()
            intent.getBooleanExtra(NAME_ONLY, false) || Gateway.defaultAlias(Identities.focused()) == null -> name()
            // **the picker already asked which way**, so neither door is
            // offered a second time
            intent.getBooleanExtra(GENERATE, false) -> create()
            intent.getBooleanExtra(RESTORE, false) -> restore()
            intent.getBooleanExtra(ADDING, false) -> choice()
            else -> {
                startActivity(Intent(this, ShellActivity::class.java))
                finish()
            }
        }
    }

    companion object {
        /** The extra that opens this screen at the name step alone. */
        const val NAME_ONLY = "name_only"

        /**
         * The extra that opens the choice although this device already
         * holds an identity: the selector's own last row
         * ([Identities.ANOTHER]) is the only thing that passes it, and
         * both doors behind it add rather than replace
         * ([Gateway.createIdentity]).
         */
        const val ADDING = "adding"

        /**
         * **The phrase this screen still owes somebody** [bench,
         * 2026-11-10], held for the process and nowhere else.
         */
        @Volatile
        var owedPhrase: List<String>? = null

        /**
         * **Which way the picker chose** [author, 2026-11-10]: its
         * `<New Identity>` row asks *generate* or *from a seed phrase*
         * before anything opens, so this screen goes straight to the one
         * that was chosen and the choice is not put twice.
         */
        const val GENERATE = "generate"

        /** The other way, by the same route. */
        const val RESTORE = "restore"

        /** The one request code this screen opens a file under. */
        private const val OPEN_BACKUP = 7449
    }

    /** Short identity keyhash formatted identically to an unaliased identity in the client. */
    private fun idHash(): String =
        Identities.focused().takeIf { it.isNotBlank() }?.take(8)
            ?: Gateway.keyhash(Identities.focused())?.take(8)
            ?: ""

    /** Guard the seed phrase screen against screenshots on releasable builds. */
    private fun setSecureWindow(on: Boolean) {
        if (BuildConfig.FIELD_TEST) return
        if (on) {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    // ---- 1A. the choice ------------------------------------------------

    private fun choice() {
        setSecureWindow(false)
        body.removeAllViews()
        title("Fueros")
        // AUTHOR COPY [author, 2026-12-02]
        para(
            if (Identities.hasIdentity(this)) {
                "Add another identity to this device.\n" +
                    "Create a new identity, or restore one from a stored seed phrase.\n" +
                    "Identities and data already on this device will remain."
            } else {
                "This device has no identity yet. Start a new one, or restore one from a stored seed phrase."
            },
        )
        button("Start a new identity") { create() }
        button("Restore from a seed phrase") { restore() }
        if (words.size != Identity.LIST) {
            para("The wordlist is not in this build, so neither door can open: ${words.size} words read.")
        }
        // **FuerosNet crown** [author, 2026-12-02]: below the controls,
        // centred vertically and horizontally, scaled to 3/4 screen width
        val crownSide = (resources.displayMetrics.widthPixels * 3) / 4
        val crownWrap = FrameLayout(this).apply {
            minimumHeight = crownSide + dp(32)
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
                1f,
            ).apply { setMargins(0, dp(16), 0, dp(16)) }
            addView(
                ImageView(this@FirstRunActivity).apply {
                    setImageResource(R.drawable.fn_crown)
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    contentDescription = "FuerosNet crown"
                    layoutParams = FrameLayout.LayoutParams(crownSide, crownSide, Gravity.CENTER)
                },
            )
        }
        body.addView(crownWrap)
    }

    // ---- 1B. new -------------------------------------------------------

    private fun create() {
        if (words.size != Identity.LIST) return
        setSecureWindow(false)
        val master = ByteArray(Identity.ENTROPY_BYTES).also { SecureRandom().nextBytes(it) }
        val phrase = Identity.phrase(master, words)
        val seeds = Identity.seeds(master)
        master.fill(0)
        body.removeAllViews()
        title("Your identity")
        para("Bringing the kernel up on it…")
        // **owed before the kernel is touched**: everything after this
        // line can recreate this activity, and from here on a recreation
        // redraws the phrase rather than routing past it
        owedPhrase = phrase
        if (!Identities.createIdentity(this, seeds)) {
            owedPhrase = null
            para("This device's own storage refused the seeds; nothing was made.")
            button("Back") { choice() }
            return
        }
        seeds.fill(0)
        Thread({
            val material = waitForMaterial()
            runOnUiThread { if (!isFinishing) shown(material, phrase) }
        }, "fueros-first-run").start()
    }

    /** The material once the kernel is up, or null after thirty seconds. */
    private fun waitForMaterial(): String? {
        val until = System.currentTimeMillis() + 30_000
        while (System.currentTimeMillis() < until) {
            Gateway.materialHex(Identities.focused())?.let { return it }
            Thread.sleep(200)
        }
        return null
    }

    /**
     * **1B (new) / 1C step 2 (restored).**
     *
     * On the new-identity path (`phrase != null`): shows the 24 words once,
     * followed immediately by `I have written them down`, then the expandable
     * Public key material box.
     *
     * On the restored path (`phrase == null`): shows the `Records` recovery
     * copy and actions (`Open a backup file`, `Continue`), revealing the
     * `PRD-09` disclosure only after the user returns from the file picker
     * having selected a backup file, followed by the expandable Public key
     * material box below the actions.
     */
    private fun shown(material: String?, phrase: List<String>?) {
        setSecureWindow(phrase != null)
        if (phrase == null) restoredMaterial = material
        body.removeAllViews()
        val id = idHash()
        if (phrase != null) {
            // AUTHOR COPY [author, 2026-12-02]
            title(if (id.isNotEmpty()) "Your identity: $id" else "Your identity")
            heading("Your seed phrase")
            para(
                "Write these 24 words down, in order, and keep them apart from this " +
                    "device. They are the whole of your identity: anyone holding them is " +
                    "you, and nothing can show them again.",
            )
            mono(Identity.laidOut(phrase))
            button("I have written them down") {
                // **the only thing that clears it** ([owedPhrase]): the person
                // saying they have it, not a redraw and not a route
                owedPhrase = null
                name()
            }
            heading("Public key material")
            expandableMaterial(
                material ?: "the kernel did not come up in time; the material will show on a later start",
            )
        } else {
            // AUTHOR COPY [author, 2026-12-02]
            title(if (id.isNotEmpty()) "Your restored identity: $id" else "Your restored identity")
            // AUTHOR COPY [author, 2026-12-02]
            heading("Records")
            // AUTHOR COPY [author, 2026-12-02]
            para(
                "Your identity is now active on this device but your transaction history " +
                    "and other data must be recovered from other sources, such as a backup file.",
            )
            if (backupPicked) {
                // PRD-09: shown when returning from the system file picker
                // having selected a backup file [author, 2026-12-02]
                for (said in Disclosure.words(Disclosure.Topic.RESTORE)) {
                    para(said)
                }
                restoreSaid?.let { para(it) }
            }
            button("Open a backup file") { openBackup() }
            button("Continue") { name() }
            heading("Public key material")
            expandableMaterial(
                material ?: "the kernel did not come up in time; the material will show on a later start",
            )
        }
    }

    // ---- the archive, from a backup the person kept ---------------------

    /** Whether the user has returned from the file picker with a selected backup file. */
    private var backupPicked: Boolean = false

    /** What the import came to, across a redraw of [shown]. */
    private var restoreSaid: String? = null

    /** Whether this screen reached [shown] by restoring rather than creating. */
    private var restoredMaterial: String? = null

    private fun openBackup() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
        runCatching {
            @Suppress("DEPRECATION")
            startActivityForResult(intent, OPEN_BACKUP)
        }.onFailure {
            backupPicked = true
            restoreSaid = "This device offers no way to pick a file."
            shown(restoredMaterial, null)
        }
    }

    @Deprecated("the shell is on startActivityForResult throughout")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(request, result, data)
        if (request != OPEN_BACKUP) return
        val uri = data?.data ?: return
        backupPicked = true
        val blob = runCatching {
            contentResolver.openInputStream(uri)?.use { it.readBytes() }
        }.getOrNull()
        if (blob == null) {
            restoreSaid = "That file could not be read, so nothing was imported."
            shown(restoredMaterial, null)
            return
        }
        restoreSaid = "opening it…"
        shown(restoredMaterial, null)
        Thread({
            val out = Identities.restoreBackup(blob)
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                restoreSaid = out.fold(
                    // **PRD-07: what the scan discarded is said, not
                    // swallowed**, and the words are [Backup]'s so a test
                    // can hold them without a screen
                    { r -> Backup.imported(r.records, r.discarded) },
                    { e -> "That backup was not taken: ${e.message ?: "the kernel refused it"}" },
                )
                shown(restoredMaterial, null)
            }
        }, "fueros-restore-backup").start()
    }

    // ---- 1C step 1. restore --------------------------------------------

    private fun restore() {
        if (words.size != Identity.LIST) return
        setSecureWindow(false)
        backupPicked = false
        restoreSaid = null
        body.removeAllViews()
        title("Restore")
        // AUTHOR COPY [author, 2026-12-02]
        para("The 24 words, in order.")
        val typed = MultiAutoCompleteTextView(this).apply {
            hint = "word word word …"
            textSize = 16f
            typeface = Type.mono
            inputType = InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
                InputType.TYPE_TEXT_FLAG_MULTI_LINE
            threshold = 1
            setAdapter(ArrayAdapter(context, android.R.layout.simple_dropdown_item_1line, words))
            setTokenizer(SpaceTokenizer())
            minLines = 4
        }
        val said = TextView(this).apply {
            textSize = 13f
            setTextColor(Palette.now.muted)
            text = "0 / 24 words"
            setPadding(0, 8, 0, 8)
        }
        typed.addTextChangedListener(
            object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) {
                    val count = s?.toString()?.trim()?.takeIf { it.isNotEmpty() }
                        ?.split(Regex("\\s+"))?.size ?: 0
                    said.setTextColor(
                        when {
                            count == 24 -> Palette.now.accent
                            count > 24 -> Palette.now.warn
                            else -> Palette.now.muted
                        },
                    )
                    said.text = "$count / 24 words"
                }
            },
        )
        body.addView(typed)
        body.addView(said)
        val restoreBtn = Button(this).apply { text = "Restore" }
        restoreBtn.setOnClickListener {
            val given = typed.text.toString().split(Regex("\\s+"))
            when (val read = Identity.entropy(given, words)) {
                is Identity.Read.Refused -> {
                    said.setTextColor(Palette.now.warn)
                    said.text = read.why
                }
                is Identity.Read.Entropy -> {
                    val seeds = Identity.seeds(read.bytes)
                    read.bytes.fill(0)
                    if (!Identities.createIdentity(this, seeds)) {
                        said.setTextColor(Palette.now.warn)
                        said.text = "This device's own storage refused the seeds; nothing was restored."
                    } else {
                        seeds.fill(0)
                        restoreBtn.isEnabled = false
                        said.setTextColor(Palette.now.warn)
                        said.text = "bringing the kernel up on it…"
                        Thread({
                            val material = waitForMaterial()
                            runOnUiThread { if (!isFinishing) shown(material, null) }
                        }, "fueros-first-run").start()
                    }
                }
            }
        }
        body.addView(restoreBtn)
        button("Back") { choice() }
    }

    /** Words are separated by whitespace; the platform offers only commas. */
    private class SpaceTokenizer : MultiAutoCompleteTextView.Tokenizer {
        override fun findTokenStart(text: CharSequence, cursor: Int): Int {
            var i = cursor
            while (i > 0 && !text[i - 1].isWhitespace()) i--
            return i
        }

        override fun findTokenEnd(text: CharSequence, cursor: Int): Int {
            var i = cursor
            while (i < text.length && !text[i].isWhitespace()) i++
            return i
        }

        override fun terminateToken(text: CharSequence): CharSequence =
            if (text.isNotEmpty() && text[text.length - 1].isWhitespace()) text else "$text "
    }

    // ---- 1D. the name --------------------------------------------------

    /**
     * **A default name, required** [author, 2026-10-29]. The kernel keeps
     * it and publishes it per subnet (`light-client-requirements.md`
     * §4.4) wherever the person has set nothing else. Pre-filled with any
     * restored default alias when arriving from a backup restore
     * [author, 2026-12-02].
     */
    private fun name() {
        setSecureWindow(false)
        body.removeAllViews()
        title("Your name")
        val id = idHash()
        if (id.isNotEmpty()) {
            // AUTHOR COPY [author, 2026-12-02]
            para("Your FuerosNet Identity: $id")
        }
        // AUTHOR COPY [author, 2026-12-02]
        heading("Choose a display name")
        // AUTHOR COPY [author, 2026-12-02]
        para("This can be changed later in User Options.")
        val existingAlias = Gateway.defaultAlias(Identities.focused())
        val field = EditText(this).apply {
            hint = "a name"
            textSize = 18f
            setSingleLine()
            if (!existingAlias.isNullOrBlank()) {
                setText(existingAlias)
                setSelection(existingAlias.length)
            }
        }
        val said = TextView(this).apply {
            textSize = 13f
            setTextColor(Palette.now.warn)
            setPadding(0, 8, 0, 8)
        }
        body.addView(field)
        body.addView(said)
        button("Continue") {
            val typed = field.text.toString().trim()
            Identity.aliasRefusal(typed)?.let { said.text = it; return@button }
            said.text = "keeping it…"
            Thread({
                val why = Gateway.setDefaultAlias(typed)
                runOnUiThread {
                    if (isFinishing) return@runOnUiThread
                    if (why != null) {
                        said.text = why
                    } else {
                        startActivity(Intent(this, ShellActivity::class.java))
                        finish()
                    }
                }
            }, "fueros-alias").start()
        }
    }

    // ---- view helpers --------------------------------------------------

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun title(t: String) = body.addView(
        TextView(this).apply {
            text = t
            textSize = 26f
            typeface = Type.bold
            setPadding(0, 0, 0, 16)
        },
    )

    private fun heading(t: String) = body.addView(
        TextView(this).apply {
            text = t
            textSize = 16f
            typeface = Type.bold
            setPadding(0, 28, 0, 6)
        },
    )

    private fun para(t: String) = body.addView(
        TextView(this).apply {
            text = t
            textSize = 15f
            setTextColor(Palette.now.sub)
            setPadding(0, 6, 0, 10)
        },
    )

    private fun mono(t: String) = body.addView(
        TextView(this).apply {
            text = t
            textSize = 13f
            typeface = Type.mono
            setTextIsSelectable(true)
            setPadding(0, 6, 0, 10)
        },
    )

    /**
     * **Expandable public key material box** [author, 2026-12-02]: displays
     * the first few lines followed by an ellipsis (`…`), expanding to the
     * full raw key when tapped (and collapsing on re-tap). Holds the entire
     * string in its `TextView` so accessibility / bench capture still reads
     * the complete material while collapsed.
     */
    private fun expandableMaterial(material: String) {
        val c = Palette.now
        var expanded = false
        val keyView = TextView(this).apply {
            text = material
            textSize = 12f
            typeface = Type.mono
            setTextColor(c.ink)
            maxLines = 4
            ellipsize = TextUtils.TruncateAt.END
        }
        val hintView = TextView(this).apply {
            text = "Tap to show full key"
            textSize = 11f
            setTextColor(c.muted)
            setPadding(0, dp(6), 0, 0)
        }
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), dp(10), dp(12), dp(10))
            background = GradientDrawable().apply {
                cornerRadius = dp(8).toFloat()
                setColor(c.sunken)
                setStroke(dp(1), c.rule)
            }
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(0, dp(4), 0, dp(12)) }
            isClickable = true
            isFocusable = true
            addView(keyView)
            addView(hintView)
            setOnClickListener {
                expanded = !expanded
                if (expanded) {
                    keyView.maxLines = Int.MAX_VALUE
                    keyView.ellipsize = null
                    keyView.setTextIsSelectable(true)
                    hintView.text = "Tap to collapse"
                } else {
                    keyView.setTextIsSelectable(false)
                    keyView.maxLines = 4
                    keyView.ellipsize = TextUtils.TruncateAt.END
                    hintView.text = "Tap to show full key"
                }
            }
        }
        body.addView(box)
    }

    private fun button(label: String, onClick: () -> Unit) = body.addView(
        Button(this).apply {
            text = label
            setOnClickListener { onClick() }
        },
    )
}
