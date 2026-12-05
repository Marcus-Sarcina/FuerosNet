package com.comptus.fueros

import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import uniffi.rhtn_shell.frameEngineStatus
import uniffi.rhtn_shell.frameEscape
import uniffi.rhtn_shell.frameMaxBody
import uniffi.rhtn_shell.frameNames
import uniffi.rhtn_shell.frameRefused
import uniffi.rhtn_shell.frameUndelivered
import uniffi.rhtn_model.ResourcePage as Page
import uniffi.rhtn_model.ResourceAnswer

/**
 * **The one place a resource frame's engine can send anything**
 * (`light-client-requirements.md` §8) [author, 2026-11-25].
 *
 * The engine ([Engine]) is given one proxy for everything it would fetch,
 * and this is it: a listener on this device's own loopback that takes a
 * request for a framed resource's origin, carries it to that resource
 * through the kernel and the node that serves it, and answers every other
 * request with a refusal. So a page reaches its own resource and nothing
 * else by construction, whichever way its markup or its code asks — there
 * is no second route for the engine to take.
 *
 * **And only that origin's own page may ask for it** ([crossed]). Two
 * frames are answered here at once, and a request is answered as the
 * identity its frame was opened as; so one the engine says came from
 * another origin, or does not say came from this one, is refused before
 * any resource is asked.
 *
 * **Only this app's engine may ask.** A port on the loopback is open to
 * every app on the device, and a request here is answered as the member.
 * So each carries a secret minted when this process starts, which the
 * engine is told when the proxy challenges it ([Engine]) and nothing else
 * on the device holds: a request without it is refused before it is read
 * further.
 *
 * **What reaches the engine of an answer** is what the desktop's frame is
 * given (`rhtn_desktop::frame::served`): the status, the declared type and
 * charset, the page's own policy and the body. Every other header stops
 * here.
 */
object Carrier {

    /** Whom a framed resource is asked as, and through which node. */
    class Serving(
        val resource: String,
        val by: String,
        val node: String,
        /** The page already in hand, served to the first load of its path. */
        @Volatile var first: Pair<String, Page>?,
        /** **Where an ask goes**: an answer to a page's own request that
         *  is a question for the person is the screen's to put, and never
         *  the page's to read (`light-client-requirements.md` §8.1). */
        val asked: ((ResourceAnswer) -> Unit)? = null,
    )

    // **the names every shell's frame shares are `rhtn_shell::frame`'s**
    private val names = frameNames()

    /** The methods a frame carries. */
    val METHODS: List<String> = names.methods

    /** The header naming why the kernel carried nothing, as `rhtn.request` reads it. */
    val CARRIED: String = names.carried

    /** The header marking an answer whose type was not declared. */
    val UNDECLARED: String = names.undeclared

    /** The name the engine presents the secret under. */
    const val USER: String = "kernel"

    /** The most one request's head and body may be, the message bound of
     *  `wire-format.md` §11 (`rhtn_shell::frame::MAX_BODY`). */
    private val MOST: Int = frameMaxBody().toInt()

    private val serving = ConcurrentHashMap<String, Serving>()

    /** Bounded worker pool for loopback proxy requests so a burst of page
     *  subresources cannot spawn unbounded OS threads. */
    private val workers = Executors.newFixedThreadPool(8) { r ->
        Thread(r, "fueros-carried").apply { isDaemon = true }
    }

    /** Minted once a process, and told to nothing but this app's engine. */
    val secret: String by lazy {
        ByteArray(24).also { SecureRandom().nextBytes(it) }.joinToString("") { "%02x".format(it) }
    }

    @Volatile
    private var bound: Int = 0

    /** Where the proxy listens, started at first need. */
    @Synchronized
    fun port(): Int {
        if (bound != 0) return bound
        val server = ServerSocket(0, 64, InetAddress.getByName("127.0.0.1"))
        bound = server.localPort
        Thread({
            while (true) {
                val socket = runCatching { server.accept() }.getOrNull() ?: return@Thread
                workers.execute {
                    runCatching { one(socket) }
                    runCatching { socket.close() }
                }
            }
        }, "fueros-carrier").start()
        return bound
    }

