package com.comptus.fueros

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextPaint
import android.text.method.LinkMovementMethod
import android.text.style.ClickableSpan
import android.text.style.ImageSpan
import android.util.Base64
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import uniffi.rhtn_shell.FileOffer
import uniffi.rhtn_shell.LinkPreview
import uniffi.rhtn_shell.Reaction
import uniffi.rhtn_shell.ResourceLink
import uniffi.rhtn_shell.RichBody
import uniffi.rhtn_shell.Sticker
import uniffi.rhtn_shell.richBuildResourceLink
import uniffi.rhtn_shell.richDecodeBody
import uniffi.rhtn_shell.richEncodeBody
import uniffi.rhtn_shell.richExtractResourceLinks
import uniffi.rhtn_shell.richExtractShortcodes
import uniffi.rhtn_shell.richExtractWebUrls
import uniffi.rhtn_shell.richFormatSize
import uniffi.rhtn_shell.richIsInlineImage
import uniffi.rhtn_shell.richParseResourceLink
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap

/**
 * Shared rich-content helpers for **3B Direct Message Chat**, **3C Subnet Board**,
 * [ResourceActivity], and [ScanActivity]:
 * - Unicode emoji & node-hosted custom WebP emoji/stickers (Request Type 18)
 * - Reactions aggregation & quick-react pills
 * - Sender-attached OpenGraph link previews (never auto-fetched by recipients)
 * - `fueros://resource?v=1&...` internal asset links & inline resource-hosted board media
 * - Direct P2P file transfer offer cards
 */
object RichMedia {

    /** Quick-react defaults shown on long-press of any chat message or board post. */
    val QUICK_REACTIONS = listOf("👍", "❤️", "😂", "😮", "😢", "🔥")

    /** Curated Unicode emoji set for the compose & reaction picker. */
    val UNICODE_EMOJI = listOf(
        "😀", "😃", "😄", "😁", "😆", "😅", "😂",
        "🤣", "😊", "😇", "🙂", "😉", "😍", "🥰",
        "😘", "😋", "😜", "🤔", "🫡", "🤨", "😐",
        "😑", "🙄", "😬", "😌", "😔", "😴", "🤯",
        "🥳", "😎", "🤓", "😮", "😲", "😢", "😭",
        "😤", "😡", "🤬", "👍", "👎", "👏", "🙌",
        "🤝", "🙏", "💪", "✌️", "👌", "👀", "❤️",
        "🧡", "💛", "💚", "💙", "💜", "🖤", "🔥",
        "⭐", "✨", "🎉", "🎊", "🏆", "👑", "💯",
        "✅", "❌", "⚠️", "📌", "📎", "📷", "🎵",
    )

    /** One aggregated reaction chip beneath a message or board post. */
    data class ReactionChip(
        val emoji: String,
        val count: Int,
        val byMe: Boolean,
    )

    /** One raw reaction event fed into [aggregateReactions]. */
    data class ReactionEvent(
        val target: String,
        val emoji: String,
        val on: Boolean,
        val actor: String,
        val mine: Boolean,
    )

    /**
     * Pure reaction aggregator (unit-tested): folds chronological add/remove
     * toggles per `(target, actor, emoji)` into ordered [ReactionChip] lists.
     */
    fun aggregateReactions(events: List<ReactionEvent>): Map<String, List<ReactionChip>> {
        val state = LinkedHashMap<String, LinkedHashMap<String, LinkedHashSet<String>>>()
        val myActors = HashSet<String>()
        for (ev in events) {
            if (ev.mine) myActors += ev.actor
            val byEmoji = state.getOrPut(ev.target) { LinkedHashMap() }
            val actors = byEmoji.getOrPut(ev.emoji) { LinkedHashSet() }
            if (ev.on) actors.add(ev.actor) else actors.remove(ev.actor)
        }
        val out = LinkedHashMap<String, List<ReactionChip>>()
        for ((target, byEmoji) in state) {
            val chips = byEmoji.entries
                .filter { it.value.isNotEmpty() }
                .map { (emoji, actors) ->
                    ReactionChip(emoji, actors.size, actors.any { it in myActors })
                }
            if (chips.isNotEmpty()) out[target] = chips
        }
        return out
    }

    /** Stable 16-hex target key for a DM message so sender and receiver agree on the target. */
    fun dmTargetKey(rawText: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(rawText.toByteArray(Charsets.UTF_8))
        return digest.take(8).joinToString("") { "%02x".format(it) }
    }

