package com.comptus.fueros

import android.annotation.SuppressLint
import android.app.Activity
import android.os.Bundle
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.TextView
import uniffi.rhtn_shell.actBounced
import uniffi.rhtn_shell.FrameGoing

/**
 * **The frame the node's own pages are presented in** (PRD-12,
 * `infra-client-requirements.md` §8.3).
 *
 * §8.3 divides the surface and gives the client this half: "a node
 * develops and serves its own administration pages; a client provides the
 * frame they are presented in". The node serves its own because §8.3
 * expects third-party implementations of both roles, and a surface agreed
 * between them would constrain what either may build.
 *
 * **Why the frame has to be isolated.** A seized node serving a hostile
 * page must reach nothing on the device that still holds the seed (design
 * §18.1, §23.3) — and the node cannot assert that isolation, because it is
 * the party the isolation is against. So it is asserted here:
 *
 *  - **No script.** The node's pages carry none by design: they are text,
 *    tables and plain forms. Refusing script is therefore free, and it is
 *    the single largest thing a hostile page would want.
 *  - **No bridge.** Nothing is published into the page with
 *    `addJavascriptInterface`, which is the one mechanism by which a page
 *    could call into this process at all.
 *  - **No local reach.** File and content access are off, so a page
 *    cannot name `file://` and read what this app holds.
 *  - **No storage.** Nothing the page leaves behind outlives the screen.
 *  - **One origin.** Navigation away from the instance's own address is
 *    refused rather than followed, so a page cannot carry the frame
 *    somewhere else and trade on having been opened from here.
 *
 * **What it is not.** This is containment of a page, not of the operator's
 * judgment: a node they enrolled is a node they chose to trust with their
 * delegation, and §10 is explicit that a compromised node can impersonate
 * its subordinates to every resource they use. The frame limits what a
 * page reaches on *this device*.
 */
class NodePageActivity : Activity() {
    /**
     * **The identity this screen acts for**, named by whoever opened it
     * [restructure step 4, 2026-11-14]: never read from the focus here,
     * so a screen opened for one identity cannot act for another.
     */
    private lateinit var by: String

    private var at: String = ""

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by") ?: run {
            Diag.warn("nodepage.opened", "why" to "no identity named")
            finish()
            return
        }
        val at = intent.getStringExtra("at")
        if (at.isNullOrBlank()) {
            setContentView(
                TextView(this).apply {
                    setPadding(48, 48, 48, 48)
                    text = "No node was named."
                },
            )
            return
        }
        val origin = "http://$at"
        this.at = at

        val bar = TextView(this).apply {
            textSize = 12f
            typeface = Type.mono
            setTextColor(Palette.now.sub)
            setPadding(24, 12, 24, 8)
            text = "$at — the node's own page, in a frame with no reach into this device"
        }
        val inner = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(bar)
            addView(frame(origin))
        }
        // the page the node serves scrolls inside the web view, and the
        // bars are this frame's to keep clear of ([`Screen`])
        setContentView(Screen.pinnedPage(this, at, inner, scrollable = false))
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun frame(origin: String): WebView = WebView(this).apply {
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
        ).apply { weight = 1f }
        // **the frame itself is [Frames.node]**, which the
        // instrumentation run applies to a real `WebView` of its own: one
        // definition, so a test cannot pass while this screen drifts.
        // **It shuts more than this screen used to**: file-URL access and
        // window opening were left at their defaults here while the
        // resource frame refused them, which was an inconsistency and not
        // a decision [2026-11-08].
        Frames.node(this)
        webViewClient = object : WebViewClient() {
            /**
             * **One origin.** The instance's own address and nothing else:
             * a page is free to say `href="https://elsewhere"`, and this
             * frame simply does not go.
             */
            override fun shouldOverrideUrlLoading(
                view: WebView,
                request: WebResourceRequest,
            ): Boolean {
                val going = request.url.toString()
                // **an act bounces out of the frame to this client**
                // [author, 2026-11-02]: the page carries no form, because
                // a form cannot reach the surface, a socket behind the
                // machine's ssh, nor the key an act on the machine
                // needs (`infra-client-requirements.md` §8.3). So each
                // act is a link in this scheme, and **what rides in it is
                // a hint**: `ActActivity` fills a field the person
                // confirms, and the page makes nothing happen.
                val bounced = actBounced(going)
                if (bounced != null) {
                    val (name, query) = bounced
                    startActivity(
                        android.content.Intent(
                            this@NodePageActivity,
                            ActActivity::class.java,
                        ).putExtra("by", by)
                            .putExtra("at", at)
                            .putExtra("act", name)
                            .putExtra("query", query),
                    )
                    return true
                }
                // **a page of this instance's own is fetched by this
                // client and handed to the frame**, since the surface is
                // a socket behind the machine's ssh and the frame's
                // engine reaches nothing ([go]).
                // **The decision is [Frames.nodeGoing]'s**, so the
                // instrumentation run can ask the same question this
                // answers rather than standing in for this client
                // [2026-11-08]
                if (Frames.nodeGoing(origin, going, bounced = false) == FrameGoing.INSIDE) {
                    go(view, origin, going)
                    return true
                }
                view.post {
                    android.widget.Toast.makeText(
                        view.context,
                        "that page is not this node's, so the frame did not go",
                        android.widget.Toast.LENGTH_SHORT,
                    ).show()
                }
                return true
            }
        }
        // **this engine fetches nothing at all**: the page is handed to
        // it, so the wall behind it is shut whole ([Frames.wall])
        val framed = this
        Frames.wall { if (!destroyed) go(framed, origin, "$origin/") }
    }

    private var destroyed = false


    /**
     * **Show one page of the instance's own** [author, 2026-11-27]: read
     * over the machine's ssh by the kernel, as every exchange with the
     * surface is ([Gateway.surface]), and handed to the frame under the
     * instance's origin, so a link inside it comes back through
     * [Frames.nodeGoing] and is read the same way. The engine itself
     * fetches nothing.
     *
     * Where the node does not answer, what the kernel said of it is shown
     * as text: the machine not reached, or up with no node at its socket.
     */
    private fun go(view: WebView, origin: String, url: String) {
        val path = url.removePrefix(origin).ifEmpty { "/" }
        Thread {
            val page = Provision.exchange(by, at, "GET", path, null)
            runOnUiThread {
                if (destroyed) return@runOnUiThread
                val html = page.getOrElse {
                    "<p>" + android.text.TextUtils.htmlEncode(it.message ?: "the node did not answer") + "</p>"
                }
                view.loadDataWithBaseURL("$origin$path", html, "text/html", "utf-8", null)
            }
        }.start()
    }

    override fun onDestroy() {
        // **nothing the page left behind outlives the screen** — under the
        // instance's own origin, since a resource's storage under its own
        // ([Frames.origin]) is the resource's to keep [2026-11-15]
        if (at.isNotEmpty()) runCatching { WebStorage.getInstance().deleteOrigin("http://$at") }
        android.webkit.CookieManager.getInstance().removeAllCookies(null)
        destroyed = true
        super.onDestroy()
    }
}
