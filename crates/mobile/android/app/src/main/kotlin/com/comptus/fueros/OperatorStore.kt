package com.comptus.fueros

import android.content.Context

/**
 * **The operator's own records, stored in the kernel's `ClientStore`**:
 * the instances an identity launched or enrolled, the token each was given,
 * and the invitations it sent.
 */
object OperatorStore {

    /**
     * **One instance this operator administers**, as its record keeps
     * it: where it is, and the subnet it serves by the label it was
     * enrolled under (`light-client-requirements.md` §10). The list is
     * the shell's own state — an operator in several subnets runs one
     * instance in each, and nothing here infers an instance from a
     * position.
     */
    data class Instance(
        val at: String,
        /** The subnet it serves, hex, or null for the one under this
         *  operator's own key. Null too where it is [unassigned]. */
        val subnet: String?,
        val label: String,
        /** The provider it was launched at and its id there, where this
         *  client launched it (H1); blank where it was enrolled by hand. */
        val provider: String = "",
        val remoteId: String = "",
        /** The runner version this machine was given, where this client
         *  knows it: from its launch here, or from a refresh since; 1 for a
         *  machine launched here before the version was recorded, 0 where
         *  nothing says. */
        val runner: Int = 0,
        /**
         * **Serving no subnet** [author, 2026-11-21]: enrolled while its
         * operator rooted none and named none, so neither of its records
         * is signed. It stays so until its operator assigns it to a
         * subnet, from the Operator screen or as the answer to the
         * question every adoption it makes as patron asks while it holds
         * one [author, 2026-11-21] (`infra-client-requirements.md` §4.4);
         * nothing assigns it by where its operator happens to be.
         */
        val unassigned: Boolean = false,
        /** **What its records will name**, as its enrolment was told: the
         *  address published (blank where none was, and the anchor entry
         *  names [at]), and the provider's ASN and zone where the launch
         *  knew them. Kept so that the records an assignment signs later
         *  say what enrolment's would have [author, 2026-11-06]. */
        val endpoint: String = "",
        val asn: Long? = null,
        val zone: String = "",
    )

    /** The record's marker, in its seventh field, for an [Instance.unassigned]. */
    private const val SERVES_NONE = "none"

    /**
     * **An instance's record, read**: tab-separated, in the order
     * [Instance] declares its fields. Pure, for a JVM test.
     */
    fun parse(line: String): Instance {
        val parts = line.split('\t')
        return Instance(
            parts[0],
            parts.getOrNull(1)?.ifEmpty { null },
            parts.getOrElse(2) { parts[0] },
            parts.getOrElse(3) { "" },
            parts.getOrElse(4) { "" },
            runnerIn(line),
            parts.getOrNull(6) == SERVES_NONE,
            parts.getOrElse(7) { "" },
            parts.getOrNull(8)?.toLongOrNull(),
            parts.getOrElse(9) { "" },
        )
    }

    /** **An instance's record, written**: what [parse] reads back. */
    fun line(i: Instance): String = listOf(
        i.at,
        i.subnet ?: "",
        i.label,
        i.provider,
        i.remoteId,
        if (i.runner > 0) i.runner.toString() else "",
        if (i.unassigned) SERVES_NONE else "",
        i.endpoint,
        i.asn?.toString() ?: "",
        i.zone,
    ).joinToString("\t")

    /** Convert to the kernel's `rhtn_model.OperatorInstance` record. */
    private fun toModel(
        i: Instance,
        hostKey: String? = null,
        token: String? = null,
        visitedMs: Long = 0L,
    ): uniffi.rhtn_model.OperatorInstance = uniffi.rhtn_model.OperatorInstance(
        at = i.at,
        subnet = i.subnet,
        label = i.label,
        provider = i.provider,
        remoteId = i.remoteId,
        runner = i.runner.coerceAtLeast(0).toUInt(),
        unassigned = i.unassigned,
        endpoint = i.endpoint,
        asn = i.asn?.toULong(),
        zone = i.zone,
        hostKey = hostKey,
        token = token,
        visitedMs = visitedMs.coerceAtLeast(0L).toULong(),
    )