    /** Cached decoded bitmaps for node-hosted custom WebP emoji, keyed by `nodeHex/name`. */
    private val emojiBitmaps = ConcurrentHashMap<String, Bitmap>()
    private val emojiFetching = ConcurrentHashMap.newKeySet<String>()

    /** Cached resource image bitmaps for inline board media, keyed by `node/resource/path`. */
    private val resourceBitmaps = ConcurrentHashMap<String, Bitmap>()
    private val resourceErrors = ConcurrentHashMap<String, String>()
    private val resourceFetching = ConcurrentHashMap.newKeySet<String>()

    /** Local download status for P2P file offers, keyed by `transferId`. */
    sealed class TransferState {
        data object Idle : TransferState()
        data object Connecting : TransferState()
        data class Ready(val file: File) : TransferState()
        data class Failed(val reason: String) : TransferState()
    }

    private val transfers = ConcurrentHashMap<String, TransferState>()

    fun transferState(context: Context, offer: FileOffer): TransferState {
        val existing = transfers[offer.id]
        if (existing != null && existing !is TransferState.Idle) return existing
        val saved = downloadedFile(context, offer)
        if (saved.isFile && saved.length().toULong() == offer.size) {
            return TransferState.Ready(saved)
        }
        return TransferState.Idle
    }

    fun setTransferState(id: String, state: TransferState) {
        transfers[id] = state
    }

    fun downloadedFile(context: Context, offer: FileOffer): File {
        val safeName = offer.name.replace(Regex("""[^A-Za-z0-9._ -]"""), "_").take(80).ifBlank { "file" }
        val dir = File(context.filesDir, "downloads/${offer.id.take(16)}")
        return File(dir, safeName)
    }

    private fun emojiCacheFile(context: Context, nodeKey: String, name: String): File {
        val folder = nodeKey.ifBlank { "serving" }.take(16)
        return File(File(context.filesDir, "emoji/$folder"), "$name.webp")
    }

    /** Return cached WebP bitmap for a custom emoji, or kick off a background node fetch. */
    fun customEmojiBitmap(
        context: Context,
        by: String,
        nodeHex: String?,
        name: String,
        onLoaded: (() -> Unit)? = null,
    ): Bitmap? {
        val key = "${nodeHex.orEmpty()}/$name"
        emojiBitmaps[key]?.let { return it }
        val disk = emojiCacheFile(context, nodeHex.orEmpty(), name)
        if (disk.isFile) {
            val bmp = runCatching { BitmapFactory.decodeFile(disk.absolutePath) }.getOrNull()
            if (bmp != null) {
                emojiBitmaps[key] = bmp
                return bmp
            }
        }
        if (emojiFetching.add(key)) {
            Thread({
                try {
                    val bytes = Gateway.emojiFetch(by, nodeHex?.takeIf { it.length == 64 }, name)
                    if (bytes != null && bytes.isNotEmpty()) {
                        disk.parentFile?.mkdirs()
                        runCatching { disk.writeBytes(bytes) }
                        val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
                        if (bmp != null) {
                            emojiBitmaps[key] = bmp
                            onLoaded?.invoke()
                        }
                    }
                } finally {
                    emojiFetching.remove(key)
                }
            }, "fueros-emoji-fetch").start()
        }
        return null
    }

    /**
     * Parse `:shortcode:` or `:shortcode@<64-hex>:` into `(name, nodeHex?)`.
     */
    fun splitShortcode(token: String): Pair<String, String?> {
        val clean = token.trim(':')
        val cut = clean.indexOf('@')
        return if (cut > 0) {
            clean.substring(0, cut) to clean.substring(cut + 1)
        } else {
            clean to null
        }
    }

