package com.comptus.fueros

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.TextView
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import uniffi.rhtn_shell.Going
import uniffi.rhtn_shell.Offered
import uniffi.rhtn_shell.StoreApp
import uniffi.rhtn_shell.StoreCatalog
import uniffi.rhtn_shell.hostOf
import uniffi.rhtn_shell.manifestSummary
import uniffi.rhtn_shell.offeringInstall
import uniffi.rhtn_shell.offeringPasting
import uniffi.rhtn_shell.offeringShown
import uniffi.rhtn_shell.offeringUnread
import uniffi.rhtn_shell.storeDefaultUrl
import uniffi.rhtn_shell.storeParse

/**
 * **Screen 4C: In-App Resource Store & Package Installation Review**
 * (`light-client-requirements.md` §10; `infra-client-requirements.md` §9.1,
 * §9.4; `rhtn_client::offering`; `rhtn_shell::store`).
 *
 * When opened without an offering link, presents the browsable **Resource Store**
 * backed by `catalog.json` alongside a **Link / QR** tab for third-party
 * offerings. Every listing and link is treated as untrusted distributor claims:
 * installing always flows through the kernel's `packageOfferingRead` bounds
 * check, structured manifest review, local resource-id minting, and native
 * confirmation on [ActActivity].
 */
class OfferingActivity : Activity() {
    private lateinit var by: String
    private var targetAt: String? = null
    private var upgradeResource: String? = null
    private var upgradeAuthority: String? = null
    private var upgradeName: String? = null
    private var upgradePort: String? = null
    private var upgradeImage: String? = null
    private lateinit var answer: TextView

    companion object {
        /** Optional extra pre-selecting a target node when launched from a node card or NodePageActivity. */
        const val EXTRA_TARGET_AT = "target_at"
        /** Optional extras when launched via "Upgrade package" on an existing installed resource. */
        const val EXTRA_UPGRADE_RESOURCE = "upgrade_resource"
        const val EXTRA_UPGRADE_AUTHORITY = "upgrade_authority"
        const val EXTRA_UPGRADE_NAME = "upgrade_name"
        const val EXTRA_UPGRADE_PORT = "upgrade_port"
        const val EXTRA_UPGRADE_IMAGE = "upgrade_image"
        private const val PREFS = "rhtn_store"
        private const val KEY_URL = "catalog_url"
        private const val MAX_CATALOG_BYTES = 512 * 1024
        private const val REVIEW_REQUEST = 7461
    }

