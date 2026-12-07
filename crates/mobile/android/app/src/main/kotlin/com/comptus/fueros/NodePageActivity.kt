package com.comptus.fueros

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import uniffi.rhtn_shell.FrameGoing
import uniffi.rhtn_shell.actBounced
import uniffi.rhtn_shell.hostOf

/**
 * **Screen 4B: The isolated frame presenting a node's own administration page**
 * (PRD-12, `infra-client-requirements.md` §8.3).
 *
 * Isolation guarantees remain enforced by [Frames.node] and [Frames.wall]:
 * zero JavaScript, zero bridge, no local file/content access, no persistent
 * storage, single origin, and every act link bounces natively to [ActActivity].
 */
class NodePageActivity : Activity() {
    companion object {
        /** Optional path (and query) on the node's own page, e.g. `/?resource=<hex>`. */
        const val EXTRA_PATH = "path"
    }

    private lateinit var by: String
    private var at: String = ""
    private var origin: String = ""
    private var currentUrl: String = ""
    private var webView: WebView? = null
    private lateinit var loadingBar: ProgressBar
    private var needsRefresh = false
    private var destroyed = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by") ?: run {
            Diag.warn("nodepage.opened", "why" to "no identity named")
            finish()
            return
        }
        val target = intent.getStringExtra("at")
        if (target.isNullOrBlank()) {
            val empty = TextView(this).apply {
                setPadding(48, 48, 48, 48)
                setTextColor(Palette.now.ink)
                text = "No node was named."
            }
            setContentView(Screen.pinnedPage(this, "Node", empty))
            return
        }
        this.at = target
        this.origin = "http://$target"
        val initialPath = intent.getStringExtra(EXTRA_PATH)
            ?.takeIf { it.startsWith("/") && !it.startsWith("//") }
            ?: "/"
        this.currentUrl = "$origin$initialPath"

        val label = OperatorStore.instances(this, by)
            .firstOrNull { it.at == target }
            ?.label
            ?.takeIf { it.isNotBlank() }
            ?: hostOf(target).ifEmpty { target }

        val d = resources.displayMetrics.density
        fun dp(v: Int) = (v * d).toInt()

        val storeBtn = TextView(this).apply {
            text = "+ Apps"
            textSize = 13f
            typeface = Type.bold
            setTextColor(Palette.RAIL_INK)
            setPadding(dp(10), dp(6), dp(10), dp(6))
            background = OperatorUi.roundedBg(
                fill = 0x26FFFFFF,
                stroke = 0x55FFFFFF,
                radiusPx = dp(6),
                strokePx = dp(1),
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { marginEnd = dp(8) }
            isClickable = true
            isFocusable = true
            setOnClickListener {
                needsRefresh = true
                startActivity(
                    Intent(this@NodePageActivity, OfferingActivity::class.java)
                        .putExtra("by", by)
                        .putExtra(OfferingActivity.EXTRA_TARGET_AT, at),
                )
            }
        }
        val refreshBtn = TextView(this).apply {
            text = "↻"
            textSize = 20f
            typeface = Type.bold
            setTextColor(Palette.RAIL_INK)
            setPadding(dp(8), dp(2), dp(8), dp(2))
            contentDescription = "Refresh"
            isClickable = true
            isFocusable = true
            setOnClickListener {
                webView?.let { go(it, origin, currentUrl) }
            }
        }

        loadingBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            isIndeterminate = true
            visibility = View.VISIBLE
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(3),
            )
        }
        val notice = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Palette.now.chrome)
            setPadding(dp(14), dp(7), dp(14), dp(7))
            addView(
                TextView(this@NodePageActivity).apply {
                    textSize = 11.5f
                    typeface = Type.mono
                    setTextColor(Palette.now.sub)
                    text = "${hostOf(target).ifEmpty { target }} · read-only view (actions confirm natively)"
                },
            )
        }
        val wv = frame(origin)
        webView = wv
        val inner = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(notice)
            addView(loadingBar)
            addView(wv)
        }
        setContentView(
            Screen.pinnedPage(
                this,
                label,
                inner,
                scrollable = false,
                trailing = listOf(storeBtn, refreshBtn),
            ),
        )
    }

    override fun onResume() {
        super.onResume()
        if (needsRefresh) {
            needsRefresh = false
            webView?.let { go(it, origin, currentUrl) }
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        val wv = webView
        if (wv != null && wv.canGoBack()) {
            wv.goBack()
            return
        }
        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun frame(origin: String): WebView = WebView(this).apply {
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
        ).apply { weight = 1f }
        setBackgroundColor(Palette.now.ground)
        Frames.node(this)
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView,
                request: WebResourceRequest,
            ): Boolean {
                val going = request.url.toString()
                val bounced = actBounced(going)
                if (bounced != null) {
                    val (name, query) = bounced
                    needsRefresh = true
                    startActivity(
                        Intent(this@NodePageActivity, ActActivity::class.java)
                            .putExtra("by", by)
                            .putExtra("at", at)
                            .putExtra("act", name)
                            .putExtra("query", query),
                    )
                    return true
                }
                if (Frames.nodeGoing(origin, going, bounced = false) == FrameGoing.INSIDE) {
                    go(view, origin, going)
                    return true
                }
                view.post {
                    android.widget.Toast.makeText(
                        view.context,
                        "That link leaves this node, so the frame blocked it.",
                        android.widget.Toast.LENGTH_SHORT,
                    ).show()
                }
                return true
            }

            override fun shouldInterceptRequest(
                view: WebView,
                request: WebResourceRequest,
            ): android.webkit.WebResourceResponse {
                val url = request.url.toString()
                if (!request.method.equals("GET", ignoreCase = true) ||
                    Frames.nodeGoing(origin, url, bounced = false) != FrameGoing.INSIDE
                ) {
                    return android.webkit.WebResourceResponse(
                        "text/plain",
                        "utf-8",
                        403,
                        "Forbidden",
                        mapOf("X-Content-Type-Options" to "nosniff"),
                        java.io.ByteArrayInputStream(ByteArray(0)),
                    )
                }
                val path = url.removePrefix(origin).ifEmpty { "/" }
                val fetched = Provision.exchange(by, at, "GET", path, null)
                return fetched.fold(
                    onSuccess = { body ->
                        android.webkit.WebResourceResponse(
                            "text/html",
                            "utf-8",
                            200,
                            "OK",
                            mapOf(
                                "X-Content-Type-Options" to "nosniff",
                                "Content-Security-Policy" to "default-src 'self' 'unsafe-inline'; script-src 'none'",
                            ),
                            java.io.ByteArrayInputStream(body.toByteArray(Charsets.UTF_8)),
                        )
                    },
                    onFailure = {
                        android.webkit.WebResourceResponse(
                            "text/plain",
                            "utf-8",
                            502,
                            "Bad Gateway",
                            mapOf("X-Content-Type-Options" to "nosniff"),
                            java.io.ByteArrayInputStream(ByteArray(0)),
                        )
                    },
                )
            }
        }
        val framed = this
        Frames.wall(
            onUnsupported = {
                if (!destroyed) {
                    loadingBar.visibility = View.GONE
                    framed.loadDataWithBaseURL(
                        origin,
                        "<!DOCTYPE html><html><body style=\"font:15px system-ui;padding:1.2rem;background:#15171b;color:#e8eaef\">" +
                            "<h3>Frame isolation unavailable</h3><p>This device's WebView does not support proxy isolation, so the node's administration page was not loaded.</p></body></html>",
                        "text/html",
                        "utf-8",
                        null,
                    )
                }
            },
        ) { if (!destroyed) go(framed, origin, currentUrl) }
    }

    private fun go(view: WebView, origin: String, url: String) {
        currentUrl = url
        val path = url.removePrefix(origin).ifEmpty { "/" }
        runOnUiThread { if (!destroyed) loadingBar.visibility = View.VISIBLE }
        Thread {
            val page = Provision.exchange(by, at, "GET", path, null)
            runOnUiThread {
                if (destroyed) return@runOnUiThread
                loadingBar.visibility = View.GONE
                val html = page.getOrElse {
                    "<!DOCTYPE html><html><body style=\"font:15px system-ui;padding:1.2rem;background:#15171b;color:#e8eaef\">" +
                        "<h3>Could not reach node</h3><p>" +
                        android.text.TextUtils.htmlEncode(it.message ?: "The node did not answer.") +
                        "</p></body></html>"
                }
                view.loadDataWithBaseURL("$origin$path", html, "text/html", "utf-8", null)
            }
        }.start()
    }

    override fun onDestroy() {
        if (at.isNotEmpty()) runCatching { WebStorage.getInstance().deleteOrigin("http://$at") }
        android.webkit.CookieManager.getInstance().removeAllCookies(null)
        destroyed = true
        super.onDestroy()
    }
}