    /**
     * Build a [SpannableStringBuilder] with clickable `https://` URLs, clickable
     * `fueros://resource` links, and inline node-hosted custom WebP emoji spans.
     */
    fun formatProse(
        activity: Activity,
        by: String,
        defaultNodeHex: String?,
        text: String,
        textSizePx: Int,
        onEmojiLoaded: () -> Unit,
    ): SpannableStringBuilder {
        val sb = SpannableStringBuilder(text)
        val accent = Palette.now.accent

        // 1. Clickable external https:// / http:// URLs (never auto-fetched!)
        for (url in richExtractWebUrls(text).distinct()) {
            var pos = sb.indexOf(url)
            while (pos >= 0) {
                val end = pos + url.length
                sb.setSpan(
                    object : ClickableSpan() {
                        override fun onClick(widget: View) {
                            runCatching {
                                activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                            }
                        }
                        override fun updateDrawState(ds: TextPaint) {
                            ds.color = accent
                            ds.isUnderlineText = true
                        }
                    },
                    pos,
                    end,
                    Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
                )
                pos = sb.indexOf(url, end)
            }
        }

        // 2. Clickable fueros://resource?... internal links
        val resRegex = Regex("""fueros://resource\?[^\s]+""", RegexOption.IGNORE_CASE)
        for (m in resRegex.findAll(text)) {
            val rawTok = m.value.trimEnd('.', ',', ';', ')', ']', '}', '!', '?', '"')
            val parsed = richParseResourceLink(rawTok) ?: continue
            val start = m.range.first
            val end = start + rawTok.length
            sb.setSpan(
                object : ClickableSpan() {
                    override fun onClick(widget: View) {
                        openResourceLink(activity, by, parsed)
                    }
                    override fun updateDrawState(ds: TextPaint) {
                        ds.color = accent
                        ds.isUnderlineText = true
                    }
                },
                start,
                end,
                Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
            )
        }

        // 3. Inline :shortcode: and :shortcode@<node>: WebP emoji spans
        val shortcodes = richExtractShortcodes(text).distinct()
        val spanPx = (textSizePx * 1.35f).toInt().coerceAtLeast(24)
        for (sc in shortcodes) {
            val (name, explicitNode) = splitShortcode(sc)
            val node = explicitNode ?: defaultNodeHex
            val bmp = customEmojiBitmap(activity, by, node, name, onEmojiLoaded) ?: continue
            val needle = ":$sc:"
            var pos = sb.indexOf(needle)
            while (pos >= 0) {
                val end = pos + needle.length
                val drawable = BitmapDrawable(activity.resources, bmp).apply {
                    setBounds(0, 0, spanPx, spanPx)
                }
                sb.setSpan(ImageSpan(drawable, ImageSpan.ALIGN_BOTTOM), pos, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                pos = sb.indexOf(needle, end)
            }
        }
        return sb
    }

    /** Open a `fueros://resource` link in [ResourceActivity], selecting the matching subnet identity when present. */
    fun openResourceLink(activity: Activity, fallbackBy: String, link: ResourceLink) {
        val by = link.subnet?.let { subId ->
            Model.subnets.firstOrNull { it.row.id.hex().equals(subId, ignoreCase = true) }?.by
        } ?: fallbackBy
        activity.startActivity(
            Intent(activity, ResourceActivity::class.java)
                .putExtra("by", by)
                .putExtra("node", link.node)
                .putExtra("resource", link.resource)
                .putExtra("name", link.label ?: link.path)
                .putExtra("path", link.path),
        )
    }

    /**
     * Render a sender-attached OpenGraph preview card (zero network fetch on recipient!).
     */
    fun previewCard(activity: Activity, preview: LinkPreview): View {
        val d = activity.resources.displayMetrics.density
        fun px(v: Int) = (v * d).toInt()
        val c = Palette.now
        val card = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(px(1), c.rule)
                cornerRadius = px(10).toFloat()
            }
            setPadding(px(10), px(8), px(10), px(8))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(0, px(6), 0, px(2)) }
            isClickable = true
            isFocusable = true
            setOnClickListener {
                runCatching {
                    activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(preview.url)))
                }
            }
        }
        preview.thumbB64?.let { b64 ->
            val raw = runCatching { Base64.decode(b64, Base64.DEFAULT) }.getOrNull()
            val bmp = raw?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
            if (bmp != null) {
                card.addView(
                    ImageView(activity).apply {
                        setImageBitmap(bmp)
                        scaleType = ImageView.ScaleType.CENTER_CROP
                        layoutParams = LinearLayout.LayoutParams(px(56), px(56))
                            .apply { setMargins(0, 0, px(10), 0) }
                    },
                )
            }
        }
        val textCol = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            if (preview.title.isNotBlank()) {
                addView(
                    TextView(activity).apply {
                        text = preview.title
                        textSize = 13f
                        typeface = Type.bold
                        setTextColor(c.ink)
                        maxLines = 2
                    },
                )
            }
            if (preview.description.isNotBlank()) {
                addView(
                    TextView(activity).apply {
                        text = preview.description
                        textSize = 12f
                        setTextColor(c.sub)
                        maxLines = 2
                        setPadding(0, px(2), 0, 0)
                    },
                )
            }
            addView(
                TextView(activity).apply {
                    text = preview.url
                    textSize = 11f
                    typeface = Type.mono
                    setTextColor(c.muted)
                    maxLines = 1
                    setPadding(0, px(2), 0, 0)
                },
            )
        }
        card.addView(textCol)
        return card
    }

    /**
     * Render a `fueros://resource` asset card. When [autoLoadImage] is true (on 3C Boards)
     * and the link declares an image MIME type, fetches the asset over FuerosNet's
     * permission-checked `ResourceRequest` (§11) and renders it inline.
     */
    fun resourceCard(
        activity: Activity,
        by: String,
        link: ResourceLink,
        autoLoadImage: Boolean,
        onImageUpdated: () -> Unit,
    ): View {
        val d = activity.resources.displayMetrics.density
        fun px(v: Int) = (v * d).toInt()
        val c = Palette.now
        val card = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(px(1), Palette.CROWN_GOLD)
                cornerRadius = px(10).toFloat()
            }
            setPadding(px(10), px(8), px(10), px(8))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(0, px(6), 0, px(2)) }
            isClickable = true
            isFocusable = true
            setOnClickListener { openResourceLink(activity, by, link) }
        }
        val effectiveBy = link.subnet?.let { subId ->
            Model.subnets.firstOrNull { it.row.id.hex().equals(subId, ignoreCase = true) }?.by
        } ?: by
        val key = "$effectiveBy/${link.node}/${link.resource}/${link.path}"
        val isImg = autoLoadImage && richIsInlineImage(link.mime)
        if (isImg) {
            val bmp = resourceBitmaps[key]
            val err = resourceErrors[key]
            if (bmp != null) {
                card.addView(
                    ImageView(activity).apply {
                        setImageBitmap(bmp)
                        adjustViewBounds = true
                        maxHeight = px(240)
                        scaleType = ImageView.ScaleType.FIT_CENTER
                        layoutParams = LinearLayout.LayoutParams(
                            LinearLayout.LayoutParams.MATCH_PARENT,
                            LinearLayout.LayoutParams.WRAP_CONTENT,
                        ).apply { setMargins(0, 0, 0, px(6)) }
                    },
                )
            } else if (err != null) {
                card.addView(
                    TextView(activity).apply {
                        text = err
                        textSize = 12f
                        setTextColor(c.muted)
                        setPadding(0, 0, 0, px(4))
                    },
                )
            } else if (resourceFetching.add(key)) {
                card.addView(
                    TextView(activity).apply {
                        text = "Loading resource media…"
                        textSize = 12f
                        setTextColor(c.muted)
                        setPadding(0, 0, 0, px(4))
                    },
                )
                Thread({
                    try {
                        val ans = Gateway.askAs(effectiveBy, link.node, link.resource, link.path)
                        if (ans == null) {
                            resourceErrors[key] = "Resource node unreachable right now"
                        } else if (ans.status != 0uL) {
                            resourceErrors[key] = "Access restricted (${uniffi.rhtn_shell.frameDelivery(ans.status)})"
                        } else if (!richIsInlineImage(ans.page?.media)) {
                            // light-client-requirements.md §8: obey the server's declared Content-Type, never sniff body bytes.
                            resourceErrors[key] = "Tap to open in resource app"
                        } else {
                            val body = ans.page?.body
                            val decoded = body?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
                            if (decoded != null) {
                                resourceBitmaps[key] = decoded
                            } else {
                                resourceErrors[key] = "Tap to open in resource app"
                            }
                        }
                        onImageUpdated()
                    } finally {
                        resourceFetching.remove(key)
                    }
                }, "fueros-board-media").start()
            }
        }
        card.addView(
            TextView(activity).apply {
                text = link.label ?: link.path
                textSize = 13f
                typeface = Type.bold
                setTextColor(c.ink)
                maxLines = 1
            },
        )
        val meta = buildString {
            append("Fueros resource · ")
            append(link.path)
            link.mime?.let { append(" · $it") }
        }
        card.addView(
            TextView(activity).apply {
                text = meta
                textSize = 11f
                typeface = Type.mono
                setTextColor(c.sub)
                maxLines = 1
                setPadding(0, px(2), 0, 0)
            },
        )
        return card
    }

    /**
     * Render a direct P2P file transfer card showing file title, size, format, and
     * tap-to-download / tap-to-open state.
     */
    fun fileOfferCard(
        activity: Activity,
        offer: FileOffer,
        mine: Boolean,
        state: TransferState,
        strokeColor: Int,
        onTap: () -> Unit,
    ): View {
        val d = activity.resources.displayMetrics.density
        fun px(v: Int) = (v * d).toInt()
        val c = Palette.now
        val statusText = when {
            mine -> "Offered for direct P2P download"
            state is TransferState.Connecting -> "Connecting directly to sender…"
            state is TransferState.Ready -> "Downloaded · Tap to open"
            state is TransferState.Failed -> "${state.reason} · Tap to retry"
            else -> "Tap to download directly from sender"
        }
        return LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable().apply {
                setColor(c.sunken)
                setStroke(px(1), strokeColor)
                cornerRadius = px(10).toFloat()
            }
            setPadding(px(12), px(10), px(12), px(10))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { setMargins(0, px(4), 0, px(2)) }
            isClickable = !mine
            isFocusable = !mine
            if (!mine) setOnClickListener { onTap() }
            addView(
                TextView(activity).apply {
                    text = "📎 ${offer.name}"
                    textSize = 14f
                    typeface = Type.bold
                    setTextColor(c.ink)
                    maxLines = 2
                },
            )
            addView(
                TextView(activity).apply {
                    text = "${richFormatSize(offer.size)} · ${offer.mime}"
                    textSize = 12f
                    typeface = Type.mono
                    setTextColor(c.sub)
                    setPadding(0, px(2), 0, 0)
                },
            )
            addView(
                TextView(activity).apply {
                    text = statusText
                    textSize = 12f
                    setTextColor(if (state is TransferState.Failed) c.warn else c.muted)
                    setPadding(0, px(4), 0, 0)
                },
            )
        }
    }

    /** Render aggregated reaction pills under a chat message or board post. */
    fun reactionBar(
        activity: Activity,
        by: String,
        defaultNodeHex: String?,
        chips: List<ReactionChip>,
        myColor: Int,
        onEmojiLoaded: () -> Unit,
        onToggle: (emoji: String, currentlyMine: Boolean) -> Unit,
    ): View {
        val d = activity.resources.displayMetrics.density
        fun px(v: Int) = (v * d).toInt()
        val c = Palette.now
        val row = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, px(4), 0, px(2))
        }
        for (chip in chips) {
            val pill = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = GradientDrawable().apply {
                    setColor(c.sunken)
                    setStroke(px(if (chip.byMe) 2 else 1), if (chip.byMe) myColor else c.rule)
                    cornerRadius = px(12).toFloat()
                }
                setPadding(px(8), px(3), px(8), px(3))
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                ).apply { setMargins(0, 0, px(6), 0) }
                isClickable = true
                setOnClickListener { onToggle(chip.emoji, chip.byMe) }
            }
            val isCustom = chip.emoji.startsWith(":") && chip.emoji.endsWith(":") && chip.emoji.length > 3
            if (isCustom) {
                val (name, explicitNode) = splitShortcode(chip.emoji)
                val bmp = customEmojiBitmap(activity, by, explicitNode ?: defaultNodeHex, name, onEmojiLoaded)
                if (bmp != null) {
                    pill.addView(
                        ImageView(activity).apply {
                            setImageBitmap(bmp)
                            layoutParams = LinearLayout.LayoutParams(px(18), px(18))
                                .apply { setMargins(0, 0, px(4), 0) }
                        },
                    )
                } else {
                    pill.addView(
                        TextView(activity).apply {
                            text = chip.emoji
                            textSize = 12f
                            setTextColor(c.ink)
                            setPadding(0, 0, px(4), 0)
                        },
                    )
                }
            } else {
                pill.addView(
                    TextView(activity).apply {
                        text = chip.emoji
                        textSize = 13f
                        setPadding(0, 0, px(4), 0)
                    },
                )
            }
            pill.addView(
                TextView(activity).apply {
                    text = chip.count.toString()
                    textSize = 12f
                    typeface = Type.bold
                    setTextColor(if (chip.byMe) myColor else c.sub)
                },
            )
            row.addView(pill)
        }
        return row
    }

    /**
     * Show a quick-react bar + full picker dialog when the user long-presses a bubble.
     */
    fun showQuickReact(
        activity: Activity,
        by: String,
        nodeHex: String?,
        onReact: (String) -> Unit,
    ) {
        val d = activity.resources.displayMetrics.density
        fun px(v: Int) = (v * d).toInt()
        val c = Palette.now
        var dialog: AlertDialog? = null
        val root = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(px(16), px(12), px(16), px(12))
        }
        val quickRow = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }
        for (e in QUICK_REACTIONS) {
            quickRow.addView(
                TextView(activity).apply {
                    text = e
                    textSize = 24f
                    gravity = Gravity.CENTER
                    setPadding(px(8), px(6), px(8), px(6))
                    isClickable = true
                    setOnClickListener {
                        dialog?.dismiss()
                        onReact(e)
                    }
                },
            )
        }
        quickRow.addView(
            TextView(activity).apply {
                text = "+"
                textSize = 22f
                typeface = Type.bold
                setTextColor(c.accent)
                gravity = Gravity.CENTER
                setPadding(px(10), px(6), px(10), px(6))
                isClickable = true
                setOnClickListener {
                    dialog?.dismiss()
                    showEmojiPicker(
                        activity = activity,
                        by = by,
                        nodeHex = nodeHex,
                        allowStickerSend = false,
                        onPickEmoji = onReact,
                        onPickSticker = { st ->
                            val tok = if (st.node.isNotEmpty()) ":${st.name}@${st.node}:" else ":${st.name}:"
                            onReact(tok)
                        },
                    )
                }
            },
        )
        root.addView(quickRow)
        dialog = AlertDialog.Builder(activity)
            .setTitle("React")
            .setView(root)
            .show()
    }

    /**
     * Show a tabbed picker for **Unicode Emoji** and **Node Custom Emoji / Stickers**.
     */
    fun showEmojiPicker(
        activity: Activity,
        by: String,
        nodeHex: String?,
        allowStickerSend: Boolean,
        onPickEmoji: (String) -> Unit,
        onPickSticker: (Sticker) -> Unit,
    ) {
        val d = activity.resources.displayMetrics.density
        fun px(v: Int) = (v * d).toInt()
        val c = Palette.now
        var dialog: AlertDialog? = null
        var showingNodeTab = false

        val body = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        val gridHost = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }

        lateinit var unicodeTab: Button
        lateinit var nodeTab: Button

        fun drawUnicode() {
            gridHost.removeAllViews()
            val cols = 7
            val rows = (UNICODE_EMOJI.size + cols - 1) / cols
            for (r in 0 until rows) {
                val line = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                for (col in 0 until cols) {
                    val idx = r * cols + col
                    val tv = TextView(activity).apply {
                        text = UNICODE_EMOJI.getOrNull(idx) ?: ""
                        textSize = 24f
                        gravity = Gravity.CENTER
                        setPadding(0, px(6), 0, px(6))
                        layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                        if (idx < UNICODE_EMOJI.size) {
                            isClickable = true
                            setOnClickListener {
                                dialog?.dismiss()
                                onPickEmoji(UNICODE_EMOJI[idx])
                            }
                        }
                    }
                    line.addView(tv)
                }
                gridHost.addView(line)
            }
        }

        fun drawNodeStickers() {
            gridHost.removeAllViews()
            val loading = TextView(activity).apply {
                text = "Loading custom emoji & stickers from node…"
                textSize = 13f
                setTextColor(c.sub)
                setPadding(px(8), px(12), px(8), px(12))
            }
            gridHost.addView(loading)
            Thread({
                val list = Gateway.emojiList(by, nodeHex?.takeIf { it.length == 64 })
                activity.runOnUiThread {
                    if (!showingNodeTab) return@runOnUiThread
                    gridHost.removeAllViews()
                    if (list.isEmpty()) {
                        gridHost.addView(
                            TextView(activity).apply {
                                text = "No custom emoji or stickers hosted on this node yet. Operators can add small WebP stickers from the node administration page."
                                textSize = 13f
                                setTextColor(c.sub)
                                setPadding(px(8), px(12), px(8), px(12))
                            },
                        )
                        return@runOnUiThread
                    }
                    val cols = 4
                    val rows = (list.size + cols - 1) / cols
                    for (r in 0 until rows) {
                        val line = LinearLayout(activity).apply {
                            orientation = LinearLayout.HORIZONTAL
                            gravity = Gravity.CENTER_VERTICAL
                        }
                        for (col in 0 until cols) {
                            val idx = r * cols + col
                            val cell = LinearLayout(activity).apply {
                                orientation = LinearLayout.VERTICAL
                                gravity = Gravity.CENTER_HORIZONTAL
                                setPadding(px(4), px(6), px(4), px(6))
                                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                            }
                            if (idx < list.size) {
                                val item = list[idx]
                                val iv = ImageView(activity).apply {
                                    layoutParams = LinearLayout.LayoutParams(px(48), px(48))
                                    scaleType = ImageView.ScaleType.FIT_CENTER
                                }
                                val bmp = customEmojiBitmap(activity, by, nodeHex, item.name) {
                                    activity.runOnUiThread {
                                        customEmojiBitmap(activity, by, nodeHex, item.name)?.let { iv.setImageBitmap(it) }
                                    }
                                }
                                if (bmp != null) iv.setImageBitmap(bmp)
                                cell.addView(iv)
                                cell.addView(
                                    TextView(activity).apply {
                                        text = ":${item.name}:"
                                        textSize = 10f
                                        setTextColor(c.sub)
                                        maxLines = 1
                                    },
                                )
                                cell.isClickable = true
                                cell.setOnClickListener {
                                    dialog?.dismiss()
                                    if (allowStickerSend) {
                                        onPickSticker(Sticker(nodeHex.orEmpty(), item.name))
                                    } else {
                                        val tok = if (!nodeHex.isNullOrBlank()) ":${item.name}@$nodeHex:" else ":${item.name}:"
                                        onPickEmoji(tok)
                                    }
                                }
                            }
                            line.addView(cell)
                        }
                        gridHost.addView(line)
                    }
                }
            }, "fueros-emoji-list").start()
        }

        val tabs = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(px(12), px(8), px(12), px(4))
        }
        unicodeTab = Button(activity).apply {
            text = "Emoji"
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            setOnClickListener { showingNodeTab = false; drawUnicode() }
        }
        nodeTab = Button(activity).apply {
            text = "Node stickers"
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            setOnClickListener { showingNodeTab = true; drawNodeStickers() }
        }
        tabs.addView(unicodeTab)
        tabs.addView(nodeTab)
        body.addView(tabs)
        body.addView(
            ScrollView(activity).apply {
                layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, px(300))
                setPadding(px(10), px(4), px(10), px(8))
                addView(gridHost)
            },
        )
        drawUnicode()
        dialog = AlertDialog.Builder(activity)
            .setTitle("Emoji & Stickers")
            .setView(body)
            .setNegativeButton("Close", null)
            .show()
    }

    /**
     * Sender-side OpenGraph metadata fetcher: runs ONLY on the sender's device at
     * compose time so recipients never contact external URLs.
     */
    fun fetchSenderPreview(
        url: String,
        includeThumb: Boolean,
        onResult: (LinkPreview?) -> Unit,
    ) {
        Thread({
            val preview = runCatching { fetchPreviewBlocking(url, includeThumb) }.getOrNull()
            onResult(preview)
        }, "fueros-link-preview").start()
    }

    private fun fetchPreviewBlocking(url: String, includeThumb: Boolean): LinkPreview? {
        val conn = (URL(url).openConnection() as? HttpURLConnection) ?: return null
        conn.connectTimeout = 5_000
        conn.readTimeout = 5_000
        conn.instanceFollowRedirects = true
        conn.setRequestProperty("User-Agent", "FuerosNet/1.0")
        val html = try {
            if (conn.responseCode !in 200..299) return null
            val bytes = conn.inputStream.use { inp ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(4096)
                var total = 0
                while (total < 128 * 1024) {
                    val n = inp.read(buf)
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    total += n
                }
                out.toByteArray()
            }
            String(bytes, Charsets.UTF_8)
        } finally {
            conn.disconnect()
        }
        val title = metaContent(html, "og:title")
            ?: Regex("""<title[^>]*>([^<]+)</title>""", RegexOption.IGNORE_CASE)
                .find(html)?.groupValues?.get(1)?.trim()
            ?: return null
        val desc = metaContent(html, "og:description")
            ?: metaContent(html, "description")
            ?: ""
        val thumbB64 = if (includeThumb) {
            metaContent(html, "og:image")?.let { imgUrl ->
                runCatching {
                    val resolved = URL(URL(url), imgUrl).toString()
                    fetchTinyWebpBase64(resolved)
                }.getOrNull()
            }
        } else {
            null
        }
        return LinkPreview(
            url = url,
            title = unescapeHtml(title).take(128),
            description = unescapeHtml(desc).take(256),
            thumbB64 = thumbB64,
        )
    }

    private fun metaContent(html: String, key: String): String? {
        val p1 = Regex(
            """<meta[^>]+(?:property|name)\s*=\s*["']${Regex.escape(key)}["'][^>]+content\s*=\s*["']([^"']+)["']""",
            RegexOption.IGNORE_CASE,
        )
        val p2 = Regex(
            """<meta[^>]+content\s*=\s*["']([^"']+)["'][^>]+(?:property|name)\s*=\s*["']${Regex.escape(key)}["']""",
            RegexOption.IGNORE_CASE,
        )
        return (p1.find(html) ?: p2.find(html))?.groupValues?.get(1)?.trim()?.takeIf { it.isNotEmpty() }
    }

    private fun unescapeHtml(s: String): String = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")

    @Suppress("DEPRECATION")
    private fun fetchTinyWebpBase64(imgUrl: String): String? {
        val conn = (URL(imgUrl).openConnection() as? HttpURLConnection) ?: return null
        conn.connectTimeout = 4_000
        conn.readTimeout = 4_000
        val raw = try {
            if (conn.responseCode !in 200..299) return null
            conn.inputStream.use { inp ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(4096)
                var total = 0
                while (total < 512 * 1024) {
                    val n = inp.read(buf)
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    total += n
                }
                out.toByteArray()
            }
        } finally {
            conn.disconnect()
        }
        val bmp = BitmapFactory.decodeByteArray(raw, 0, raw.size) ?: return null
        val maxSide = 144
        val scale = minOf(maxSide.toFloat() / bmp.width, maxSide.toFloat() / bmp.height, 1f)
        val scaled = Bitmap.createScaledBitmap(
            bmp,
            (bmp.width * scale).toInt().coerceAtLeast(1),
            (bmp.height * scale).toInt().coerceAtLeast(1),
            true,
        )
        val out = ByteArrayOutputStream()
        scaled.compress(Bitmap.CompressFormat.WEBP, 65, out)
        val webp = out.toByteArray()
        if (webp.size > 11_500) return null
        return Base64.encodeToString(webp, Base64.NO_WRAP)
    }

    /** Convenience wrapper to open a `fueros://resource` link picker over known resources of [by]. */
    fun showResourceLinkPicker(
        activity: Activity,
        by: String,
        subnetId: String?,
        onPicked: (String) -> Unit,
    ) {
        val all = Model.resources.filter { it.by == by }
        if (all.isEmpty()) {
            AlertDialog.Builder(activity)
                .setTitle("Link a resource asset")
                .setMessage("No resource applications are known for this identity yet.")
                .setPositiveButton("OK", null)
                .show()
            return
        }
        val labels = all.map { it.row.instance.ifBlank { it.row.resource.hex().take(12) } }.toTypedArray()
        AlertDialog.Builder(activity)
            .setTitle("Choose a resource application")
            .setItems(labels) { _, which ->
                val chosen = all.getOrNull(which) ?: return@setItems
                val pathField = android.widget.EditText(activity).apply {
                    hint = "/path/to/asset (e.g. /media/photo.webp)"
                    setText("/")
                    setSingleLine()
                }
                val mimeField = android.widget.EditText(activity).apply {
                    hint = "MIME type (optional, e.g. image/webp)"
                    setSingleLine()
                }
                val box = LinearLayout(activity).apply {
                    orientation = LinearLayout.VERTICAL
                    val p = (16 * activity.resources.displayMetrics.density).toInt()
                    setPadding(p, p / 2, p, 0)
                    addView(pathField)
                    addView(mimeField)
                }
                AlertDialog.Builder(activity)
                    .setTitle(chosen.row.instance.ifBlank { "Resource asset" })
                    .setView(box)
                    .setPositiveButton("Insert link") { _, _ ->
                        val path = pathField.text.toString().trim().let { if (it.startsWith("/")) it else "/$it" }
                        val mime = mimeField.text.toString().trim().takeIf { it.isNotEmpty() }
                        val link = ResourceLink(
                            node = chosen.row.node.hex(),
                            resource = chosen.row.resource.hex(),
                            path = path,
                            subnet = subnetId,
                            label = chosen.row.instance.takeIf { it.isNotBlank() },
                            mime = mime,
                        )
                        richBuildResourceLink(link)?.let(onPicked)
                    }
                    .setNegativeButton("Cancel", null)
                    .show()
            }
            .show()
    }
}