    /** Begin answering a resource's origin, as the identity and node its screen named. */
    fun serve(s: Serving) {
        serving[Frames.host(s.by, s.resource)] = s
    }

    /** Stop answering it: the screen that framed it is gone. When [expected]
     *  is supplied, only that exact registration is removed so a closing
     *  activity never tears down a newer instance for the same origin. */
    fun stop(by: String, resource: String, expected: Serving? = null) {
        val key = Frames.host(by, resource)
        if (expected == null) {
            serving.remove(key)
        } else {
            serving.remove(key, expected)
        }
    }

    /** One request as this proxy reads it. */
    data class Asked(
        val method: String,
        /** The host named, lower-cased, with no port. */
        val host: String,
        val path: String,
        val type: String?,
        val length: Int,
        /** Where the engine says the request came from, against where it goes (`Sec-Fetch-Site`). */
        val site: String? = null,
        /** What the engine says the request is for (`Sec-Fetch-Mode`, `Sec-Fetch-Dest`). */
        val mode: String? = null,
        val dest: String? = null,
        /** The origin the engine names as asking, where it names one (`Origin`). */
        val origin: String? = null,
        /** Optional HTTP `Range` request header for byte-range media seeking. */
        val range: String? = null,
    )

    /** What the engine presents when it holds the secret. */
    fun credential(): String =
        "Basic " + java.util.Base64.getEncoder().encodeToString("$USER:$secret".toByteArray())

    /**
     * **Read a request's head**, or nothing where it is not one this proxy
     * takes: a method, an absolute `http://host/path` target, and the
     * headers that say how long its body is, what type it declares and
     * what it presents. A tunnel (`CONNECT`) and any other scheme are not
     * read at all.
     */
    fun read(head: String): Asked? {
        val lines = head.split("\r\n")
        val first = lines.firstOrNull()?.split(" ") ?: return null
        if (first.size != 3) return null
        val target = first[1]
        if (!target.startsWith("http://")) return null
        val rest = target.removePrefix("http://")
        val slash = rest.indexOf('/')
        val authority = (if (slash < 0) rest else rest.substring(0, slash)).lowercase()
        val path = if (slash < 0) "/" else rest.substring(slash)
        val host = authority.removeSuffix(":80")
        if (host.isEmpty() || host.contains(':') || host.contains('@')) return null
        var type: String? = null
        var length = 0
        var site: String? = null
        var mode: String? = null
        var dest: String? = null
        var origin: String? = null
        var range: String? = null
        for (line in lines.drop(1)) {
            val colon = line.indexOf(':')
            if (colon <= 0) continue
            val value = line.substring(colon + 1).trim()
            when (line.substring(0, colon).trim().lowercase()) {
                "content-type" -> type = value
                "content-length" -> length = value.toIntOrNull()?.takeIf { it in 0..MOST } ?: return null
                // a body whose length is not said is not one this reads
                "transfer-encoding" -> return null
                // said twice is said by somebody else: the engine says each once
                "sec-fetch-site" -> site = if (site == null) value.lowercase() else return null
                "sec-fetch-mode" -> mode = if (mode == null) value.lowercase() else return null
                "sec-fetch-dest" -> dest = if (dest == null) value.lowercase() else return null
                "origin" -> origin = if (origin == null) value.lowercase() else return null
                "range" -> range = if (range == null) value else return null
            }
        }
        return Asked(first[0].uppercase(), host, path, type, length, site, mode, dest, origin, range)
    }

    /**
     * **Why a request is not this origin's own page asking, or nothing
     * where it is.** The engine marks every request with where it came
     * from against where it goes, and a page cannot write or remove the
     * mark. What is carried is a request the origin's own page made
     * (`same-origin`), and the screen's own load of the page, which no
     * page made (`none`). One with no mark is not carried: nothing here
     * can tell whose it is. And where the engine names the asking origin,
     * it is this one.
     */
    fun crossed(a: Asked): String? = when {
        a.site == null -> "unmarked"
        a.site != "same-origin" && a.site != "none" -> a.site
        a.origin != null && a.origin != "http://${a.host}" -> "another origin"
        else -> null
    }

