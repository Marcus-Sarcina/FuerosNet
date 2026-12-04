package com.comptus.fueros

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.BitmapFactory
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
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
import uniffi.rhtn_shell.FileOffer
import uniffi.rhtn_shell.LinkPreview
import uniffi.rhtn_shell.Reaction
import uniffi.rhtn_shell.RichBody
import uniffi.rhtn_shell.richDecodeBody
import uniffi.rhtn_shell.richEncodeBody
import uniffi.rhtn_shell.richExtractResourceLinks
import uniffi.rhtn_shell.richExtractWebUrls
import uniffi.rhtn_shell.richFormatSize
import uniffi.rhtn_shell.richIsInlineImage
import java.io.File
import java.security.MessageDigest
import java.util.UUID

/**
 * A conversation (C2): the thread with one peer, and a box to send from.
 *
 * Each message shows **its real sender** — never a hint styled as an
 * authenticated identity — and an outgoing one shows how far it got:
 * *sending*, *sent* (accepted for carriage, never *delivered* or *read*:
 * the protocol carries no receipt), or *unsent* with the refusal's reason.
 * A submission is never dressed up as a delivery.
 *
 * Supports Unicode & node-hosted custom WebP emoji/stickers, message
 * reactions, sender-attached link previews (zero recipient fetches),
 * `fueros://resource` asset links, and direct P2P QUIC file transfers.
 */
class ConversationActivity : Activity() {

    private lateinit var messages: LinearLayout
    private lateinit var scroll: ScrollView
    /** The box and its buttons: not offered on an unverified or blocked thread. */
    private lateinit var compose: LinearLayout
    /** Sender-side link preview strip above the compose bar. */
    private lateinit var previewHost: LinearLayout
    private lateinit var box: EditText
    /** Who this is with, redrawn with the thread: their colour may change under it. */
    private lateinit var heading: LinearLayout
    private var peerKey: String? = null

    /** The identity this conversation belongs to. */
    private var by: String? = null

    /** Sender-attached link preview pending on the next outgoing message. */
    private var pendingPreview: LinkPreview? = null
    private var previewFetchingUrl: String? = null
    private var dismissedUrl: String? = null

    /** Downloaded P2P file held across ACTION_CREATE_DOCUMENT export. */
    private var savingFile: File? = null

    private companion object {
        const val PICK_FILE = 41
        const val SAVE_FILE = 42
        const val MAX_DIRECT_FILE_BYTES = 256L * 1024L * 1024L
    }