    /** Convert from the kernel's `rhtn_model.OperatorInstance` record. */
    private fun fromModel(m: uniffi.rhtn_model.OperatorInstance): Instance = Instance(
        at = m.at,
        subnet = m.subnet,
        label = m.label,
        provider = m.provider,
        remoteId = m.remoteId,
        runner = m.runner.toInt(),
        unassigned = m.unassigned,
        endpoint = m.endpoint,
        asn = m.asn?.toLong(),
        zone = m.zone,
    )

    /**
     * The instances this identity administers, from `ClientStore`.
     *
     * Excludes pre-remember host-key-only rows pinned while a newly launched
     * or move-target machine is still booting (before [remember] fills in
     * its label, provider, remote id, or subnet).
     */
    @Suppress("UNUSED_PARAMETER")
    fun instances(context: Context, by: String): List<Instance> =
        Gateway.operatorInstances(by)
            .map(::fromModel)
            .filterNot {
                it.label.isEmpty() &&
                    it.provider.isEmpty() &&
                    it.remoteId.isEmpty() &&
                    it.subnet == null &&
                    !it.unassigned
            }

    /** Keep `i`, in place of any record at the same address, inside `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun remember(context: Context, by: String, i: Instance) {
        Gateway.rememberOperatorInstance(by, toModel(i))
    }

    /**
     * **Atomically drop every trace of the instance at `at`**: removes its
     * `ClientStore` row (subnet, IP, host key, token, upkeep timestamp,
     * runner), clears matching invitations, withdraws any serving-node
     * agreement pointing at that host (`disagree`), detaches QUIC, cancels
     * reattach backoff, and closes cached SSH sessions.
     */
    @Suppress("UNUSED_PARAMETER")
    fun forget(context: Context, by: String, at: String) {
        Gateway.forgetOperatorInstance(by, at)
    }

    /** Pending enrolment token for `at`, from `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun tokenFor(context: Context, by: String, at: String): String? =
        Gateway.operatorToken(by, at)

    /** Remember a pending enrolment token on `at`'s row in `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun rememberToken(context: Context, by: String, at: String, token: String) {
        Gateway.setOperatorToken(by, at, token)
    }

    /** Clear the spent enrolment token on `at`'s row in `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun forgetToken(context: Context, by: String, at: String) {
        Gateway.setOperatorToken(by, at, null)
    }

    /** Last upkeep visit timestamp (ms) for `at`, from `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun visited(context: Context, by: String, at: String): Long =
        Gateway.operatorVisited(by, at)

    /** Record the last upkeep visit timestamp (ms) on `at`'s row in `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun markVisited(context: Context, by: String, at: String, clockMs: Long) {
        Gateway.setOperatorVisited(by, at, clockMs)
    }

    /** Last node address `who` (64-char hex) was invited to, from `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun invitedTo(context: Context, by: String, who: String): String? =
        Gateway.invitedTo(by, who)

    /** Record that `who` (64-char hex) was invited to `at` in `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun rememberInvited(context: Context, by: String, who: String, at: String) {
        Gateway.rememberInvited(by, who, at)
    }

    /**
     * **The instances an assignment is offered for** [author, 2026-11-21]:
     * every one serving no subnet, by the record's own flag, with an
     * address to reach it at. What the Operator screen offers to assign
     * and what an adoption as patron asks about, until none is left.
     * Pure, for a JVM test.
     */
    fun unassigned(instances: List<Instance>): List<Instance> =
        instances.filter { it.unassigned && it.at.isNotEmpty() }

    /**
     * **A node as an adoption carries it**: where members dial it, and the
     * keyhash it answers as, hex [author, 2026-11-22] — the member has no
     * other way to learn whose it is where it is further up the chain than
     * the patron.
     */
    data class Carried(val at: String, val node: String)

