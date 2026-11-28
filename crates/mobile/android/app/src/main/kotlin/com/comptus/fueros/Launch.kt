package com.comptus.fueros

import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.SecureRandom
import uniffi.rhtn_ffi.Exchange
import uniffi.rhtn_ffi.Header
import uniffi.rhtn_ffi.ProviderTransport
import uniffi.rhtn_ffi.launchCreate
import uniffi.rhtn_ffi.launchDestroy
import uniffi.rhtn_ffi.launchProviderAsn
import uniffi.rhtn_ffi.launchProviders
import uniffi.rhtn_ffi.launchRegions
import uniffi.rhtn_ffi.launchRegistryDefault
import uniffi.rhtn_ffi.launchRunnerVersion
import uniffi.rhtn_ffi.launchSizes
import uniffi.rhtn_ffi.launchStanding
import uniffi.rhtn_ffi.launchTokenPage
import uniffi.rhtn_ffi.launchTokenWalkthrough
import uniffi.rhtn_ffi.launchUserData

/**
 * **H1: launching an instance at a hosting provider** (`light-client-
 * requirements.md` §10; `infra-client-requirements.md` §8.2, §8.3; PRD-11).
 *
 * The composition — the token, the configuration, the once-run script —
 * and the provider adapters are the kernel's (`rhtn-launch`, across the
 * boundary as `launch*`), the same code the desktop's `rhtn node launch`
 * runs. What is this shell's is the one thing the kernel cannot do on a
 * phone: the HTTPS exchange, over the system's trust roots, through the
 * platform's own connection class ([HttpTransport]). This object holds no
 * key: the provider credential is the kernel's to keep (`Gateway.
 * providerCredentials`), carried in the backup under the identity. The
 * credential is a token the operator makes at the provider's own page
 * and pastes; the page and the steps there are the kernel's too.
 */
object Launch {
    /** The port the node serves on: `wire-format.md` §4.4's default. */
    const val QUIC_PORT = 7431

    /** The image's tag pulled unless another is named. */
    const val TAG_DEFAULT = "latest"

    /** Where the image is pulled from unless the operator names another. */
    val REGISTRY_DEFAULT: String get() = launchRegistryDefault()

    /** **The runner this client carries**, by the version its own
     *  `RUNNER_VERSION=` line names: what a machine launched from here is
     *  given, and what a machine's is compared against. */
    val RUNNER_VERSION: Int get() = launchRunnerVersion().toInt()

    /**
     * **Whether a port at the machine answers**, which is the half of
     * diagnosing a silent launch that belongs to the shell: a plain
     * connect, no request, nothing written.
     *
     * It is here and not in the kernel because the kernel holds no
     * network of its own (`rhtn_launch`), and what it is *for* is in
     * `rhtn_launch::silence`: a machine answering ssh with no node is a
     * machine whose node did not start, and that is worth saying rather
     * than waiting out.
     */
    fun reachable(host: String, port: Int, millis: Int = 4_000): Boolean =
        runCatching {
            java.net.Socket().use { s ->
                s.connect(java.net.InetSocketAddress(host, port), millis)
                true
            }
        }.getOrDefault(false)

    /**
     * **What to tell the operator about a silence**
     * (`rhtn_launch::silence`): the lines, from what was reached and how
     * long it has been.
     */
    fun silence(
        ssh: Boolean,
        surface: Boolean,
        waitedSecs: Long,
        gaveUp: Boolean,
        host: String,
        provider: String,
        id: String,
    ): List<String> =
        runCatching {
            uniffi.rhtn_ffi.launchSilence(
                ssh, surface, waitedSecs.toULong(), gaveUp, host, provider, id,
            )
        }.getOrElse { listOf("$host did not answer: ${it.message}") }

    /** The label the instance is remembered under afterwards. */
    fun silenceLabel(ssh: Boolean, surface: Boolean, waitedSecs: Long, gaveUp: Boolean): String =
        runCatching {
            uniffi.rhtn_ffi.launchSilenceLabel(ssh, surface, waitedSecs.toULong(), gaveUp)
        }.getOrDefault("launched, not enrolled")

    /** What a machine's own record of its first boot comes to. */
    data class Boot(
        /** What to tell the operator. */
        val lines: List<String>,
        /** Whether it failed for good: nothing more is coming unless it is run again. */
        val failed: Boolean,
        /** The label the instance is remembered under. */
        val label: String,
    )

    /**
     * **How a launched machine's first boot stands, read from the machine**
     * [author, 2026-11-28] (`rhtn_launch::silence::boot`): its own
     * one-line record, over its ssh, as the identity that launched it. So
     * a node that did not start is said with the step that failed and
     * what it printed, and nobody is handed a command. Null where the
     * machine was not reached or keeps no record.
     */
    fun boot(by: String, at: String, provider: String, id: String): Boot? {
        val record = Gateway.machineSaid(by, at, uniffi.rhtn_ffi.launchBootStatusCommand(), 20) ?: return null
        val said = runCatching { uniffi.rhtn_ffi.launchBootSaid(record, at, provider, id) }.getOrNull() ?: return null
        return Boot(said.lines, said.failed, said.label)
    }

    /** Start a machine's first boot again; whether the machine took the ask. */
    fun bootAgain(by: String, at: String): Boolean =
        Gateway.machineSaid(by, at, uniffi.rhtn_ffi.launchBootRetryCommand(), 20) != null

    /**
     * **What a provider's refusal says of the token itself**, where it is
     * one (`rhtn_launch::credential_said`): no longer accepted, or not
     * allowing the act. Null for any other refusal, which is shown as the
     * provider worded it.
     */
    fun credentialSaid(refusal: String?): String? =
        refusal?.let { runCatching { uniffi.rhtn_ffi.launchCredentialSaid(it) }.getOrNull() }