    /** What a request's head presents to the proxy, whatever else it is. */
    fun presented(head: String): String? = head.split("\r\n").drop(1).firstNotNullOfOrNull { line ->
        val colon = line.indexOf(':')
        if (colon > 0 && line.substring(0, colon).trim().equals("proxy-authorization", ignoreCase = true)) {
            line.substring(colon + 1).trim()
        } else {
            null
        }
    }

    /** Why a request is not carried, or nothing where it is. */
    fun refused(method: String, path: String): String? = frameRefused(method, path)

    /** Percent-encoding for a header value, as `decodeURIComponent` reads it. */
    fun escape(s: String): String = frameEscape(s)

    private fun message(status: Int, headers: List<Pair<String, String>>, body: ByteArray): ByteArray {
        val reason = when (status) {
            200 -> "OK"
            204 -> "No Content"
            206 -> "Partial Content"
            403 -> "Forbidden"
            407 -> "Proxy Authentication Required"
            416 -> "Range Not Satisfiable"
            else -> if (status in 200..299) "OK" else "Answered"
        }
        val head = StringBuilder("HTTP/1.1 $status $reason\r\n")
        for ((name, value) in headers) head.append(name).append(": ").append(value).append("\r\n")
        head.append("content-length: ${body.size}\r\ncache-control: no-store\r\nconnection: close\r\n\r\n")
        return head.toString().toByteArray(Charsets.ISO_8859_1) + body
    }

    /** **An answer that carried nothing**, said as text and named in [CARRIED]. */
    fun notCarried(why: String): ByteArray = message(
        502,
        listOf(
            "content-type" to "text/plain; charset=utf-8",
            "x-content-type-options" to "nosniff",
            CARRIED to escape(why),
        ),
        "$why\n".toByteArray(Charsets.UTF_8),
    )

    /** **The proxy's own refusals**: no secret, or nothing this proxy answers for. */
    fun challenge(): ByteArray = message(
        407,
        listOf("proxy-authenticate" to "Basic realm=\"kernel\""),
        ByteArray(0),
    )

    /** What a request for anything but a framed resource gets. */
    fun elsewhere(): ByteArray = message(403, emptyList(), ByteArray(0))

    /** Parse a single HTTP byte range (`bytes=start-end`, `bytes=start-`, or
     *  `bytes=-suffix`) against [total], returning an inclusive `(start, end)`
     *  pair or `null` when unsatisfiable / unsupported. */
    private fun sliceRange(header: String, total: Int): Pair<Int, Int>? {
        val spec = header.trim().removePrefix("bytes=").takeIf { header.trim().startsWith("bytes=") } ?: return null
        if (spec.contains(',')) return null
        val dash = spec.indexOf('-')
        if (dash < 0 || total <= 0) return null
        val loStr = spec.substring(0, dash).trim()
        val hiStr = spec.substring(dash + 1).trim()
        return if (loStr.isEmpty()) {
            val suffix = hiStr.toIntOrNull()?.takeIf { it > 0 } ?: return null
            val start = (total - suffix).coerceAtLeast(0)
            start to (total - 1)
        } else {
            val start = loStr.toIntOrNull()?.takeIf { it in 0 until total } ?: return null
            val end = if (hiStr.isEmpty()) {
                total - 1
            } else {
                hiStr.toIntOrNull()?.takeIf { it >= start }?.coerceAtMost(total - 1) ?: return null
            }
            start to end
        }
    }

    /** **One page as the engine is given it**: its declared type and
     *  nothing guessed, its own policy, and its body (sliced to 206 Partial
     *  Content when the engine asks for a byte range on a 200 response). */
    fun page(p: Page, range: String? = null): ByteArray {
        val headers = mutableListOf<Pair<String, String>>()
        val media = p.media
        if (media != null) {
            // text with no charset declared is read as UTF-8, as this app
            // has always handed it to an engine: left unsaid, the engine
            // would guess an older encoding [found on GXV, 2026-11-25]
            val charset = p.charset ?: "utf-8".takeIf { media.startsWith("text/") }
            headers += "content-type" to (charset?.let { "$media; charset=$it" } ?: media)
        } else {
            headers += "content-type" to "application/octet-stream"
            headers += UNDECLARED to "1"
        }
        headers += "x-content-type-options" to "nosniff"
        val csp = p.policy?.replace("\r", " ")?.replace("\n", " ") ?: "script-src 'none'"
        headers += "content-security-policy" to csp
        val status = frameEngineStatus(p.httpStatus).toInt()
        if (range != null && status == 200) {
            val bounds = sliceRange(range, p.body.size)
            return if (bounds != null) {
                val (start, end) = bounds
                headers += "accept-ranges" to "bytes"
                headers += "content-range" to "bytes $start-$end/${p.body.size}"
                message(206, headers, p.body.copyOfRange(start, end + 1))
            } else {
                headers += "content-range" to "bytes */${p.body.size}"
                message(416, headers, ByteArray(0))
            }
        }
        return message(status, headers, p.body)
    }