    /**
     * **The node an adoption about to be made carries to the member**, as
     * members dial it and whose it is, or null for none [author,
     * 2026-11-21]: *"auto-invite via the bluetooth channel during an
     * adoption into a subnet where a node already exists."* The kernel
     * carries it beside the intent and the member holds it as an
     * invitation once the adoption is recorded.
     *
     * **Only as patron, and its own node first**, answering as this
     * identity (`me`): the instance chosen at [Meet.Choice.SERVE_FROM],
     * else the newest record serving the subnet the adoption is into —
     * [Meet.Scope.OWN]'s being the one under this operator's own key, and
     * a record naming no subnet serving the one that key roots (`root`),
     * that line being its. An instance serving no subnet is nobody's to be
     * invited to.
     *
     * **Else the node this identity is itself served from there**
     * (`served`) [author, 2026-11-22]: a member is served from the nearest
     * infrastructure node on its patron chain (`light-client-requirements.md`
     * §4), so a patron with none of its own carries the one above it. Only
     * into a subnet already held: a new one has no node above it. Pure,
     * for a JVM test.
     */
    fun meetingNode(
        adopt: Meet.Adopt,
        scope: Meet.Scope?,
        serving: Meet.Serving?,
        instances: List<Instance>,
        me: String,
        root: String? = null,
        served: Carried? = null,
    ): Carried? {
        if (adopt != Meet.Adopt.THEM_UNDER_ME || scope == null) return null
        serving?.at?.let { return Carried(Meet.Serving.dialled(it), me) }
        val subnet = scope.id.takeIf { it.length == 64 }?.lowercase()
        if (subnet == null && scope != Meet.Scope.OWN) return null
        val rooted = root?.lowercase()
        instances
            .lastOrNull {
                val serves = it.subnet?.lowercase()
                !it.unassigned && it.at.isNotEmpty() && (serves == subnet || (serves == null && subnet != null && subnet == rooted))
            }
            ?.let { return Carried(Meet.Serving.dialled(it.at), me) }
        if (subnet == null) return null
        return served?.takeIf { it.at.isNotEmpty() && it.node.length == 64 }
    }

    /**
     * **The subnets an unassigned instance can be assigned to**: each one
     * this key holds a position in, the kernel signing on any such line,
     * once apiece. Neither [Meet.Scope.OWN] nor [Meet.Scope.INDIVIDUAL] is
     * a subnet with an id, so neither is offered; empty where none is
     * held, and a subnet then comes from an adoption. Pure, for a JVM test.
     */
    fun assignable(held: List<Meet.Scope>): List<Meet.Scope> =
        held.filter { it.id.length == 64 }.distinctBy { it.id }

    /** **`i`'s record once it serves `to`**: the subnet named, labelled
     *  as the chooser labels it, and no longer unassigned. */
    fun assigned(i: Instance, to: Meet.Scope): Instance =
        i.copy(subnet = to.id, unassigned = false, label = to.label())

    /**
     * **Assign the unassigned instance `i` to the subnet `to`** [author,
     * 2026-11-21], wherever the operator chose it: [Gateway.assign] signs
     * both records on that subnet's line and hands them over, and only
     * where the instance took both is its record rewritten as [assigned].
     * Anything short of that leaves it unassigned. Off the main thread:
     * it is several round trips.
     */
    fun assign(context: Context, by: String, i: Instance, to: Meet.Scope): Gateway.Placed {
        val placed = Gateway.assign(by, i.at, to.id, i.endpoint.ifEmpty { null }, i.asn, i.zone.ifEmpty { null })
        if (placed.taken) remember(context, by, assigned(i, to))
        return placed
    }

    /**
     * **The ssh host key held for the machine at `at`** [author,
     * 2026-11-27]: `ssh-ed25519 <base64>`, the one a launch minted for it
     * or the one it showed when first reached. Null where none is held,
     * which is a machine not yet reached from this device.
     */
    @Suppress("UNUSED_PARAMETER")
    fun hostKey(context: Context, by: String, at: String): String? =
        Gateway.operatorHostKey(by, at)

    /** Keep the host key the machine at `at` is known by, inside `ClientStore`. */
    @Suppress("UNUSED_PARAMETER")
    fun pinHostKey(context: Context, by: String, at: String, line: String) {
        Gateway.pinOperatorHostKey(by, at, line)
    }

    /**
     * **Record the runner a machine now has** against its instance in
     * `ClientStore`, so [Runner] knows when this client carries a newer one.
     */
    @Suppress("UNUSED_PARAMETER")
    fun recordRunner(context: Context, by: String, at: String, version: Int) {
        Gateway.setOperatorRunner(by, at, version)
    }

    /** The version a runner's answer names (`runner <n> <digest>`), or null. */
    fun runnerSaid(text: String): Int? =
        Regex("""(?m)^runner (\d+) [0-9a-f]{64}$""").find(text)?.groupValues?.get(1)?.toIntOrNull()