    /** How long a first boot may reasonably take, in seconds. */
    fun firstBootSeconds(): Long =
        runCatching { uniffi.rhtn_ffi.launchFirstBootSeconds().toLong() }.getOrDefault(240L)

    /** A fresh enrolment token: 32 random bytes as 64 hex digits, written
     *  into the instance's configuration and never sent ([Provision]). */
    fun token(): String {
        val b = ByteArray(32).also { SecureRandom().nextBytes(it) }
        return b.joinToString("") { "%02x".format(it) }
    }

    /** The once-run script, composed by the kernel.
     *
     *  **With the operator's own way in** [author, 2026-10-31]: the
     *  `authorized_keys` line this identity derives, so the machine takes
     *  a key that comes back with the phrase ([Gateway.hostControlPublicKey]).
     *  Given none, the machine takes no key and the only shell is the
     *  provider's console. */
    fun userData(
        by: String,
        operatorMaterialHex: String,
        token: String,
        registry: String = REGISTRY_DEFAULT,
        tag: String = TAG_DEFAULT,
        sshPublicLine: String? = Gateway.hostControlPublicKey(by),
        runnerRestrictedLine: String? = Gateway.hostRunnerAuthorizedLine(by),
        /** The machine's own host key, where a node is moved to it. */
        hostKey: uniffi.rhtn_ffi.HostKey? = null,
    ): String = launchUserData(
        operatorMaterialHex,
        token,
        registry,
        tag,
        sshPublicLine,
        runnerRestrictedLine,
        hostKey,
    )

    /** What to launch: where, how big, from which registry. */
    data class Plan(
        val region: String,
        val size: String,
        val registry: String = REGISTRY_DEFAULT,
        val tag: String = TAG_DEFAULT,
    )

    data class Region(val slug: String, val name: String, val available: Boolean)

    data class Size(val slug: String, val memoryMb: Int, val vcpus: Int, val monthly: Double, val regions: List<String>)

    data class Launched(val id: String)

    data class Standing(val status: String, val ipv4: String?)

    /** One hosting provider, as this flow drives it. */
    interface Provider {
        val name: String

        /** The provider's autonomous system, for PRD-11's ordering. */
        val asn: Long

        /** The provider's own page where the operator makes a token. */
        val tokenPage: String

        /** The steps on that page, shown beside it. */
        val tokenWalkthrough: List<String>

        fun regions(credential: String): Result<List<Region>>

        fun sizes(credential: String): Result<List<Size>>

        fun launch(credential: String, plan: Plan, name: String, userData: String): Result<Launched>

        fun standing(credential: String, id: String): Result<Standing>

        fun destroy(credential: String, id: String): Result<Unit>
    }

    /** The providers the kernel drives, in the order a chooser lists them
     *  before PRD-11's ordering is applied. */
    fun providers(transport: ProviderTransport = HttpTransport()): List<Provider> =
        launchProviders().map { Bound(it, transport) }

    /** A provider bound to the kernel's adapter, over the given transport. */
    class Bound(private val key: String, private val transport: ProviderTransport) : Provider {
        override val name: String = key.replaceFirstChar { it.uppercase() }.let { if (it == "Digitalocean") "DigitalOcean" else it }
        override val asn: Long = launchProviderAsn(key)?.toLong() ?: 0L
        override val tokenPage: String = launchTokenPage(key) ?: ""
        override val tokenWalkthrough: List<String> = launchTokenWalkthrough(key)

        override fun regions(credential: String): Result<List<Region>> = runCatching {
            launchRegions(key, transport, credential).map { Region(it.slug, it.name, it.available) }
        }

        override fun sizes(credential: String): Result<List<Size>> = runCatching {
            launchSizes(key, transport, credential).map {
                Size(it.slug, it.memoryMb.toInt(), it.vcpus.toInt(), it.monthly, it.regions)
            }
        }

        override fun launch(credential: String, plan: Plan, name: String, userData: String): Result<Launched> = runCatching {
            Launched(launchCreate(key, transport, credential, plan.region, plan.size, plan.registry, plan.tag, name, userData))
        }

        override fun standing(credential: String, id: String): Result<Standing> = runCatching {
            val s = launchStanding(key, transport, credential, id)
            Standing(if (s.active) "active" else s.status, s.ipv4)
        }

        override fun destroy(credential: String, id: String): Result<Unit> = runCatching {
            launchDestroy(key, transport, credential, id)
        }
    }

    /**
     * **The platform's HTTPS, as the kernel drives it**: one request, the
     * status and the body back, and a request that did not complete
     * answered as status 0 with the failure's words, which is how the
     * kernel's `Transport` reads it. `base` lets a test point a provider at
     * a socket of its own.
     */
    class HttpTransport(private val base: String? = null) : ProviderTransport {
        override fun exchange(method: String, url: String, headers: List<Header>, body: String?): Exchange =
            runCatching {
                val target = base?.let { b -> url.replace(Regex("^https?://[^/]+"), b) } ?: url
                val c = URL(target).openConnection() as HttpURLConnection
                c.requestMethod = method
                c.connectTimeout = 15_000
                c.readTimeout = 30_000
                headers.forEach { c.setRequestProperty(it.name, it.value) }
                if (body != null) {
                    c.doOutput = true
                    c.outputStream.use { it.write(body.toByteArray()) }
                }
                val status = c.responseCode
                val stream = if (status in 200..299) c.inputStream else c.errorStream
                val text = stream?.use { s ->
                    val out = ByteArrayOutputStream()
                    s.copyTo(out)
                    out.toString("UTF-8")
                } ?: ""
                Exchange(status.toUShort(), text)
            }.getOrElse { Exchange(0u, it.message ?: it.javaClass.simpleName) }
    }
}