    @Deprecated("the shell is on startActivityForResult throughout")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REVIEW_REQUEST && resultCode == RESULT_OK && upgradeResource != null) {
            finish()
        }
    }

    private fun storeUrl(): String {
        val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        if (!prefs.contains(KEY_URL)) return storeDefaultUrl()
        return prefs.getString(KEY_URL, "")
            ?.trim()
            ?.takeIf { it.startsWith("https://") }
            ?: ""
    }

    private fun saveStoreUrl(url: String) {
        val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val trimmed = url.trim()
        if (trimmed == storeDefaultUrl()) {
            prefs.edit().remove(KEY_URL).apply()
        } else {
            prefs.edit().putString(KEY_URL, trimmed).apply()
        }
    }

    private fun resetStoreUrl() {
        getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().remove(KEY_URL).apply()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by")?.takeIf { it.isNotEmpty() }
            ?: Identities.focused().takeIf { it.isNotEmpty() }
            ?: Identities.identities(applicationContext).firstOrNull()?.id
            ?: run {
                Diag.warn("offering.opened", "why" to "no identity named")
                finish()
                return
            }
        targetAt = intent.getStringExtra(EXTRA_TARGET_AT)?.takeIf { it.isNotBlank() }
        upgradeResource = intent.getStringExtra(EXTRA_UPGRADE_RESOURCE)
            ?.trim()
            ?.lowercase()
            ?.takeIf { it.length == 64 && it.all { c -> c in '0'..'9' || c in 'a'..'f' } }
        upgradeAuthority = intent.getStringExtra(EXTRA_UPGRADE_AUTHORITY)?.trim()?.takeIf { it.isNotEmpty() }
        upgradeName = intent.getStringExtra(EXTRA_UPGRADE_NAME)?.trim()?.takeIf { it.isNotEmpty() }
        upgradePort = intent.getStringExtra(EXTRA_UPGRADE_PORT)?.trim()?.takeIf { it.isNotEmpty() && it.all(Char::isDigit) }
        upgradeImage = intent.getStringExtra(EXTRA_UPGRADE_IMAGE)?.trim()?.takeIf { it.isNotEmpty() }

        if (Identities.hasIdentity(this)) {
            Attachments.start(this)
        }

        val link = intent.data?.toString()
            ?: intent.getStringExtra("offering")
            ?: ""

        if (link.isEmpty()) {
            showStoreAndLinkTabs()
        } else {
            showReview(link)
        }
    }

    // ---- Mode 1: Resource Store + Link / QR tabs ----

    private fun showStoreAndLinkTabs() {
        val g = Screen.gutter(this)
        val accent = OperatorUi.identityAccent(this, by)

        val storeBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val linkBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }

        var onStore = true
        lateinit var tabStore: TextView
        lateinit var tabLink: TextView

        fun styleTabs() {
            val d = OperatorUi.dp(this, 8)
            tabStore.background = OperatorUi.roundedBg(
                fill = if (onStore) accent else Palette.now.control,
                stroke = if (onStore) accent else Palette.now.rule,
                radiusPx = d,
                strokePx = OperatorUi.dp(this, 1),
            )
            tabStore.setTextColor(if (onStore) Palette.RAIL_INK else Palette.now.ink)
            tabLink.background = OperatorUi.roundedBg(
                fill = if (!onStore) accent else Palette.now.control,
                stroke = if (!onStore) accent else Palette.now.rule,
                radiusPx = d,
                strokePx = OperatorUi.dp(this, 1),
            )
            tabLink.setTextColor(if (!onStore) Palette.RAIL_INK else Palette.now.ink)
            storeBox.visibility = if (onStore) View.VISIBLE else View.GONE
            linkBox.visibility = if (!onStore) View.VISIBLE else View.GONE
        }

        tabStore = TextView(this).apply {
            text = "Resource Store"
            textSize = 14f
            typeface = Type.bold
            gravity = Gravity.CENTER
            setPadding(0, OperatorUi.dp(context, 10), 0, OperatorUi.dp(context, 10))
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginEnd = OperatorUi.dp(context, 6)
            }
            isClickable = true
            isFocusable = true
            setOnClickListener {
                onStore = true
                styleTabs()
            }
        }
        tabLink = TextView(this).apply {
            text = "Link / QR"
            textSize = 14f
            typeface = Type.bold
            gravity = Gravity.CENTER
            setPadding(0, OperatorUi.dp(context, 10), 0, OperatorUi.dp(context, 10))
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = OperatorUi.dp(context, 6)
            }
            isClickable = true
            isFocusable = true
            setOnClickListener {
                onStore = false
                styleTabs()
            }
        }
        styleTabs()

        val tabBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { bottomMargin = OperatorUi.dp(context, 12) }
            addView(tabStore)
            addView(tabLink)
        }

        // Link / QR tab contents
        val pasting = offeringPasting()
        linkBox.addView(
            OperatorUi.card(this, topMarginDp = 4).apply {
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "Scan a package QR code"
                        textSize = 15f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                    },
                )
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "Scan a `fueros://install` code from a website or another screen."
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 8))
                    },
                )
                addView(
                    OperatorUi.primaryButton(this@OfferingActivity, "Scan QR code", fill = accent) {
                        startActivity(Intent(this@OfferingActivity, ScanActivity::class.java).putExtra("by", by))
                    },
                )
            },
        )
        linkBox.addView(
            OperatorUi.card(this, topMarginDp = 10).apply {
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "Or paste an offering link"
                        textSize = 15f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                    },
                )
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = pasting.prompt
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 6))
                    },
                )
                val pasted = OperatorUi.input(this@OfferingActivity, hint = pasting.hint, mono = true)
                addView(pasted)
                addView(
                    OperatorUi.secondaryButton(this@OfferingActivity, pasting.read) {
                        val trimmed = pasted.text.toString().trim()
                        if (trimmed.isNotEmpty()) {
                            openReview(trimmed)
                        }
                    },
                )
            },
        )

        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 14), g, OperatorUi.dp(context, 36))
            upgradeResource?.let { resId ->
                val pkgLabel = upgradeName ?: upgradeAuthority ?: resId.take(12)
                val hostLabel = hostOf(targetAt.orEmpty()).ifEmpty { targetAt.orEmpty() }
                addView(
                    OperatorUi.card(this@OfferingActivity, accentBorder = accent, topMarginDp = 0, bottomMarginDp = 12).apply {
                        addView(
                            TextView(this@OfferingActivity).apply {
                                text = "Upgrading $pkgLabel"
                                textSize = 15f
                                typeface = Type.bold
                                setTextColor(Palette.now.ink)
                            },
                        )
                        addView(
                            TextView(this@OfferingActivity).apply {
                                text = buildString {
                                    if (hostLabel.isNotBlank()) append("Node: $hostLabel · ")
                                    append("Resource ${resId.take(12)}…\n")
                                    append("Choose a new version from the catalog or paste/scan its offering link. Your resource identity, permissions, and storage will be preserved.")
                                }
                                textSize = 12.5f
                                setTextColor(Palette.now.sub)
                                setPadding(0, OperatorUi.dp(context, 4), 0, 0)
                            },
                        )
                    },
                )
            }
            addView(tabBar)
            addView(storeBox)
            addView(linkBox)
        }

        val switchToLinkTab = {
            onStore = false
            styleTabs()
        }
        val urlBtn = TextView(this).apply {
            text = "Registry"
            textSize = 13f
            typeface = Type.bold
            setTextColor(Palette.RAIL_INK)
            setPadding(OperatorUi.dp(context, 10), OperatorUi.dp(context, 6), OperatorUi.dp(context, 10), OperatorUi.dp(context, 6))
            background = OperatorUi.roundedBg(
                fill = 0x26FFFFFF,
                stroke = 0x55FFFFFF,
                radiusPx = OperatorUi.dp(context, 6),
                strokePx = OperatorUi.dp(context, 1),
            )
            isClickable = true
            isFocusable = true
            setOnClickListener {
                editRegistryUrl {
                    if (upgradeResource != null && storeUrl().isNotEmpty()) {
                        loadStore(storeBox, switchToLinkTab)
                    } else {
                        showStorePrompt(storeBox, switchToLinkTab)
                    }
                }
            }
        }

        val headerTitle = upgradeResource?.let {
            "Upgrade ${upgradeName ?: upgradeAuthority ?: "package"}"
        } ?: "Resource Store"
        setContentView(Screen.pinnedPage(this, headerTitle, body, trailing = listOf(urlBtn)))
        if (upgradeResource != null && storeUrl().isNotEmpty()) {
            loadStore(storeBox, switchToLinkTab)
        } else {
            showStorePrompt(storeBox, switchToLinkTab)
        }
    }

    private fun showStorePrompt(container: LinearLayout, onSwitchToLink: () -> Unit = {}) {
        container.removeAllViews()
        val accent = OperatorUi.identityAccent(this, by)
        val url = storeUrl()
        container.addView(
            OperatorUi.card(this, topMarginDp = 4).apply {
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "Browse packaged resources"
                        textSize = 15.5f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                    },
                )
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = if (url.isEmpty()) {
                            "No registry URL is configured. Set an HTTPS catalog URL under Registry, or switch to the Link / QR tab to install directly from a distributor's offering."
                        } else {
                            "Catalog listings are informational distributor claims fetched over HTTPS from the registry below. Nothing is contacted until you browse, and nothing installs until you review the manifest and confirm."
                        }
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 8))
                    },
                )
                if (url.isNotEmpty()) {
                    addView(
                        TextView(this@OfferingActivity).apply {
                            text = url
                            textSize = 11.5f
                            typeface = Type.mono
                            setTextColor(Palette.now.sub)
                            setPadding(0, 0, 0, OperatorUi.dp(context, 10))
                        },
                    )
                    addView(
                        OperatorUi.primaryButton(this@OfferingActivity, "Browse catalog", fill = accent) {
                            loadStore(container, onSwitchToLink)
                        },
                    )
                }
                addView(
                    OperatorUi.secondaryButton(this@OfferingActivity, "Change registry URL") {
                        editRegistryUrl { showStorePrompt(container, onSwitchToLink) }
                    },
                )
            },
        )
    }

    private fun editRegistryUrl(onUpdated: () -> Unit) {
        val field = OperatorUi.input(this, hint = storeDefaultUrl(), value = storeUrl(), mono = true)
        val wrap = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val p = OperatorUi.dp(context, 18)
            setPadding(p, OperatorUi.dp(context, 8), p, 0)
            addView(
                TextView(this@OfferingActivity).apply {
                    text = "Catalog JSON HTTPS URL (leave blank to disable; default: ${storeDefaultUrl()})"
                    textSize = 12.5f
                    setTextColor(Palette.now.sub)
                    setPadding(0, 0, 0, OperatorUi.dp(context, 8))
                },
            )
            addView(field)
        }
        AlertDialog.Builder(this)
            .setTitle("Resource registry URL")
            .setView(wrap)
            .setPositiveButton("Save") { _, _ ->
                saveStoreUrl(field.text.toString().trim())
                onUpdated()
            }
            .setNeutralButton("Reset default") { _, _ ->
                resetStoreUrl()
                onUpdated()
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun loadStore(container: LinearLayout, onSwitchToLink: () -> Unit = {}) {
        container.removeAllViews()
        val url = storeUrl()
        if (url.isEmpty()) {
            showStorePrompt(container, onSwitchToLink)
            return
        }
        val loading = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, OperatorUi.dp(context, 12), 0, OperatorUi.dp(context, 12))
            addView(
                ProgressBar(this@OfferingActivity).apply {
                    isIndeterminate = true
                    val sz = OperatorUi.dp(context, 20)
                    layoutParams = LinearLayout.LayoutParams(sz, sz).apply { marginEnd = OperatorUi.dp(context, 10) }
                },
            )
            addView(
                TextView(this@OfferingActivity).apply {
                    text = upgradeResource?.let {
                        "Checking registry for ${upgradeName ?: upgradeAuthority ?: "package"} updates…"
                    } ?: "Loading resource catalog…"
                    textSize = 14f
                    setTextColor(Palette.now.sub)
                },
            )
        }
        container.addView(loading)

        Thread {
            val fetched = fetchCatalog(url)
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                container.removeAllViews()
                fetched.fold(
                    onSuccess = { cat -> renderCatalog(container, url, cat, onSwitchToLink) },
                    onFailure = { err ->
                        container.addView(
                            OperatorUi.card(this, topMarginDp = 4).apply {
                                addView(
                                    TextView(this@OfferingActivity).apply {
                                        text = "Could not load the resource catalog"
                                        textSize = 15f
                                        typeface = Type.bold
                                        setTextColor(Palette.now.warn)
                                    },
                                )
                                addView(
                                    TextView(this@OfferingActivity).apply {
                                        text = "${err.message ?: "Network error"}\n\nSource: $url"
                                        textSize = 12.5f
                                        typeface = Type.mono
                                        setTextColor(Palette.now.sub)
                                        setPadding(0, OperatorUi.dp(context, 6), 0, OperatorUi.dp(context, 10))
                                    },
                                )
                                addView(
                                    OperatorUi.secondaryButton(this@OfferingActivity, "Try again") {
                                        loadStore(container, onSwitchToLink)
                                    },
                                )
                                if (upgradeResource != null) {
                                    addView(
                                        OperatorUi.secondaryButton(this@OfferingActivity, "Paste or scan offering link") {
                                            onSwitchToLink()
                                        },
                                    )
                                }
                            },
                        )
                    },
                )
            }
        }.start()
    }

    private fun fetchCatalog(urlString: String): Result<StoreCatalog> = runCatching {
        val conn = (URL(urlString).openConnection() as HttpURLConnection).apply {
            connectTimeout = 12_000
            readTimeout = 15_000
            instanceFollowRedirects = true
            setRequestProperty("Accept", "application/json")
        }
        try {
            val code = conn.responseCode
            if (code !in 200..299) {
                error("Registry answered HTTP $code")
            }
            val buf = ByteArrayOutputStream()
            val chunk = ByteArray(8192)
            conn.inputStream.use { input ->
                var total = 0
                while (true) {
                    val n = input.read(chunk)
                    if (n < 0) break
                    total += n
                    if (total > MAX_CATALOG_BYTES) error("Catalog exceeds 512 KB limit")
                    buf.write(chunk, 0, n)
                }
            }
            val parsed = storeParse(buf.toString(Charsets.UTF_8.name()))
            parsed.error?.let { error(it) }
            parsed
        } finally {
            conn.disconnect()
        }
    }

    private fun renderCatalog(
        container: LinearLayout,
        url: String,
        cat: StoreCatalog,
        onSwitchToLink: () -> Unit = {},
    ) {
        val accent = OperatorUi.identityAccent(this, by)
        container.addView(
            TextView(this).apply {
                text = cat.title
                textSize = 17f
                typeface = Type.bold
                setTextColor(Palette.now.ink)
            },
        )
        if (cat.description.isNotBlank()) {
            container.addView(
                TextView(this).apply {
                    text = cat.description
                    textSize = 13f
                    setTextColor(Palette.now.sub)
                    setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 6))
                },
            )
        }
        container.addView(
            TextView(this).apply {
                text = url
                textSize = 11.5f
                typeface = Type.mono
                setTextColor(Palette.now.sub)
                setPadding(0, 0, 0, OperatorUi.dp(context, 6))
            },
        )
        if (cat.apps.isEmpty()) {
            container.addView(
                TextView(this).apply {
                    text = "No installable packages were listed in this catalog."
                    textSize = 13.5f
                    setTextColor(Palette.now.sub)
                    setPadding(0, OperatorUi.dp(context, 12), 0, 0)
                },
            )
            return
        }
        if (upgradeResource != null) {
            val matching = cat.apps.filter { matchesUpgradeTarget(it) }
            if (matching.isEmpty()) {
                val pkgLabel = upgradeName ?: upgradeAuthority ?: "this package"
                container.addView(
                    OperatorUi.card(this, topMarginDp = 8).apply {
                        addView(
                            TextView(this@OfferingActivity).apply {
                                text = "No matching entry for $pkgLabel in this registry"
                                textSize = 15f
                                typeface = Type.bold
                                setTextColor(Palette.now.ink)
                            },
                        )
                        addView(
                            TextView(this@OfferingActivity).apply {
                                text = "Switch to the Link / QR tab to paste or scan a newer offering link for $pkgLabel, or point Registry at a catalog that publishes it."
                                textSize = 13f
                                setTextColor(Palette.now.sub)
                                setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 10))
                            },
                        )
                        addView(
                            OperatorUi.primaryButton(this@OfferingActivity, "Paste or scan offering link", fill = accent) {
                                onSwitchToLink()
                            },
                        )
                    },
                )
                return
            }
            for (app in matching) {
                container.addView(storeAppCard(app, accent, isUpgradeMatch = true))
            }
            return
        }
        for (app in cat.apps) {
            container.addView(storeAppCard(app, accent, isUpgradeMatch = false))
        }
    }

    private fun matchesUpgradeTarget(app: StoreApp): Boolean {
        val wantAuth = upgradeAuthority
        if (wantAuth != null) {
            val parsed = runCatching { uniffi.rhtn_ffi.packageOfferingRead(app.offering) }.getOrNull()
            if (parsed != null && parsed.authority.trim().equals(wantAuth, ignoreCase = true)) {
                return true
            }
        }
        val wantName = upgradeName
        return wantName != null && app.name.trim().equals(wantName, ignoreCase = true)
    }

    private fun storeAppCard(app: StoreApp, accent: Int, isUpgradeMatch: Boolean = false): LinearLayout {
        val card = OperatorUi.card(
            this,
            accentBorder = if (isUpgradeMatch) accent else null,
            topMarginDp = 10,
            bottomMarginDp = 2,
        )
        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(
                TextView(this@OfferingActivity).apply {
                    text = app.name
                    textSize = 16.5f
                    typeface = Type.bold
                    setTextColor(Palette.now.ink)
                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                },
            )
            if (isUpgradeMatch) {
                val installedImg = upgradeImage
                val sameDigest = !installedImg.isNullOrBlank() && app.image.isNotBlank() && app.image == installedImg
                val badgeLabel = when {
                    sameDigest -> "Same digest"
                    !installedImg.isNullOrBlank() && app.image.isNotBlank() -> "Update available"
                    else -> "Matching package"
                }
                val badgeColor = if (sameDigest) Palette.CROWN_GOLD else accent
                addView(
                    OperatorUi.pill(
                        this@OfferingActivity,
                        badgeLabel,
                        fg = badgeColor,
                        border = badgeColor,
                    ),
                )
            }
            if (app.category.isNotBlank()) {
                addView(OperatorUi.pill(this@OfferingActivity, app.category))
            }
            if (app.status.isNotBlank()) {
                addView(
                    OperatorUi.pill(
                        this@OfferingActivity,
                        app.status,
                        fg = Palette.CROWN_GOLD,
                        border = Palette.CROWN_GOLD,
                    ),
                )
            }
        }
        card.addView(headerRow)

        if (app.tagline.isNotBlank()) {
            card.addView(
                TextView(this).apply {
                    text = app.tagline
                    textSize = 13.5f
                    setTextColor(Palette.now.muted)
                    setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 8))
                },
            )
        }

        val metaParts = mutableListOf<String>()
        if (app.roles.isNotEmpty()) metaParts.add("Roles: ${app.roles.joinToString(", ")}")
        if (app.budgetSummary.isNotBlank()) metaParts.add(app.budgetSummary)
        if (metaParts.isNotEmpty()) {
            card.addView(
                TextView(this).apply {
                    text = metaParts.joinToString("\n")
                    textSize = 12f
                    typeface = Type.mono
                    setTextColor(Palette.now.sub)
                    setPadding(0, 0, 0, OperatorUi.dp(context, 8))
                },
            )
        }

        if (app.description.isNotBlank() || app.templates.isNotEmpty()) {
            val extra = TextView(this).apply {
                val lines = mutableListOf<String>()
                if (app.description.isNotBlank()) lines.add(app.description)
                if (app.templates.isNotEmpty()) lines.add("Templates: ${app.templates.joinToString(", ")}")
                if (app.utilities.isNotEmpty()) lines.add("Device utilities: ${app.utilities.joinToString(", ")}")
                if (app.image.isNotBlank()) lines.add("Image: ${app.image}")
                text = lines.joinToString("\n\n")
                textSize = 12.5f
                setTextColor(Palette.now.sub)
                setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 8))
                visibility = View.GONE
            }
            val more = TextView(this).apply {
                text = "More details ▸"
                textSize = 12.5f
                typeface = Type.bold
                setTextColor(Palette.now.sub)
                setPadding(0, OperatorUi.dp(context, 2), 0, OperatorUi.dp(context, 6))
                isClickable = true
                isFocusable = true
                setOnClickListener {
                    val opening = extra.visibility != View.VISIBLE
                    extra.visibility = if (opening) View.VISIBLE else View.GONE
                    text = if (opening) "More details ▾" else "More details ▸"
                }
            }
            card.addView(more)
            card.addView(extra)
        }

        val btnLabel = if (upgradeResource != null) {
            "Review & upgrade ${app.name}"
        } else {
            "Review & install ${app.name}"
        }
        card.addView(
            OperatorUi.primaryButton(this, btnLabel, fill = accent) {
                openReview(app.offering)
            },
        )
        return card
    }

    private fun openReview(offeringLink: String) {
        val next = Intent(this, OfferingActivity::class.java)
            .putExtra("by", by)
            .putExtra("offering", offeringLink)
        targetAt?.let { next.putExtra(EXTRA_TARGET_AT, it) }
        upgradeResource?.let { next.putExtra(EXTRA_UPGRADE_RESOURCE, it) }
        upgradeAuthority?.let { next.putExtra(EXTRA_UPGRADE_AUTHORITY, it) }
        upgradeName?.let { next.putExtra(EXTRA_UPGRADE_NAME, it) }
        upgradePort?.let { next.putExtra(EXTRA_UPGRADE_PORT, it) }
        upgradeImage?.let { next.putExtra(EXTRA_UPGRADE_IMAGE, it) }
        @Suppress("DEPRECATION")
        startActivityForResult(next, REVIEW_REQUEST)
    }

    // ---- Mode 2: Untrusted Offering Review & Target Node Selection ----

    private fun showReview(link: String) {
        val g = Screen.gutter(this)
        val accent = OperatorUi.identityAccent(this, by)
        answer = TextView(this).apply {
            textSize = 13f
            setTextColor(Palette.now.warn)
            setPadding(0, OperatorUi.dp(context, 8), 0, 0)
        }
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 14), g, OperatorUi.dp(context, 36))
        }
        val pageTitle = if (upgradeResource != null) "Upgrade package" else "Install package"
        setContentView(Screen.pinnedPage(this, pageTitle, body))

        val o = runCatching { uniffi.rhtn_ffi.packageOfferingRead(link) }.getOrElse {
            val msg = offeringUnread((it as? uniffi.rhtn_ffi.Refused.Reason)?.reason ?: "${it.message}")
            body.addView(
                OperatorUi.card(this, accentBorder = Palette.now.warn).apply {
                    addView(
                        TextView(this@OfferingActivity).apply {
                            text = msg
                            textSize = 14f
                            setTextColor(Palette.now.ink)
                        },
                    )
                },
            )
            return
        }

        val offered = Offered(o.name, o.image, o.authority, o.port, o.manifest)
        val shown = offeringShown(offered)
        val summary = manifestSummary(o.manifest)

        // 1. Distributor claim card
        body.addView(
            OperatorUi.card(this, accentBorder = accent, topMarginDp = 4).apply {
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = o.name
                        textSize = 18f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                    },
                )
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "Distributor claim — review what this package declares before installing."
                        textSize = 12.5f
                        setTextColor(Palette.now.warn)
                        setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 8))
                    },
                )
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "Image: ${o.image}"
                        textSize = 12f
                        typeface = Type.mono
                        setTextColor(Palette.now.sub)
                    },
                )
            },
        )

        // 2. Structured manifest capabilities card
        body.addView(
            OperatorUi.card(this, topMarginDp = 10).apply {
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = "What this package declares"
                        textSize = 14.5f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                        setPadding(0, 0, 0, OperatorUi.dp(context, 6))
                    },
                )
                val facts = mutableListOf<String>()
                if (summary.roles.isNotEmpty()) facts.add("Roles: ${summary.roles.joinToString(", ")}")
                if (summary.hostVersions.isNotEmpty()) facts.add("Host API: ${summary.hostVersions.joinToString(", ")}")
                summary.storageBudget?.let { facts.add("Storage limit: $it") }
                summary.logBudget?.let { facts.add("Log retention: $it") }
                summary.rateBudget?.let { facts.add("Rate limit: $it") }
                summary.mediaPort?.let { facts.add("Media port: $it") }
                if (summary.mediaEndpoints.isNotEmpty()) facts.add("External media: ${summary.mediaEndpoints.joinToString(", ")}")
                if (summary.mediaMembers) facts.add("Member-to-member streaming: declared")
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = if (facts.isEmpty()) "No structured manifest fields parsed — inspect raw manifest below." else facts.joinToString("\n")
                        textSize = 13f
                        setTextColor(Palette.now.muted)
                        setPadding(0, 0, 0, OperatorUi.dp(context, 8))
                    },
                )
                val rawView = TextView(this@OfferingActivity).apply {
                    text = o.manifest.trimEnd()
                    textSize = 11.5f
                    typeface = Type.mono
                    setTextColor(Palette.now.muted)
                    setTextIsSelectable(true)
                    setPadding(OperatorUi.dp(context, 10), OperatorUi.dp(context, 8), OperatorUi.dp(context, 10), OperatorUi.dp(context, 8))
                    background = OperatorUi.roundedBg(Palette.now.ground, Palette.now.rule, OperatorUi.dp(context, 6), OperatorUi.dp(context, 1))
                    visibility = View.GONE
                }
                val rawToggle = TextView(this@OfferingActivity).apply {
                    text = "Raw manifest ▸"
                    textSize = 12f
                    typeface = Type.bold
                    setTextColor(Palette.now.sub)
                    setPadding(0, OperatorUi.dp(context, 2), 0, OperatorUi.dp(context, 4))
                    isClickable = true
                    isFocusable = true
                    setOnClickListener {
                        val opening = rawView.visibility != View.VISIBLE
                        rawView.visibility = if (opening) View.VISIBLE else View.GONE
                        text = if (opening) "Raw manifest ▾" else "Raw manifest ▸"
                    }
                }
                addView(rawToggle)
                addView(rawView)
            },
        )

        val enrolled = OperatorStore.instances(this, by).filter { it.at.isNotBlank() }
        if (enrolled.isEmpty()) {
            body.addView(
                OperatorUi.card(this, topMarginDp = 10).apply {
                    addView(
                        TextView(this@OfferingActivity).apply {
                            text = shown.nowhere
                            textSize = 14f
                            setTextColor(Palette.now.ink)
                        },
                    )
                    addView(
                        OperatorUi.secondaryButton(this@OfferingActivity, "Open Operator screen") {
                            startActivity(Intent(this@OfferingActivity, OperatorActivity::class.java).putExtra("by", by))
                            finish()
                        },
                    )
                },
            )
            return
        }

        // 3. Target node picker (resolving live subnet aliases and showing the
        // default selection immediately) + collapsible authority/port overrides
        val mySubnets = Gateway.subnets(by)
        val nodeLabels = enrolled.map { inst ->
            val host = hostOf(inst.at).ifEmpty { inst.at }
            val subnetName = when {
                inst.unassigned -> "Unassigned node"
                inst.subnet != null -> mySubnets.firstOrNull { it.id.hex() == inst.subnet }
                    ?.alias?.takeIf { it.isNotBlank() }
                    ?: inst.label.takeIf { it.isNotBlank() }
                    ?: "subnet ${inst.subnet.take(8)}…"
                else -> mySubnets.firstOrNull { it.rank.root }
                    ?.alias?.takeIf { it.isNotBlank() }
                    ?: inst.label.takeIf { it.isNotBlank() }
                    ?: "Your subnet"
            }
            "$subnetName ($host)"
        }
        val explicitUpgrade = upgradeResource?.let { res ->
            OperatorStore.HostedPackage(
                resource = res,
                authority = upgradeAuthority ?: shown.authority,
                name = upgradeName ?: o.name,
                installed = true,
                port = upgradePort.orEmpty(),
                image = upgradeImage.orEmpty(),
            )
        }
        var upgradeTarget: OperatorStore.HostedPackage? = explicitUpgrade

        var selectedNodeIdx = targetAt
            ?.let { t -> enrolled.indexOfFirst { it.at == t } }
            ?.takeIf { it >= 0 }
            ?: 0
        val authority = OperatorUi.input(
            this,
            hint = "authority",
            value = explicitUpgrade?.authority?.ifBlank { shown.authority } ?: shown.authority,
            mono = true,
        )
        val port = OperatorUi.input(
            this,
            hint = "Auto (leave blank to pick free port)",
            value = explicitUpgrade?.port?.ifBlank { shown.port } ?: shown.port,
            numeric = true,
        )
        val advBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            addView(
                TextView(this@OfferingActivity).apply {
                    text = shown.authorityLabel
                    textSize = 12.5f
                    setTextColor(Palette.now.sub)
                    setPadding(0, OperatorUi.dp(context, 8), 0, 0)
                },
            )
            addView(authority)
            addView(
                TextView(this@OfferingActivity).apply {
                    text = shown.portLabel
                    textSize = 12.5f
                    setTextColor(Palette.now.sub)
                },
            )
            addView(port)
        }
        val advToggle = TextView(this).apply {
            val portLabelShown = port.text.toString().ifBlank { "auto" }
            text = "Authority & port (${authority.text} : $portLabelShown) ▸"
            textSize = 12.5f
            typeface = Type.bold
            setTextColor(Palette.now.sub)
            setPadding(0, OperatorUi.dp(context, 10), 0, OperatorUi.dp(context, 4))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                val opening = advBox.visibility != View.VISIBLE
                advBox.visibility = if (opening) View.VISIBLE else View.GONE
                text = if (opening) {
                    "Authority & port ▾"
                } else {
                    val p = port.text.toString().ifBlank { "auto" }
                    "Authority & port (${authority.text} : $p) ▸"
                }
            }
        }
        fun refreshAdvSummary() {
            if (advBox.visibility != View.VISIBLE) {
                val p = port.text.toString().ifBlank { "auto" }
                advToggle.text = "Authority & port (${authority.text} : $p) ▸"
            }
        }

        val modeBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val mintedHint = TextView(this).apply {
            textSize = 12f
            setTextColor(Palette.now.sub)
            setPadding(0, OperatorUi.dp(context, 8), 0, 0)
        }
        lateinit var continueBtn: TextView

        fun syncModeUi() {
            val t = upgradeTarget
            if (t != null) {
                if (t.port.isNotBlank()) port.setText(t.port)
                if (t.authority.isNotBlank()) authority.setText(t.authority)
                refreshAdvSummary()
                mintedHint.text = "Reuses existing resource identity (${t.resource.take(12)}…) so member links, permissions, and storage stay intact."
                continueBtn.text = "Continue to upgrade"
            } else {
                port.setText(shown.port)
                authority.setText(shown.authority)
                refreshAdvSummary()
                mintedHint.text = shown.minted
                continueBtn.text = "Continue to confirm"
            }
        }

        fun renderExplicitUpgradeBanner(target: OperatorStore.HostedPackage) {
            modeBox.removeAllViews()
            val sameImage = target.image.isNotBlank() && target.image == o.image
            modeBox.addView(
                TextView(this).apply {
                    text = buildString {
                        append("Upgrading existing ${target.displayName()} (${target.resource.take(12)}…).")
                        if (sameImage) {
                            append("\nNote: this node is already running this exact image digest; continuing will reinstall it in place.")
                        }
                    }
                    textSize = 12.5f
                    setTextColor(if (sameImage) Palette.now.warn else accent)
                    setPadding(0, OperatorUi.dp(context, 8), 0, OperatorUi.dp(context, 2))
                },
            )
        }

        var probeSeq = 0
        fun probeSelectedNode() {
            if (explicitUpgrade != null) {
                renderExplicitUpgradeBanner(explicitUpgrade)
                syncModeUi()
                return
            }
            val chosenAt = enrolled.getOrNull(selectedNodeIdx)?.at ?: return
            val seq = ++probeSeq
            upgradeTarget = null
            modeBox.removeAllViews()
            syncModeUi()
            Thread {
                val actsRes = Provision.exchange(by, chosenAt, "GET", "/node/acts", null)
                val pkgsRes = Provision.exchange(by, chosenAt, "GET", "/node/packages", null)
                val all = OperatorStore.parseHostedPackages(
                    actsJson = actsRes.getOrNull(),
                    packagesText = pkgsRes.getOrNull(),
                )
                val matches = OperatorStore.matchingInstalled(all, o.authority)
                runOnUiThread {
                    if (isFinishing || isDestroyed || seq != probeSeq) return@runOnUiThread
                    modeBox.removeAllViews()
                    if (matches.isEmpty()) {
                        upgradeTarget = null
                        syncModeUi()
                        return@runOnUiThread
                    }
                    modeBox.addView(
                        TextView(this@OfferingActivity).apply {
                            text = "Already installed on this node"
                            textSize = 13f
                            typeface = Type.bold
                            setTextColor(Palette.now.ink)
                            setPadding(0, OperatorUi.dp(context, 10), 0, OperatorUi.dp(context, 4))
                        },
                    )
                    val group = RadioGroup(this@OfferingActivity).apply {
                        orientation = RadioGroup.VERTICAL
                    }
                    matches.forEachIndexed { idx, pkg ->
                        val sameDigest = pkg.image.isNotBlank() && pkg.image == o.image
                        val rb = RadioButton(this@OfferingActivity).apply {
                            id = View.generateViewId()
                            text = buildString {
                                append("Upgrade existing ${pkg.displayName()} (${pkg.resource.take(12)}…) — keeps data & permissions")
                                if (sameDigest) append(" [same version]")
                            }
                            textSize = 13f
                            setTextColor(Palette.now.ink)
                            setOnClickListener {
                                upgradeTarget = pkg
                                syncModeUi()
                            }
                        }
                        group.addView(rb)
                        if (idx == 0) {
                            group.check(rb.id)
                            upgradeTarget = pkg
                        }
                    }
                    val freshRb = RadioButton(this@OfferingActivity).apply {
                        id = View.generateViewId()
                        text = "Install as a new separate instance — fresh ID & storage"
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        setOnClickListener {
                            upgradeTarget = null
                            syncModeUi()
                        }
                    }
                    group.addView(freshRb)
                    modeBox.addView(group)
                    syncModeUi()
                }
            }.start()
        }

        lateinit var nodePicker: OperatorUi.PickerControl
        nodePicker = OperatorUi.PickerControl(this, nodeLabels[selectedNodeIdx]) {
            if (nodeLabels.size <= 1 || explicitUpgrade != null) return@PickerControl
            AlertDialog.Builder(this)
                .setTitle("Install on node")
                .setSingleChoiceItems(nodeLabels.toTypedArray(), selectedNodeIdx) { dialog, which ->
                    selectedNodeIdx = which
                    nodePicker.setText(nodeLabels[which])
                    dialog.dismiss()
                    probeSelectedNode()
                }
                .setNegativeButton("Cancel", null)
                .show()
        }

        body.addView(
            OperatorUi.card(this, topMarginDp = 10).apply {
                addView(
                    TextView(this@OfferingActivity).apply {
                        text = if (explicitUpgrade != null) "Target node" else "Install on node"
                        textSize = 14f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                        setPadding(0, 0, 0, OperatorUi.dp(context, 4))
                    },
                )
                addView(nodePicker.view)
                addView(modeBox)
                addView(advToggle)
                addView(advBox)
                addView(mintedHint)
            },
        )

        continueBtn = OperatorUi.primaryButton(this, "Continue to confirm", fill = accent) {
            val chosen = enrolled.getOrNull(selectedNodeIdx)?.at ?: enrolled.first().at
            go(
                offered,
                chosen,
                authority.text.toString().trim(),
                port.text.toString().trim(),
                upgradeTarget,
            )
        }
        body.addView(continueBtn)
        body.addView(answer)
        probeSelectedNode()
    }

    private fun go(
        o: Offered,
        at: String,
        authority: String,
        port: String,
        upgrade: OperatorStore.HostedPackage? = null,
    ) {
        val resourceId = upgrade?.resource ?: Gateway.mintResource()
        when (val going = offeringInstall(o, at, Gateway.keyhash(by), resourceId, authority, port)) {
            is Going.Refused -> answer.text = going.words
            is Going.Install -> {
                val next = Intent(this, ActActivity::class.java)
                    .putExtra("by", by)
                    .putExtra("at", at)
                    .putExtra("act", going.act)
                    .putExtra("query", going.query)
                if (upgrade != null) {
                    next.putExtra(ActActivity.EXTRA_UPGRADE_LABEL, upgrade.displayName())
                }
                setResult(RESULT_OK)
                startActivity(next)
                finish()
            }
        }
    }
}