    /**
     * **The runner a record says its machine has**: the sixth field; else
     * 1 for a machine this client launched before it recorded one, which
     * is the runner those were given; else 0, not known. Pure, for a JVM
     * test.
     */
    fun runnerIn(line: String): Int {
        val parts = line.split('\t')
        return parts.getOrNull(5)?.toIntOrNull() ?: if (parts.getOrElse(3) { "" }.isNotEmpty()) 1 else 0
    }

    /** The runner the record for the instance at `at` says, or 0. */
    fun runnerOf(context: Context, by: String, at: String): Int {
        val inst = instances(context, by).firstOrNull { it.at == at } ?: return 0
        return if (inst.runner > 0) inst.runner else if (inst.provider.isNotEmpty()) 1 else 0
    }

    /**
     * **Which old records are this identity's**: those whose subnet (the
     * second tab-separated field) is one it holds, and those naming none.
     * Pure, so a JVM test holds it.
     */
    fun split(lines: List<String>, subnets: Set<String>): Pair<List<String>, List<String>> {
        val real = lines.filter { it.isNotBlank() }
        val taken = real.filter { line ->
            val s = line.split('\t').getOrNull(1).orEmpty()
            s.isEmpty() || s.lowercase() in subnets
        }
        return taken to (real - taken.toSet())
    }

    /** A resource package hosted on an operator's node, surfaced for direct admin and upgrade links. */
    data class HostedPackage(
        val resource: String,
        val authority: String,
        val name: String = "",
        val installed: Boolean = true,
        val port: String = "",
        val image: String = "",
    ) {
        fun displayName(): String = name.ifBlank { authority.ifBlank { resource.take(12) } }
    }

    /**
     * Installed packages on a node matching [authority] (case-insensitive),
     * used to offer an in-place upgrade instead of minting a duplicate instance.
     */
    fun matchingInstalled(packages: List<HostedPackage>, authority: String): List<HostedPackage> {
        val want = authority.trim()
        if (want.isEmpty()) return emptyList()
        return packages.filter { it.installed && it.authority.trim().equals(want, ignoreCase = true) }
    }

    /**
     * Parse hosted resource packages from `GET /node/acts` JSON (display name,
     * installed flag, hand-configured resources) merged with `GET /node/packages`
     * plain text (loopback port and current image digest). Pure Kotlin so JVM tests hold it.
     */
    fun parseHostedPackages(actsJson: String? = null, packagesText: String? = null): List<HostedPackage> {
        val fromActs = actsJson?.let { parseActsResources(it) }.orEmpty()
        val fromPkgs = packagesText?.let { parsePackagesList(it) }.orEmpty()
        if (fromActs.isEmpty()) return fromPkgs
        if (fromPkgs.isEmpty()) return fromActs
        val byRes = fromPkgs.associateBy { it.resource }
        val merged = fromActs.map { a ->
            val p = byRes[a.resource]
            if (p != null) {
                a.copy(
                    authority = a.authority.ifBlank { p.authority },
                    port = p.port.ifBlank { a.port },
                    image = p.image.ifBlank { a.image },
                )
            } else {
                a
            }
        }.toMutableList()
        val seen = merged.mapTo(HashSet()) { it.resource }
        for (p in fromPkgs) {
            if (seen.add(p.resource)) merged += p
        }
        return merged
    }

    /** Parse `package <64-hex> <container> <image> <addr> <authority>` lines from `GET /node/packages`. */
    fun parsePackagesList(text: String): List<HostedPackage> {
        val out = mutableListOf<HostedPackage>()
        val seen = HashSet<String>()
        for (raw in text.lineSequence()) {
            val line = raw.trim()
            if (!line.startsWith("package ")) continue
            val parts = line.split(Regex("""\s+"""), limit = 6)
            if (parts.size < 6) continue
            val res = parts[1].lowercase()
            if (res.length != 64 || !res.all { it in '0'..'9' || it in 'a'..'f' }) continue
            if (!seen.add(res)) continue
            val image = parts[3].trim()
            val port = parts[4].substringAfterLast(':', "")
                .takeIf { it.isNotEmpty() && it.all(Char::isDigit) }
                .orEmpty()
            out += HostedPackage(
                resource = res,
                authority = parts[5].trim(),
                installed = true,
                port = port,
                image = image,
            )
        }
        return out
    }

