package com.comptus.fueros

import android.app.Activity
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.text.method.LinkMovementMethod
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import uniffi.rhtn_shell.LinkPreview
import uniffi.rhtn_shell.Reaction
import uniffi.rhtn_shell.RichBody
import uniffi.rhtn_shell.richDecodeBody
import uniffi.rhtn_shell.richEncodeBody
import uniffi.rhtn_shell.richExtractResourceLinks
import uniffi.rhtn_shell.richExtractWebUrls

/**
 * **One thread of a subnet's board, or a thread being begun**
 * (`light-client-requirements.md` §4.5) [author, 2026-10-27: a thread
 * takes the whole screen].
 *
 * Supports Unicode & node-hosted custom WebP emoji/stickers, post
 * reactions, sender-attached link previews (text-only to stay inside
 * `BOARD_TEXT_BYTES`, zero recipient fetches), and inline resource-hosted
 * media via `fueros://resource` links (§11).
 */
class BoardActivity : Activity() {

    private lateinit var by: String
    private lateinit var subnet: String

    /** The thread shown, or null while one is being begun. */
    private var thread: String? = null

    private lateinit var posts: LinearLayout
    private lateinit var scroll: ScrollView
    private lateinit var heading: TextView
    private lateinit var travels: TextView

    /** Sender-side link preview state (text-only on boards, never auto-fetched by readers). */
    private var pendingPreview: LinkPreview? = null
    private var previewFetchingUrl: String? = null
    private var dismissedUrl: String? = null

    private var up = Chrome.DEFAULT_REACH
    private var down = Chrome.DEFAULT_REACH

    private val watcher = Model.Watcher { nouns ->
        if (uniffi.rhtn_model.Noun.BOARD in nouns) redraw()
    }

    private val colours: Map<String, Int> by lazy { Identities.identityColours(this) }

