package com.comptus.fueros

import android.content.Context
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import uniffi.rhtn_shell.frameLabel
import uniffi.rhtn_shell.FrameGoing
import uniffi.rhtn_shell.frameEngineStatus
import uniffi.rhtn_shell.frameNodeGoing
import uniffi.rhtn_shell.frameResourceGoing

/**
 * **The two frames this app puts somebody else's markup in**, in one place
 * so a test can hold the same code the screens use (PRD-12, RSC-58).
 *
 * **Extracted rather than copied** [2026-11-08]. These settings are the
 * whole of what isolates a resource's page and a node's own pages from the
 * device: a test asserting a *copy* of them would pass while the screens
 * drifted, which is worse than no test. So [resource] and [node] are
 * applied by `ResourceActivity` and `NodePageActivity` and by
 * `FrameIsolationTest` on a real `WebView`, and there is one definition of
 * each.
 *
* **Two frames and not one**, because the two differ in a way that
 * matters: a node's own pages are *served* by the instance and load from
 * its origin with no script ever, while a resource's page lives in an
 * origin of its own that this shell mints for the resource, reaches that
 * one resource through the kernel, keeps storage of its own, and runs
 * script only where the page declared it and the person allowed it
 * (`light-client-requirements.md` §8) [author, 2026-11-15]. Folding them
 * together would mean either giving a node's pages a bridge or taking a
 * resource's own storage away. **And two engines** [author, 2026-11-25]:
 * the node's page stays in the system's, which runs none of its code; a
 * resource's page is in one this app ships ([Engine]), because only that
 * one can be told to offer a page no way out but this app.
 *
 * What neither permits, in both: a bridge into this app, file or content
 * access, a load from anywhere but its own origin.
 */
object Frames {

    /**
     * **A resource's origin as one identity opens it, minted here**
     * (`light-client-requirements.md` §8): a name no network resolves, so
     * the page is same-origin with its own resource and nothing else, its
     * storage is its own, and a load to it reaches the kernel and not a
     * socket. **One per identity and resource** [author, 2026-11-26]:
     * what a page stored as one identity is not there as another.
     */
    fun origin(by: String, resource: String): String = "http://${host(by, resource)}"

    /**
     * **The name that origin goes by**: one label under `localhost`, a
     * name every engine holds to be this device and no network resolves.
     * The label is a digest of the identity and the resource, so the page
     * reads neither from its own address; and it is one label, so each
     * origin is a site to itself and nothing an engine keeps by site — a
     * cookie set for the name above — is shared by two of them. The
     * engine reaches it through [Carrier] alone ([Engine]); it has no
     * port, so the origin is the same at every start and what a page
     * stored under it is still there.
     */
    // the label is `rhtn_shell::frame`'s, as every shell's is; the name
    // round it is this engine's
    fun host(by: String, resource: String): String = frameLabel(by, resource) + ".localhost"

    /**
     * **Where a frame's engine is sent with everything it would fetch for
     * itself: nowhere** [found on GXV, WebView 157, 2026-11-24]. A load
     * the engine offers the screen's client is carried or refused there,
     * but a page has ways out that are never offered: a socket, from a
     * window or a worker; a transport over datagrams; a link that only
     * asks for a connection to be opened ahead of use. Each reached a
     * listener outside. So the engine is given a proxy for all of it, and
     * the proxy is a port of this device's own that nothing may listen on.
     */
    const val NOWHERE: String = "127.0.0.1:1"