    /** Extract the `resources` entries from a `GET /node/acts` JSON declaration. */
    fun parseActsResources(json: String): List<HostedPackage> {
        val start = findTopLevelKey(json, "resources") ?: return emptyList()
        var i = skipWs(json, start)
        if (i >= json.length || json[i] != '[') return emptyList()
        i++ // '['
        val out = mutableListOf<HostedPackage>()
        val seen = HashSet<String>()
        while (i < json.length) {
            i = skipWs(json, i)
            if (i >= json.length || json[i] == ']') break
            if (json[i] == ',') {
                i++
                continue
            }
            if (json[i] != '{') break
            val end = skipJsonValue(json, i)
            val obj = json.substring(i, end)
            val resource = readObjectString(obj, "resource")?.lowercase().orEmpty()
            val authority = readObjectString(obj, "authority").orEmpty()
            val name = readObjectString(obj, "name").orEmpty()
            val installed = readObjectBool(obj, "installed") ?: true
            if (resource.length == 64 && resource.all { it in '0'..'9' || it in 'a'..'f' } && seen.add(resource)) {
                out += HostedPackage(
                    resource = resource,
                    authority = authority,
                    name = name,
                    installed = installed,
                )
            }
            i = end
        }
        return out
    }

    private fun skipWs(s: String, from: Int): Int {
        var i = from
        while (i < s.length && s[i].isWhitespace()) i++
        return i
    }

    private fun parseJsonString(s: String, from: Int): Pair<String, Int>? {
        if (from >= s.length || s[from] != '"') return null
        val sb = StringBuilder()
        var i = from + 1
        while (i < s.length) {
            val c = s[i++]
            if (c == '"') return sb.toString() to i
            if (c == '\\' && i < s.length) {
                when (val e = s[i++]) {
                    '"', '\\', '/' -> sb.append(e)
                    'b' -> sb.append('\b')
                    'f' -> sb.append('\u000C')
                    'n' -> sb.append('\n')
                    'r' -> sb.append('\r')
                    't' -> sb.append('\t')
                    'u' -> if (i + 4 <= s.length) {
                        val code = s.substring(i, i + 4).toIntOrNull(16)
                        if (code != null) sb.append(code.toChar())
                        i += 4
                    }
                    else -> sb.append(e)
                }
            } else {
                sb.append(c)
            }
        }
        return null
    }

    private fun skipJsonValue(s: String, from: Int): Int {
        var i = skipWs(s, from)
        if (i >= s.length) return i
        return when (s[i]) {
            '"' -> parseJsonString(s, i)?.second ?: s.length
            '{', '[' -> {
                var depth = 0
                var inStr = false
                while (i < s.length) {
                    val c = s[i++]
                    if (inStr) {
                        if (c == '\\' && i < s.length) {
                            i++
                        } else if (c == '"') {
                            inStr = false
                        }
                    } else {
                        when (c) {
                            '"' -> inStr = true
                            '{', '[' -> depth++
                            '}', ']' -> {
                                depth--
                                if (depth == 0) return i
                            }
                        }
                    }
                }
                s.length
            }
            else -> {
                while (i < s.length && s[i] !in charArrayOf(',', '}', ']', ' ', '\t', '\n', '\r')) i++
                i
            }
        }
    }

    private fun findTopLevelKey(obj: String, target: String): Int? {
        var i = skipWs(obj, 0)
        if (i >= obj.length || obj[i] != '{') return null
        i++
        while (i < obj.length) {
            i = skipWs(obj, i)
            if (i >= obj.length || obj[i] == '}') return null
            if (obj[i] == ',') {
                i++
                continue
            }
            val (key, afterKey) = parseJsonString(obj, i) ?: return null
            i = skipWs(obj, afterKey)
            if (i >= obj.length || obj[i] != ':') return null
            i = skipWs(obj, i + 1)
            if (key == target) return i
            i = skipJsonValue(obj, i)
        }
        return null
    }

    private fun readObjectString(obj: String, key: String): String? {
        val start = findTopLevelKey(obj, key) ?: return null
        return parseJsonString(obj, start)?.first
    }

    private fun readObjectBool(obj: String, key: String): Boolean? {
        val start = findTopLevelKey(obj, key) ?: return null
        return when {
            obj.startsWith("true", start) -> true
            obj.startsWith("false", start) -> false
            else -> null
        }
    }
}