    /** **Whether an answer is an ask**: delivered, read, and a question
     *  for the person in place of a page. */
    fun asks(a: ResourceAnswer?): Boolean =
        a != null && a.status == 0uL && a.unreadable == null && a.ask != null

    /** **What a page gets of a request answered with an ask**: nothing.
     *  The question is the person's, and what follows it is the screen's
     *  to show. */
    fun asking(): ByteArray = message(204, emptyList(), ByteArray(0))

    /** What the kernel's answer comes to, for the engine. */
    fun answered(a: ResourceAnswer?, range: String? = null): ByteArray {
        if (a == null) return notCarried("the kernel did not carry the request")
        frameUndelivered(a.status, a.unreadable, a.page != null)?.let { return notCarried(it) }
        return page(a.page ?: return notCarried("the resource answered with nothing"), range)
    }

    private fun one(socket: Socket) {
        socket.soTimeout = 30_000
        val input = socket.getInputStream()
        val out = socket.getOutputStream()
        val head = head(input) ?: return
        // **the secret first**: without it nothing else of the request is
        // acted on, whoever on this device sent it
        if (presented(head) != credential()) {
            out.write(challenge())
            return
        }
        // a tunnel, another scheme, a body of no stated length: not read
        val asked = read(head)
        if (asked == null) {
            out.write(elsewhere())
            return
        }
        // **from this origin's own page, or not carried**: before any
        // resource is looked for, so what is refused is the same whether
        // or not a frame of the host asked is open
        crossed(asked)?.let { why ->
            Diag.event(
                "carrier.crossed",
                "why" to why, "mode" to asked.mode, "dest" to asked.dest,
                "method" to asked.method, "framed" to (serving[asked.host] != null),
            )
            out.write(elsewhere())
            return
        }
        val s = serving[asked.host]
        if (s == null) {
            out.write(elsewhere())
            return
        }
        val body = ByteArray(asked.length)
        var got = 0
        while (got < body.size) {
            val n = input.read(body, got, body.size - got)
            if (n < 0) return
            got += n
        }
        refused(asked.method, asked.path)?.let {
            out.write(notCarried(it))
            return
        }
        if (asked.method == "GET") {
            val first = s.first
            if (first != null && first.first == asked.path) {
                s.first = null
                out.write(page(first.second, asked.range))
                return
            }
        }
        val carried = Gateway.requestAs(
            s.by, s.node, s.resource, asked.method, asked.path,
            asked.type.takeIf { asked.length > 0 },
            body.takeIf { asked.length > 0 },
        )
        // **an ask is put by the screen that framed the page**, whichever
        // request of the page's it answered; with no screen to put it,
        // the page is told nothing came, as before
        val put = s.asked
        if (asks(carried) && put != null) {
            out.write(asking())
            carried?.let(put)
            return
        }
        out.write(answered(carried, asked.range))
    }

    /** A request's head, up to and without its `\r\n\r\n` terminator, or nothing. */
    private fun head(input: InputStream): String? {
        val bytes = ByteArrayOutputStream()
        var state = 0
        while (bytes.size() < 65_536) {
            val c = input.read()
            if (c < 0) return null
            bytes.write(c)
            state = when {
                state == 0 && c == '\r'.code -> 1
                state == 1 && c == '\n'.code -> 2
                state == 2 && c == '\r'.code -> 3
                state == 3 && c == '\n'.code -> 4
                c == '\r'.code -> 1
                else -> 0
            }
            if (state == 4) return bytes.toString("ISO-8859-1").removeSuffix("\r\n\r\n")
        }
        return null
    }
}