    /**
     * **Put the wall behind the system engine's frames, and then go on**
     * ([NOWHERE]). The node's own page is the one frame left on that
     * engine, so `through` names the origin it is served from and
     * everything else the engine would fetch goes nowhere, this device's
     * own loopback with the rest. `then` runs on the main thread once the
     * engine has taken it, which is when the frame may load. A resource's
     * page is in another engine altogether ([Engine]).
     */
    fun wall(through: String? = null, onUnsupported: (() -> Unit)? = null, then: () -> Unit) {
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        val supported = runCatching {
            WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)
        }.getOrDefault(false)
        if (!supported) {
            if (onUnsupported != null) {
                main.post(onUnsupported)
            } else {
                main.post(then)
            }
            return
        }
        val config = ProxyConfig.Builder()
            .addProxyRule(NOWHERE)
            .removeImplicitRules()
            .apply { through?.let { addBypassRule(it) } }
            .build()
        ProxyController.getInstance().setProxyOverride(config, { main.post(it) }, then)
    }

    /** The per-resource store of what the person allowed a page to run. */
    const val SCRIPT_STORE: String = "resource-script"

    /**
     * **Whether the person allowed this resource's pages to run their
     * code**: `true` or `false` once they decided, `null` before — and
     * null is what puts the question, once per resource.
     */
    fun scriptAllowed(context: Context, resource: String): Boolean? =
        runCatching {
            val prefs = context.getSharedPreferences(SCRIPT_STORE, Context.MODE_PRIVATE)
            if (prefs.contains(resource)) prefs.getBoolean(resource, false) else null
        }.getOrNull()

    /** The person's answer, kept for the resource. */
    fun allowScript(context: Context, resource: String, allowed: Boolean) {
        runCatching {
            context.getSharedPreferences(SCRIPT_STORE, Context.MODE_PRIVATE)
                .edit()
                .putBoolean(resource, allowed)
                .apply()
        }
    }

    /**
     * **Forget a resource on this device**: what its pages stored under
     * their origin as each of `identities`, and what the person allowed
     * them. Nothing of another resource is touched, which is what an
     * origin of its own is for.
     */
    fun forget(context: Context, resource: String, identities: List<String>) {
        runCatching {
            context.getSharedPreferences(SCRIPT_STORE, Context.MODE_PRIVATE)
                .edit()
                .remove(resource)
                .apply()
        }
        runCatching { Engine.forget(context, identities.map { host(it, resource) }) }
    }

    /**
     * **A node's own administration pages** (PRD-12;
     * `infra-client-requirements.md` §8.3): served by the instance, so
     * loads from its origin are the point and everything else is shut.
     *
     * The caller confines navigation to that one origin; these are the
     * settings, and the origin rule lives with the screen that knows what
     * the origin is.
     */
    fun node(web: WebView) {
        web.settings.apply {
            // the node's pages carry no script, so refusing it costs
            // nothing and is the strongest single thing this frame does
            javaScriptEnabled = false
            javaScriptCanOpenWindowsAutomatically = false
            domStorageEnabled = false
            databaseEnabled = false
            allowFileAccess = false
            allowContentAccess = false
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            setGeolocationEnabled(false)
            mediaPlaybackRequiresUserGesture = true
            // a page that could not be read at phone width would be one
            // the operator has to fight; §8.3 leaves the presentation here
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = true
            displayZoomControls = false
            // nothing is cached, so nothing of the node's state outlives
            // the screen on this device
            cacheMode = WebSettings.LOAD_NO_CACHE
        }
    }

    // **Where a frame goes, and the status its engine is given, are
    // `rhtn_shell::frame`'s** [author, 2026-11-29]: a load inside the
    // origin goes, an act a node's page bounces is carried out, and nothing
    // else does (PRD-12). Named here as the screens and the instrumentation
    // run have always called them.

    /** Where a node's frame will go. */
    fun nodeGoing(origin: String, going: String, bounced: Boolean): FrameGoing = frameNodeGoing(origin, going, bounced)

    /**
     * **Allow only the synthetic `data:` main-frame loads that
     * `WebView.loadDataWithBaseURL` dispatches through `shouldInterceptRequest`**
     * [found on GXV/MRK, WebView 158, 2026-12-08].
     *
     * Without this pass-through, a strict same-origin `shouldInterceptRequest`
     * intercepts WebView's internal `data:text/html;charset=utf-8;base64,` main
     * document request and replaces the node administration page with an empty
     * 403. Using a positive token counter (rather than a boolean cleared by
     * `onPageFinished`) avoids a race where an earlier load's `onPageFinished`
     * cancels a newly issued `loadDataWithBaseURL`. Any unsolicited `data:`
     * request (subframe, subresource, or page-triggered navigation once the
     * token is consumed) is still refused.
     */
    fun shouldPassThroughMainData(
        isForMainFrame: Boolean,
        scheme: String?,
        pendingMainDataLoads: java.util.concurrent.atomic.AtomicInteger,
    ): Boolean {
        if (!isForMainFrame || !scheme.equals("data", ignoreCase = true)) return false
        while (true) {
            val cur = pendingMainDataLoads.get()
            if (cur <= 0) return false
            if (pendingMainDataLoads.compareAndSet(cur, cur - 1)) return true
        }
    }

    /** The status the engine is given for an answer. */
    fun engineStatus(http: Int): Int = frameEngineStatus(http.coerceAtLeast(0).toUInt()).toInt()

    /** Where a resource's frame will go. */
    fun resourceGoing(origin: String, going: String): FrameGoing = frameResourceGoing(origin, going)

    /**
     * **What both frames must refuse**, named rather than left implicit:
     * the instrumentation run asserts each of these off on a real
     * `WebView` after the frame is applied, so an edit that flips one
     * fails rather than quietly widening what a page reaches.
     *
     * Pure, so a JVM test can hold the list even where it cannot hold a
     * `WebView`.
     */
    val SHUT_IN_BOTH: List<String> = listOf(
        "javaScriptCanOpenWindowsAutomatically",
        "databaseEnabled",
        "allowFileAccess",
        "allowContentAccess",
        "allowFileAccessFromFileURLs",
        "allowUniversalAccessFromFileURLs",
    )

    /**
     * **What a node's page refuses always, and a resource's page refuses
     * unless its author declared it and the person allowed it**: script,
     * and the storage that goes with a page that runs.
     */
    val SHUT_UNLESS_ALLOWED: List<String> = listOf(
        "javaScriptEnabled",
        "domStorageEnabled",
    )
}