    private val sink = object : Front.Ui {
        override fun render() = runOnUiThread { redraw() }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        peerKey = intent.getStringExtra("peer")
        by = intent.getStringExtra("by")
        if (peerKey == null || by == null) {
            Diag.warn("conversation.opened", "why" to "no row named the identity and the party")
            finish()
            return
        }

        heading = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        messages = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.BOTTOM
        }
        scroll = ScrollView(this).apply {
            isFillViewport = true
            addView(messages, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.MATCH_PARENT))
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        }
        previewHost = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        box = EditText(this).apply {
            hint = "message"
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            addTextChangedListener(
                object : TextWatcher {
                    override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                    override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                    override fun afterTextChanged(s: Editable?) {
                        refreshPreviewStrip(s?.toString().orEmpty())
                    }
                },
            )
        }
        val attachBtn = Button(this).apply {
            text = "+"
            contentDescription = "Attach file or Fueros resource link"
            minWidth = 0
            minimumWidth = 0
            setPadding(px(10), px(6), px(10), px(6))
            setOnClickListener { openAttachMenu() }
        }
        val emojiBtn = Button(this).apply {
            text = "☺"
            contentDescription = "Emoji and node stickers"
            minWidth = 0
            minimumWidth = 0
            setPadding(px(10), px(6), px(10), px(6))
            setOnClickListener {
                val holder = by ?: return@setOnClickListener
                val to = peerKey ?: return@setOnClickListener
                RichMedia.showEmojiPicker(
                    activity = this@ConversationActivity,
                    by = holder,
                    nodeHex = defaultNodeHex(),
                    allowStickerSend = true,
                    onPickEmoji = { token -> insertAtCursor(token) },
                    onPickSticker = { st ->
                        val wire = richEncodeBody(
                            RichBody(text = "", preview = null, fileOffer = null, react = null, sticker = st),
                        )
                        Attachments.send(holder, to, wire)
                    },
                )
            }
        }
        val send = Button(this).apply { text = "Send" }
        send.setOnClickListener {
            val text = box.text.toString()
            val preview = pendingPreview
            if (text.isEmpty() && preview == null) return@setOnClickListener
            val to = peerKey
            if (to == null) {
                box.setText("")
                return@setOnClickListener
            }
            box.setText("")
            pendingPreview = null
            dismissedUrl = null
            refreshPreviewStrip("")
            val holder = by ?: return@setOnClickListener
            val wire = richEncodeBody(
                RichBody(text = text, preview = preview, fileOffer = null, react = null, sticker = null),
            )
            Attachments.send(holder, to, wire)
        }
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(attachBtn)
            addView(emojiBtn)
            addView(box)
            addView(send)
        }
        compose = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(previewHost)
            addView(row)
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(Screen.gutter(context), 24, Screen.gutter(context), 16)
            addView(heading)
            addView(scroll)
            addView(compose)
        }
        Screen.insetting(root)
        setContentView(root)
    }

    private fun defaultNodeHex(): String? {
        val holder = by ?: return null
        return Model.servingNodes.entries.firstOrNull { it.key.first == holder }?.value
    }

    private fun insertAtCursor(token: String) {
        val start = box.selectionStart.coerceAtLeast(0)
        val end = box.selectionEnd.coerceAtLeast(0)
        box.text.replace(minOf(start, end), maxOf(start, end), token)
    }

    private fun openAttachMenu() {
        val holder = by ?: return
        val choices = arrayOf("Send file (direct P2P)", "Link a Fueros resource")
        AlertDialog.Builder(this)
            .setTitle("Attach")
            .setItems(choices) { _, which ->
                when (which) {
                    0 -> {
                        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
                            .addCategory(Intent.CATEGORY_OPENABLE)
                            .setType("*/*")
                        runCatching {
                            @Suppress("DEPRECATION")
                            startActivityForResult(intent, PICK_FILE)
                        }.onFailure {
                            Toast.makeText(this, "This device offers no file picker.", Toast.LENGTH_SHORT).show()
                        }
                    }
                    1 -> RichMedia.showResourceLinkPicker(this, holder, null) { link ->
                        val cur = box.text.toString()
                        val prefix = if (cur.isNotEmpty() && !cur.endsWith(" ") && !cur.endsWith("\n")) " " else ""
                        insertAtCursor(prefix + link)
                    }
                }
            }
            .show()
    }

    /** Sender-side link preview strip: fetches OpenGraph metadata only when the sender asks. */
    private fun refreshPreviewStrip(input: String) {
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
                    refreshPreviewStrip(box.text.toString())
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
        val label = TextView(this).apply {
            this.text = if (previewFetchingUrl == firstUrl) {
                "Fetching preview for $host…"
            } else {
                "Attach link preview for $host?"
            }
            textSize = 12f
            setTextColor(c.sub)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            maxLines = 1
        }
        strip.addView(label)
        if (previewFetchingUrl != firstUrl) {
            strip.addView(
                Button(this).apply {
                    this.text = "Attach"
                    textSize = 12f
                    minWidth = 0
                    minimumWidth = 0
                    setOnClickListener {
                        previewFetchingUrl = firstUrl
                        refreshPreviewStrip(box.text.toString())
                        RichMedia.fetchSenderPreview(firstUrl, includeThumb = true) { result ->
                            runOnUiThread {
                                previewFetchingUrl = null
                                if (result != null) {
                                    pendingPreview = result
                                } else {
                                    Toast.makeText(
                                        this@ConversationActivity,
                                        "Could not read link metadata.",
                                        Toast.LENGTH_SHORT,
                                    ).show()
                                }
                                refreshPreviewStrip(box.text.toString())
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
                        refreshPreviewStrip(box.text.toString())
                    }
                },
            )
        }
        previewHost.addView(strip)
    }

    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data
        if (requestCode == PICK_FILE && resultCode == RESULT_OK && uri != null) {
            val holder = by ?: return
            val to = peerKey ?: return
            prepareAndOfferFile(holder, to, uri)
            return
        }
        if (requestCode == SAVE_FILE) {
            val src = savingFile
            savingFile = null
            if (resultCode != RESULT_OK || uri == null || src == null || !src.isFile) return
            Thread({
                val ok = runCatching {
                    contentResolver.openOutputStream(uri)?.use { out ->
                        src.inputStream().use { it.copyTo(out) }
                    }
                }.isSuccess
                runOnUiThread {
                    Toast.makeText(
                        this,
                        if (ok) "Saved to device." else "Could not write file.",
                        Toast.LENGTH_SHORT,
                    ).show()
                }
            }, "fueros-file-export").start()
        }
    }

    private fun prepareAndOfferFile(holder: String, to: String, uri: Uri) {
        Toast.makeText(this, "Preparing file offer…", Toast.LENGTH_SHORT).show()
        Thread({
            try {
                val displayName = queryDisplayName(uri) ?: "attachment"
                val mime = contentResolver.getType(uri) ?: "application/octet-stream"
                val transferId = UUID.randomUUID().toString().replace("-", "").take(24)
                val safeName = displayName.replace(Regex("""[^A-Za-z0-9._ -]"""), "_").take(80).ifBlank { "file" }
                val dest = File(File(filesDir, "offers/$transferId"), safeName)
                dest.parentFile?.mkdirs()

                val digest = MessageDigest.getInstance("SHA-256")
                var total = 0L
                val inp = contentResolver.openInputStream(uri)
                    ?: throw IllegalStateException("Could not open selected file")
                inp.use { stream ->
                    dest.outputStream().use { out ->
                        val buf = ByteArray(32 * 1024)
                        while (true) {
                            val n = stream.read(buf)
                            if (n <= 0) break
                            total += n
                            if (total > MAX_DIRECT_FILE_BYTES) {
                                dest.delete()
                                throw IllegalStateException("File exceeds 256 MB direct transfer limit")
                            }
                            digest.update(buf, 0, n)
                            out.write(buf, 0, n)
                        }
                    }
                }
                if (total == 0L) {
                    dest.delete()
                    throw IllegalStateException("Cannot send an empty file")
                }
                val sha256 = digest.digest().joinToString("") { "%02x".format(it) }
                val registered = Gateway.registerFileOffer(holder, to, transferId, dest.absolutePath)
                if (!registered) {
                    dest.delete()
                    throw IllegalStateException("Could not register direct file offer")
                }
                val offer = FileOffer(
                    id = transferId,
                    name = displayName,
                    size = total.toULong(),
                    mime = mime,
                    sha256 = sha256,
                )
                val wire = richEncodeBody(
                    RichBody(text = "", preview = null, fileOffer = offer, react = null, sticker = null),
                )
                runOnUiThread {
                    Attachments.send(holder, to, wire)
                }
            } catch (e: Exception) {
                runOnUiThread {
                    Toast.makeText(
                        this,
                        "Could not offer file: ${e.message ?: e}",
                        Toast.LENGTH_LONG,
                    ).show()
                }
            }
        }, "fueros-file-offer").start()
    }

    private fun queryDisplayName(uri: Uri): String? = runCatching {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0)?.takeIf { it.isNotBlank() } else null
        }
    }.getOrNull()

    private fun handleFileOfferTap(holder: String, peer: String, offer: FileOffer) {
        val state = RichMedia.transferState(this, offer)
        when (state) {
            is RichMedia.TransferState.Connecting -> return
            is RichMedia.TransferState.Ready -> showDownloadedFileDialog(offer, state.file)
            is RichMedia.TransferState.Idle, is RichMedia.TransferState.Failed -> {
                RichMedia.setTransferState(offer.id, RichMedia.TransferState.Connecting)
                redraw()
                val dest = RichMedia.downloadedFile(this, offer)
                Thread({
                    val result = Gateway.downloadDirectFile(
                        by = holder,
                        peerHex = peer,
                        transferId = offer.id,
                        saveTo = dest.absolutePath,
                        expectedSha256Hex = offer.sha256,
                    )
                    runOnUiThread {
                        if (result.isSuccess && dest.isFile) {
                            RichMedia.setTransferState(offer.id, RichMedia.TransferState.Ready(dest))
                        } else {
                            RichMedia.setTransferState(
                                offer.id,
                                RichMedia.TransferState.Failed(result.exceptionOrNull()?.message ?: "Direct transfer failed"),
                            )
                        }
                        if (!isFinishing) redraw()
                    }
                }, "fueros-file-download").start()
            }
        }
    }

    private fun showDownloadedFileDialog(offer: FileOffer, file: File) {
        val c = Palette.now
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(px(16), px(12), px(16), px(8))
        }
        if (richIsInlineImage(offer.mime)) {
            val bmp = runCatching { BitmapFactory.decodeFile(file.absolutePath) }.getOrNull()
            if (bmp != null) {
                content.addView(
                    ImageView(this).apply {
                        setImageBitmap(bmp)
                        adjustViewBounds = true
                        maxHeight = px(280)
                        scaleType = ImageView.ScaleType.FIT_CENTER
                        layoutParams = LinearLayout.LayoutParams(
                            LinearLayout.LayoutParams.MATCH_PARENT,
                            LinearLayout.LayoutParams.WRAP_CONTENT,
                        ).apply { setMargins(0, 0, 0, px(10)) }
                    },
                )
            }
        }
        content.addView(
            TextView(this).apply {
                text = "${offer.name}\n${richFormatSize(offer.size)} · ${offer.mime}\nVerified SHA-256 directly from sender."
                textSize = 13f
                setTextColor(c.sub)
            },
        )
        AlertDialog.Builder(this)
            .setTitle("Downloaded file")
            .setView(content)
            .setPositiveButton("Save to device") { _, _ ->
                savingFile = file
                val intent = Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(offer.mime.ifBlank { "application/octet-stream" })
                    .putExtra(Intent.EXTRA_TITLE, offer.name)
                runCatching {
                    @Suppress("DEPRECATION")
                    startActivityForResult(intent, SAVE_FILE)
                }.onFailure {
                    Toast.makeText(this, "This device offers nowhere to save it.", Toast.LENGTH_SHORT).show()
                }
            }
            .setNegativeButton("Close", null)
            .show()
    }

    override fun onStart() {
        super.onStart()
        colours = Identities.identityColours(this)
        Gateway.bind(sink)
        val (b, p) = Pair(by, peerKey)
        if (b != null && p != null) Thread { Gateway.front.open(b, p) }.start()
    }

    override fun onStop() {
        Gateway.unbind(sink)
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        val (b, p) = Pair(by, peerKey)
        if (b != null && p != null) Gateway.front.showing(b, p)
    }

    override fun onPause() {
        val (b, p) = Pair(by, peerKey)
        if (b != null && p != null) Gateway.front.hidden(b, p)
        super.onPause()
    }

    /** Who this is with: their orb, whose press-and-hold opens their options, and their name. */
    private fun header(): View {
        val (b, p) = Pair(by!!, peerKey!!)
        val t = Gateway.front.thread(b, p)
        val name = Gateway.aliasOfHeld(b, p) ?: t?.peerName ?: "${p.take(8)}…"
        val contact = Gateway.contactsHeld().firstOrNull { it.by == b && it.row.keyhash.hex() == p }?.row
        val orb = People.orb(this, b, p, name, contact, px(40))
        (orb.layoutParams as LinearLayout.LayoutParams).setMargins(0, 0, px(12), 0)
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, px(12))
            addView(orb)
            addView(
                TextView(this@ConversationActivity).apply {
                    text = name
                    textSize = 22f
                    typeface = Type.bold
                    maxLines = 1
                },
            )
        }
    }

    private fun px(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun redraw() {
        heading.removeAllViews()
        heading.addView(header())
        messages.removeAllViews()
        val (b, p) = Pair(by ?: return, peerKey ?: return)
        val t = Gateway.front.thread(b, p)
        val blocked = Gateway.front.person(b, p).blocked
        compose.visibility = if (t?.unverified == true || blocked) View.GONE else View.VISIBLE
        if (blocked) {
            messages.addView(
                TextView(this).apply {
                    text = "Blocked: what they send is dropped as it comes. Press and hold their orb to unblock."
                    textSize = 14f
                    setTextColor(Palette.now.sub)
                    setPadding(0, 0, 0, px(12))
                },
            )
        }
        if (t == null) {
            messages.addView(
                TextView(this).apply {
                    text = "Nobody to talk to yet. Meet someone first, " +
                        "and the conversation opens here."
                    textSize = 16f
                    setPadding(0, 24, 0, 0)
                },
            )
            return
        }
        if (t.more) {
            messages.addView(
                Button(this).apply {
                    text = "earlier messages"
                    setOnClickListener {
                        isEnabled = false
                        Thread { Gateway.front.earlier(t.by, t.peerKey) }.start()
                    }
                },
            )
        }

        // Fold reaction-only records out of the bubble stream and into target reaction maps.
        val decoded = t.messages.map { it to richDecodeBody(it.text) }
        val reactEvents = ArrayList<RichMedia.ReactionEvent>()
        val visible = ArrayList<Pair<Front.Message, RichBody>>()
        for ((m, body) in decoded) {
            val r = body.react
            if (r != null && body.text.isEmpty() && body.sticker == null && body.fileOffer == null) {
                reactEvents += RichMedia.ReactionEvent(
                    target = r.target,
                    emoji = r.emoji,
                    on = r.on,
                    actor = if (m.mine) b else p,
                    mine = m.mine,
                )
            } else {
                visible += m to body
            }
        }
        val reactions = RichMedia.aggregateReactions(reactEvents)

        val nowSec = System.currentTimeMillis() / 1000
        var lastDay = 0
        for ((m, body) in visible) {
            val day = Chrome.dayKey(m.atSec)
            if (day != 0 && day != lastDay) {
                messages.addView(dateDivider(Chrome.dateDividerLabel(m.atSec, nowSec)))
                lastDay = day
            }
            val targetKey = RichMedia.dmTargetKey(m.text)
            messages.addView(bubble(m, body, targetKey, reactions[targetKey].orEmpty(), blocked || t.unverified))
        }
        scroll.post { scroll.fullScroll(ScrollView.FOCUS_DOWN) }
    }

    private fun sendReaction(targetKey: String, emoji: String, turnOn: Boolean) {
        val holder = by ?: return
        val to = peerKey ?: return
        val wire = richEncodeBody(
            RichBody(text = "", preview = null, fileOffer = null, react = Reaction(targetKey, emoji, turnOn), sticker = null),
        )
        Attachments.send(holder, to, wire)
    }

    /** Centered scrollback date divider flanked by subtle hairlines [author, 2026-12-04]. */
    private fun dateDivider(label: String): View {
        val c = Palette.now
        fun rule(): View = View(this).apply {
            setBackgroundColor(c.rule)
            layoutParams = LinearLayout.LayoutParams(0, px(1), 1f)
        }
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, px(12), 0, px(8))
            addView(rule())
            addView(
                TextView(this@ConversationActivity).apply {
                    text = label
                    textSize = 12f
                    typeface = Type.bold
                    setTextColor(c.muted)
                    setPadding(px(10), 0, px(10), 0)
                },
            )
            addView(rule())
        }
    }

    /** One message: this person's to the right, the other party's to the left. */
    private fun bubble(
        m: Front.Message,
        body: RichBody,
        targetKey: String,
        chips: List<RichMedia.ReactionChip>,
        readOnly: Boolean,
    ): View {
        val (b, p) = Pair(by!!, peerKey!!)
        val c = Palette.now
        val myColor = Identities.colourOf(colours, b)
        val nodeHex = defaultNodeHex()
        val clock = Chrome.timeLabel(m.atSec)
        val onRefresh = { runOnUiThread { if (!isFinishing) redraw() } }

        val inner = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(px(12), px(8), px(12), px(8))
            background = GradientDrawable().apply {
                cornerRadius = px(14).toFloat()
                if (m.mine) {
                    setColor(c.control)
                    setStroke(px(2), myColor)
                } else {
                    setColor(Palette.mix(People.colour(b, p), c.ground, Chrome.BUBBLE_SHARE))
                }
            }
            if (!readOnly) {
                isLongClickable = true
                setOnLongClickListener {
                    RichMedia.showQuickReact(this@ConversationActivity, b, nodeHex) { emoji ->
                        val alreadyMine = chips.any { it.emoji == emoji && it.byMe }
                        sendReaction(targetKey, emoji, !alreadyMine)
                    }
                    true
                }
            }

            // 1. Standalone node WebP sticker
            body.sticker?.let { st ->
                val bmp = RichMedia.customEmojiBitmap(
                    this@ConversationActivity,
                    b,
                    st.node.ifBlank { nodeHex },
                    st.name,
                    onRefresh,
                )
                if (bmp != null) {
                    addView(
                        ImageView(this@ConversationActivity).apply {
                            setImageBitmap(bmp)
                            scaleType = ImageView.ScaleType.FIT_CENTER
                            layoutParams = LinearLayout.LayoutParams(px(112), px(112))
                        },
                    )
                } else {
                    addView(
                        TextView(this@ConversationActivity).apply {
                            text = ":${st.name}:"
                            textSize = 16f
                            setTextColor(c.ink)
                        },
                    )
                }
            }

            // 2. Prose with inline custom WebP emoji & clickable links
            if (body.text.isNotEmpty()) {
                val tv = TextView(this@ConversationActivity).apply {
                    textSize = 16f
                    setTextColor(c.ink)
                    text = RichMedia.formatProse(
                        activity = this@ConversationActivity,
                        by = b,
                        defaultNodeHex = nodeHex,
                        text = body.text,
                        textSizePx = textSize.toInt(),
                        onEmojiLoaded = onRefresh,
                    )
                    movementMethod = LinkMovementMethod.getInstance()
                }
                addView(tv)
            }

            // 3. Sender-attached OpenGraph link preview (zero recipient fetch)
            body.preview?.let { pv ->
                addView(RichMedia.previewCard(this@ConversationActivity, pv))
            }

            // 4. Fueros-internal resource asset links
            for (link in richExtractResourceLinks(body.text)) {
                addView(
                    RichMedia.resourceCard(
                        activity = this@ConversationActivity,
                        by = b,
                        link = link,
                        autoLoadImage = false,
                        onImageUpdated = onRefresh,
                    ),
                )
            }

            // 5. Direct P2P file transfer offer card
            body.fileOffer?.let { offer ->
                val state = RichMedia.transferState(this@ConversationActivity, offer)
                addView(
                    RichMedia.fileOfferCard(
                        activity = this@ConversationActivity,
                        offer = offer,
                        mine = m.mine,
                        state = state,
                        strokeColor = if (m.mine) myColor else c.rule,
                    ) {
                        handleFileOfferTap(b, p, offer)
                    },
                )
            }

            // 6. Timestamp + honest delivery mark
            val meta = if (m.mine) {
                if (clock.isNotEmpty()) "$clock · ${mark(m)}" else mark(m)
            } else {
                clock
            }
            if (meta.isNotEmpty()) {
                addView(
                    TextView(this@ConversationActivity).apply {
                        text = meta
                        textSize = 11f
                        setTextColor(c.muted)
                        gravity = if (m.mine) Gravity.END else Gravity.START
                        setPadding(0, px(2), 0, 0)
                    },
                )
            }
        }

        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = if (m.mine) Gravity.END else Gravity.START
            addView(inner, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            if (chips.isNotEmpty()) {
                addView(
                    RichMedia.reactionBar(
                        activity = this@ConversationActivity,
                        by = b,
                        defaultNodeHex = nodeHex,
                        chips = chips,
                        myColor = myColor,
                        onEmojiLoaded = onRefresh,
                    ) { emoji, currentlyMine ->
                        if (!readOnly) sendReaction(targetKey, emoji, !currentlyMine)
                    },
                )
            }
        }

        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = if (m.mine) Gravity.END else Gravity.START
            setPadding(if (m.mine) px(48) else 0, px(4), if (m.mine) 0 else px(48), px(4))
            addView(column, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        }
    }

    private var colours: Map<String, Int> = emptyMap()

    /** The honest tail on an outgoing bubble: what the kernel told us, and
     *  nothing it did not — *sent* is accepted for carriage, never read. */
    private fun mark(m: Front.Message): String = when (m.delivery) {
        Front.Delivery.SENDING -> "sending…"
        Front.Delivery.SENT -> "sent"
        Front.Delivery.UNSENT -> "unsent: ${m.reason ?: "refused"}"
    }
}