    private fun subnetNodeHex(): String? = Model.servingNodes[by to subnet]

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val (b, s) = Pair(intent.getStringExtra("by"), intent.getStringExtra("subnet"))
        if (b == null || s == null) {
            Diag.warn("board.opened", "why" to "no row named the identity and the subnet")
            finish()
            return
        }
        by = b
        subnet = s
        thread = intent.getStringExtra("thread")
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(Screen.gutter(context), 24, Screen.gutter(context), 16)
        }
        heading = TextView(this).apply {
            textSize = 22f
            typeface = Type.bold
            maxLines = 2
            setPadding(0, 0, 0, px(8))
        }
        root.addView(heading)
        if (thread == null) begin(root) else continueThread(root)
        Screen.insetting(root)
        setContentView(root)
    }

    private fun insertAtCursor(field: EditText, token: String) {
        val start = field.selectionStart.coerceAtLeast(0)
        val end = field.selectionEnd.coerceAtLeast(0)
        field.text.replace(minOf(start, end), maxOf(start, end), token)
    }

    /** Sender-side text-only link preview strip (fits cleanly inside 8 KiB BOARD_TEXT_BYTES). */
    private fun refreshPreviewStrip(previewHost: LinearLayout, field: EditText, input: String) {
        previewHost.removeAllViews()
        val c = Palette.now
        val attached = pendingPreview
        if (attached != null) {
            previewHost.visibility = View.VISIBLE
            val bar = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, px(4), 0, px(4))
            }
            val card = RichMedia.previewCard(this, attached).apply {
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            val clear = Button(this).apply {
                this.text = "×"
                contentDescription = "Remove link preview"
                minWidth = 0
                minimumWidth = 0
                setOnClickListener {
                    dismissedUrl = attached.url
                    pendingPreview = null
                    refreshPreviewStrip(previewHost, field, field.text.toString())
                }
            }
            bar.addView(card)
            bar.addView(clear)
            previewHost.addView(bar)
            return
        }
        val firstUrl = richExtractWebUrls(input).firstOrNull()
        if (firstUrl == null || firstUrl == dismissedUrl) {
            previewHost.visibility = View.GONE
            return
        }
        previewHost.visibility = View.VISIBLE
        val host = runCatching { Uri.parse(firstUrl).host }.getOrNull() ?: firstUrl
        val strip = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(px(8), px(4), px(8), px(4))
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(px(1), c.rule)
                cornerRadius = px(8).toFloat()
            }
        }
        strip.addView(
            TextView(this).apply {
                this.text = if (previewFetchingUrl == firstUrl) {
                    "Fetching preview for $host…"
                } else {
                    "Attach link preview for $host?"
                }
                textSize = 12f
                setTextColor(c.sub)
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                maxLines = 1
            },
        )
        if (previewFetchingUrl != firstUrl) {
            strip.addView(
                Button(this).apply {
                    this.text = "Attach"
                    textSize = 12f
                    minWidth = 0
                    minimumWidth = 0
                    setOnClickListener {
                        previewFetchingUrl = firstUrl
                        refreshPreviewStrip(previewHost, field, field.text.toString())
                        RichMedia.fetchSenderPreview(firstUrl, includeThumb = false) { result ->
                            runOnUiThread {
                                previewFetchingUrl = null
                                if (result != null) {
                                    pendingPreview = result
                                } else {
                                    Toast.makeText(
                                        this@BoardActivity,
                                        "Could not read link metadata.",
                                        Toast.LENGTH_SHORT,
                                    ).show()
                                }
                                refreshPreviewStrip(previewHost, field, field.text.toString())
                            }
                        }
                    }
                },
            )
            strip.addView(
                Button(this).apply {
                    this.text = "×"
                    contentDescription = "Dismiss link preview prompt"
                    minWidth = 0
                    minimumWidth = 0
                    setOnClickListener {
                        dismissedUrl = firstUrl
                        refreshPreviewStrip(previewHost, field, field.text.toString())
                    }
                },
            )
        }
        previewHost.addView(strip)
    }

    /** A thread being begun: a title, the words, rich attachments, and how far it travels. */
    private fun begin(root: LinearLayout) {
        heading.text = "New thread"
        val title = EditText(this).apply {
            hint = "Title"
            maxLines = 1
            filters = arrayOf(android.text.InputFilter.LengthFilter(128))
        }
        val previewHost = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        val words = EditText(this).apply {
            hint = "What you want to say"
            minLines = 4
            gravity = Gravity.TOP
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
            addTextChangedListener(
                object : TextWatcher {
                    override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                    override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                    override fun afterTextChanged(s: Editable?) {
                        refreshPreviewStrip(previewHost, this@apply, s?.toString().orEmpty())
                    }
                },
            )
        }
        val richTools = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(
                Button(this@BoardActivity).apply {
                    text = "☺ Emoji"
                    textSize = 13f
                    setOnClickListener {
                        RichMedia.showEmojiPicker(
                            activity = this@BoardActivity,
                            by = by,
                            nodeHex = subnetNodeHex(),
                            allowStickerSend = false,
                            onPickEmoji = { tok -> insertAtCursor(words, tok) },
                            onPickSticker = { st ->
                                val tok = if (st.node.isNotEmpty()) ":${st.name}@${st.node}:" else ":${st.name}:"
                                insertAtCursor(words, tok)
                            },
                        )
                    }
                },
            )
            addView(
                Button(this@BoardActivity).apply {
                    text = "+ Resource media"
                    textSize = 13f
                    setOnClickListener {
                        RichMedia.showResourceLinkPicker(this@BoardActivity, by, subnet) { link ->
                            val cur = words.text.toString()
                            val prefix = if (cur.isNotEmpty() && !cur.endsWith(" ") && !cur.endsWith("\n")) "\n" else ""
                            insertAtCursor(words, prefix + link)
                        }
                    }
                },
            )
        }
        val says = TextView(this).apply {
            textSize = 14f
            setTextColor(Palette.now.sub)
            setPadding(0, px(8), 0, px(8))
        }
        val figures = mutableListOf<() -> Unit>()
        fun say() {
            figures.forEach { it() }
            says.text = "Posted as ${Chrome.reach(up, down)}: it reaches $up ${levels(up)} above " +
                "you, with each one's direct subordinates, and $down ${levels(down)} below you."
        }
        fun stepRow(label: String, read: () -> Int, move: (Int) -> Unit) = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            val figure = TextView(this@BoardActivity).apply {
                textSize = 18f
                typeface = Type.mono
                gravity = Gravity.CENTER
                minWidth = px(48)
            }
            figures += { figure.text = read().toString() }
            addView(
                TextView(this@BoardActivity).apply {
                    text = label
                    textSize = 16f
                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                },
            )
            addView(
                Button(this@BoardActivity).apply {
                    text = "−"
                    contentDescription = "$label, one fewer"
                    setOnClickListener {
                        move(-1)
                        say()
                    }
                },
            )
            addView(figure)
            addView(
                Button(this@BoardActivity).apply {
                    text = "+"
                    contentDescription = "$label, one more"
                    setOnClickListener {
                        move(1)
                        say()
                    }
                },
            )
        }
        val steps = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(stepRow("Levels up", { up }) { up = Chrome.step(up, it) })
            addView(stepRow("Levels down", { down }) { down = Chrome.step(down, it) })
        }
        val post = Button(this).apply { text = "Post" }
        post.setOnClickListener {
            val (t, w) = Pair(title.text.toString(), words.text.toString())
            if (t.isBlank() || w.isBlank()) {
                Toast.makeText(this, "A title and something to say, both.", Toast.LENGTH_SHORT).show()
                return@setOnClickListener
            }
            val wire = richEncodeBody(
                RichBody(text = w, preview = pendingPreview, fileOffer = null, react = null, sticker = null),
            )
            post.isEnabled = false
            Thread({
                val why = Gateway.boardPost(by, subnet, up, down, t, wire)
                runOnUiThread {
                    if (why == null) {
                        finish()
                    } else {
                        post.isEnabled = true
                        Toast.makeText(this, "Not posted: $why", Toast.LENGTH_LONG).show()
                    }
                }
            }, "fueros-board-post").start()
        }
        say()
        root.addView(title)
        root.addView(words)
        root.addView(previewHost)
        root.addView(richTools)
        root.addView(steps)
        root.addView(says)
        root.addView(post)
    }

    /** A thread shown: its posts stacked up from the box. */
    private fun continueThread(root: LinearLayout) {
        posts = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.BOTTOM
        }
        scroll = ScrollView(this).apply {
            isFillViewport = true
            addView(posts, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.MATCH_PARENT))
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        }
        travels = TextView(this).apply {
            textSize = 12f
            setTextColor(Palette.now.sub)
        }
        val previewHost = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        val box = EditText(this).apply {
            hint = "reply"
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            addTextChangedListener(
                object : TextWatcher {
                    override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                    override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                    override fun afterTextChanged(s: Editable?) {
                        refreshPreviewStrip(previewHost, this@apply, s?.toString().orEmpty())
                    }
                },
            )
        }
        val attachBtn = Button(this).apply {
            text = "+"
            contentDescription = "Link a Fueros resource or media asset"
            minWidth = 0
            minimumWidth = 0
            setPadding(px(10), px(6), px(10), px(6))
            setOnClickListener {
                RichMedia.showResourceLinkPicker(this@BoardActivity, by, subnet) { link ->
                    val cur = box.text.toString()
                    val prefix = if (cur.isNotEmpty() && !cur.endsWith(" ") && !cur.endsWith("\n")) " " else ""
                    insertAtCursor(box, prefix + link)
                }
            }
        }
        val emojiBtn = Button(this).apply {
            text = "☺"
            contentDescription = "Emoji and node stickers"
            minWidth = 0
            minimumWidth = 0
            setPadding(px(10), px(6), px(10), px(6))
            setOnClickListener {
                val t = thread ?: return@setOnClickListener
                RichMedia.showEmojiPicker(
                    activity = this@BoardActivity,
                    by = by,
                    nodeHex = subnetNodeHex(),
                    allowStickerSend = true,
                    onPickEmoji = { tok -> insertAtCursor(box, tok) },
                    onPickSticker = { st ->
                        val wire = richEncodeBody(
                            RichBody(text = "", preview = null, fileOffer = null, react = null, sticker = st),
                        )
                        submitBoardReply(t, wire, restoreText = null, restoreBox = null)
                    },
                )
            }
        }
        val send = Button(this).apply { text = "Reply" }
        send.setOnClickListener {
            val text = box.text.toString()
            val preview = pendingPreview
            val t = thread
            if ((text.isBlank() && preview == null) || t == null) return@setOnClickListener
            box.setText("")
            pendingPreview = null
            dismissedUrl = null
            refreshPreviewStrip(previewHost, box, "")
            val wire = richEncodeBody(
                RichBody(text = text, preview = preview, fileOffer = null, react = null, sticker = null),
            )
            submitBoardReply(t, wire, restoreText = text, restoreBox = box)
        }
        root.addView(scroll)
        root.addView(travels)
        root.addView(previewHost)
        root.addView(
            LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                addView(attachBtn)
                addView(emojiBtn)
                addView(box)
                addView(send)
            },
        )
    }

    private fun submitBoardReply(t: String, wire: String, restoreText: String?, restoreBox: EditText?) {
        Thread({
            val why = Gateway.boardReply(by, subnet, t, wire)
            if (why != null) {
                runOnUiThread {
                    if (restoreText != null && restoreBox != null) restoreBox.setText(restoreText)
                    Toast.makeText(this, "Not posted: $why", Toast.LENGTH_LONG).show()
                }
            }
        }, "fueros-board-reply").start()
    }

    private fun sendBoardReaction(targetPostHex: String, emoji: String, turnOn: Boolean) {
        val t = thread ?: return
        val wire = richEncodeBody(
            RichBody(text = "", preview = null, fileOffer = null, react = Reaction(targetPostHex, emoji, turnOn), sticker = null),
        )
        submitBoardReply(t, wire, restoreText = null, restoreBox = null)
    }

    override fun onStart() {
        super.onStart()
        if (thread != null) {
            Model.watch(watcher)
            redraw()
        }
    }

    override fun onStop() {
        if (thread != null) Model.unwatch(watcher)
        super.onStop()
    }

    /** Read the thread off the drawing thread, mark it shown, and draw it. */
    private fun redraw() {
        val t = thread ?: return
        Thread({
            val held = Gateway.boardThread(by, subnet, t)
            if (held.any { !it.read }) Gateway.boardRead(by, subnet, t)
            val title = Model.boards[Chrome.boardKey(by, subnet)].orEmpty()
                .firstOrNull { it.id.hex() == t }?.title
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                draw(title, held)
            }
        }, "fueros-board").start()
    }

    private fun draw(title: String?, held: List<uniffi.rhtn_model.BoardPost>) {
        heading.text = title ?: "Thread started outside your reach"
        posts.removeAllViews()
        if (held.isEmpty()) {
            posts.addView(
                TextView(this).apply {
                    text = "Nothing of this thread is held."
                    textSize = 14f
                    setTextColor(Palette.now.sub)
                },
            )
        }

        // Fold reaction-only posts out of the bubble stream and into target reaction maps.
        val decoded = held.map { it to richDecodeBody(it.text) }
        val reactEvents = ArrayList<RichMedia.ReactionEvent>()
        val visible = ArrayList<Pair<uniffi.rhtn_model.BoardPost, RichBody>>()
        for ((p, body) in decoded) {
            val r = body.react
            if (r != null && body.text.isEmpty() && body.sticker == null) {
                reactEvents += RichMedia.ReactionEvent(
                    target = r.target,
                    emoji = r.emoji,
                    on = r.on,
                    actor = p.writer.hex(),
                    mine = p.mine,
                )
            } else {
                visible += p to body
            }
        }
        val reactions = RichMedia.aggregateReactions(reactEvents)

        val now = System.currentTimeMillis() / 1000
        for ((p, body) in visible) {
            val targetId = p.hash.hex()
            posts.addView(bubble(p, body, targetId, reactions[targetId].orEmpty(), now))
        }
        travels.text = held.firstOrNull()
            ?.let { "It travels as the thread does: ${Chrome.reach(it.up.toInt(), it.down.toInt())}" }
            ?: ""
        scroll.post { scroll.fullScroll(ScrollView.FOCUS_DOWN) }
    }

    /** One post: this person's to the right, anyone else's to the left. */
    private fun bubble(
        p: uniffi.rhtn_model.BoardPost,
        body: RichBody,
        targetId: String,
        chips: List<RichMedia.ReactionChip>,
        now: Long,
    ): View {
        val c = Palette.now
        val key = p.writer.hex()
        val who = Chrome.writer(Model.aliases[key], p.alias, key)
        val myColor = Identities.colourOf(colours, by)
        val nodeHex = subnetNodeHex()
        val onRefresh = { runOnUiThread { if (!isFinishing) redraw() } }

        val inner = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(px(12), px(8), px(12), px(8))
            background = GradientDrawable().apply {
                cornerRadius = px(14).toFloat()
                if (p.mine) {
                    setColor(c.control)
                    setStroke(px(2), myColor)
                } else {
                    setColor(Palette.mix(Chrome.personColour(null, key).second, c.ground, Chrome.BUBBLE_SHARE))
                }
            }
            isLongClickable = true
            setOnLongClickListener {
                RichMedia.showQuickReact(this@BoardActivity, by, nodeHex) { emoji ->
                    val alreadyMine = chips.any { it.emoji == emoji && it.byMe }
                    sendBoardReaction(targetId, emoji, !alreadyMine)
                }
                true
            }
            addView(
                TextView(this@BoardActivity).apply {
                    text = "$who · ${Chrome.reach(p.up.toInt(), p.down.toInt())} · " +
                        Chrome.ago(now, p.writtenAt.toLong())
                    textSize = 12f
                    typeface = Type.bold
                    setTextColor(c.muted)
                },
            )

            // 1. Standalone node WebP sticker
            body.sticker?.let { st ->
                val bmp = RichMedia.customEmojiBitmap(
                    this@BoardActivity,
                    by,
                    st.node.ifBlank { nodeHex },
                    st.name,
                    onRefresh,
                )
                if (bmp != null) {
                    addView(
                        ImageView(this@BoardActivity).apply {
                            setImageBitmap(bmp)
                            scaleType = ImageView.ScaleType.FIT_CENTER
                            layoutParams = LinearLayout.LayoutParams(px(112), px(112))
                        },
                    )
                } else {
                    addView(
                        TextView(this@BoardActivity).apply {
                            text = ":${st.name}:"
                            textSize = 16f
                            setTextColor(c.ink)
                        },
                    )
                }
            }

            // 2. Prose with inline custom WebP emoji & clickable links
            if (body.text.isNotEmpty()) {
                addView(
                    TextView(this@BoardActivity).apply {
                        textSize = 16f
                        setTextColor(c.ink)
                        text = RichMedia.formatProse(
                            activity = this@BoardActivity,
                            by = by,
                            defaultNodeHex = nodeHex,
                            text = body.text,
                            textSizePx = textSize.toInt(),
                            onEmojiLoaded = onRefresh,
                        )
                        movementMethod = LinkMovementMethod.getInstance()
                    },
                )
            }

            // 3. Sender-attached OpenGraph link preview (text-only, zero recipient fetch)
            body.preview?.let { pv ->
                addView(RichMedia.previewCard(this@BoardActivity, pv))
            }

            // 4. Fueros resource links & inline resource-hosted board media (§11)
            for (link in richExtractResourceLinks(body.text)) {
                addView(
                    RichMedia.resourceCard(
                        activity = this@BoardActivity,
                        by = by,
                        link = link,
                        autoLoadImage = true,
                        onImageUpdated = onRefresh,
                    ),
                )
            }
        }

        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = if (p.mine) Gravity.END else Gravity.START
            addView(inner, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            if (chips.isNotEmpty()) {
                addView(
                    RichMedia.reactionBar(
                        activity = this@BoardActivity,
                        by = by,
                        defaultNodeHex = nodeHex,
                        chips = chips,
                        myColor = myColor,
                        onEmojiLoaded = onRefresh,
                    ) { emoji, currentlyMine ->
                        sendBoardReaction(targetId, emoji, !currentlyMine)
                    },
                )
            }
        }

        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = if (p.mine) Gravity.END else Gravity.START
            setPadding(if (p.mine) px(48) else 0, px(4), if (p.mine) 0 else px(48), px(4))
            addView(column, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        }
    }

    private fun levels(n: Int): String = if (n == 1) "level" else "levels"

    private fun px(v: Int): Int = (v * resources.displayMetrics.density).toInt()
}
