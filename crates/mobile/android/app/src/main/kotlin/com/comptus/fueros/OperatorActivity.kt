package com.comptus.fueros

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.TextView
import com.comptus.fueros.OperatorStore.Instance
import uniffi.rhtn_shell.Crowded
import uniffi.rhtn_shell.OfferedRegion
import uniffi.rhtn_shell.OfferedSize
import uniffi.rhtn_shell.hostOf
import uniffi.rhtn_shell.launchPickers
import uniffi.rhtn_shell.launchSizingNote
import uniffi.rhtn_shell.launchSizingSpec
import uniffi.rhtn_shell.operatorPlainStatus

/**
 * **Screen 4A: Operator & Node Management** (`Robot/ui-pass-spec.md`,
 * `infra-client-requirements.md` §8.3, `light-client-requirements.md` §10).
 *
 * Hierarchy from top to bottom:
 *  1. **Everyday options** — active node cards (`Manage node`, `Resource Store`,
 *     subnet assignment), plus single-button entry points for one-time actions
 *     (`Launch a new node`, `Browse Resource Store`).
 *  2. **Advanced options** — `Move to a new machine`, `Enroll an existing
 *     node`, and `View node-control SSH key`.
 *  3. **Destructive options** — pinned at the very bottom with FN Gold dexter
 *     pinstripes: muted orange ([Palette.CAUTION_GROUND]) for recoverable acts
 *     (`Forget this node locally`) and muted red ([Palette.DANGER_GROUND]) for
 *     non-recoverable acts (`Destroy machine`).
 *
 * Long-running operations surface concise plain-language progress via
 * [OperatorUi.ExpandableProgress], tucking raw logs behind `Details ▸`.
 */
class OperatorActivity : Activity() {

    private lateinit var by: String
    /** When opened for a single operated node from 2E, show only management & destroy controls for it. */
    private var manageAt: String? = null
    private lateinit var roll: LinearLayout
    private lateinit var progress: OperatorUi.ExpandableProgress
    private lateinit var open: TextView
    private var pageAt: String? = null
    private var composing = false
    private var resumedOnce = false
    private var pendingScript: String? = null
    private var pendingScriptProgress: OperatorUi.ExpandableProgress? = null

    private fun tokenFor(at: String): String? = OperatorStore.tokenFor(this, by, at)
    private fun invitedTo(who: String): String? = OperatorStore.invitedTo(this, by, who)
    private fun rememberInvited(who: String, at: String) = OperatorStore.rememberInvited(this, by, who, at)
    private fun rememberToken(at: String, token: String) = OperatorStore.rememberToken(this, by, at, token)
    private fun forgetToken(at: String) = OperatorStore.forgetToken(this, by, at)
    private fun instances(): List<Instance> = OperatorStore.instances(this, by)
    private fun remember(i: Instance) = OperatorStore.remember(this, by, i)
    private fun forget(at: String) = OperatorStore.forget(this, by, at)

    companion object {
        const val EXTRA_NODE_AT = "node_at"
        private const val COMPOSE_REQUEST = 7447
        private const val SAVE_SCRIPT_REQUEST = 7448
        private const val NOT_STARTED = " — "
        private val STALLED = listOf("launched, its node did not start", "launched, not answering")
        private fun stalled(label: String): Boolean = STALLED.any { label.endsWith(NOT_STARTED + it) }
        private const val NO_SUBNET = "Unassigned node"
    }

    private fun sendInvitations() {
        if (composing) return
        for (inst in instances()) {
            // **nobody is invited to an instance serving no subnet**
            if (inst.unassigned) continue
            val at = "${hostOf(inst.at)}:${Launch.QUIC_PORT}"
            val rooted = inst.subnet == null ||
                Gateway.subnets(by).firstOrNull { it.id.hex() == inst.subnet }?.patron == null
            val owed = Gateway.invitations(by, at, inst.subnet, Gateway.defaultAlias(by)?.take(120))
                .filter { val prior = invitedTo(it.who); prior != at && (prior == null || rooted) }
            val i = owed.firstOrNull() ?: continue
            val compose = Intent(Intent.ACTION_SENDTO, android.net.Uri.parse("smsto:" + android.net.Uri.encode(i.to)))
                .putExtra("sms_body", i.link)
            try {
                @Suppress("DEPRECATION")
                startActivityForResult(compose, COMPOSE_REQUEST)
            } catch (e: android.content.ActivityNotFoundException) {
                Diag.warn("operator.invite", "state" to "no-composer")
                progress.update(
                    "${owed.size} member invitation${if (owed.size == 1) "" else "s"} ready for $at, but this phone has no messaging app.",
                    error = true,
                )
                return
            }
            composing = true
            rememberInvited(i.who, at)
            Diag.event("operator.invite", "handed" to 1, "owed" to owed.size)
            return
        }
    }

    @Deprecated("the shell is on startActivityForResult throughout")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(request, result, data)
        if (request == SAVE_SCRIPT_REQUEST) {
            val uri = data?.data
            val script = pendingScript
            val target = pendingScriptProgress ?: progress
            if (result == RESULT_OK && uri != null && script != null) {
                runCatching {
                    contentResolver.openOutputStream(uri)?.use { out ->
                        out.write(script.toByteArray(Charsets.UTF_8))
                    } ?: error("could not open file for writing")
                }.fold(
                    onSuccess = { target.update("Setup script saved to file.") },
                    onFailure = { target.update("Could not save setup script — expand details.", listOf(it.message ?: "write failed"), error = true) },
                )
            }
            return
        }
        if (request != COMPOSE_REQUEST) return
        composing = false
        sendInvitations()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by") ?: run {
            Diag.warn("operator.opened", "why" to "no identity named")
            finish()
            return
        }
        manageAt = intent.getStringExtra(EXTRA_NODE_AT)?.takeIf { it.isNotBlank() }

        val singleNode = manageAt != null
        val accent = OperatorUi.identityAccent(this, by)
        val g = Screen.gutter(this)

        progress = OperatorUi.ExpandableProgress(this)
        open = OperatorUi.secondaryButton(this, "") {
            pageAt?.let {
                startActivity(
                    Intent(this@OperatorActivity, NodePageActivity::class.java)
                        .putExtra("by", by)
                        .putExtra("at", it),
                )
            }
        }.apply {
            text = "Open its administration page"
            isEnabled = false
            visibility = View.GONE
        }
        roll = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 12), g, OperatorUi.dp(context, 48))

            addView(progress.view)
            addView(open)

            // 1. Everyday: Nodes you run
            addView(OperatorUi.sectionDivider(this@OperatorActivity, if (singleNode) "Selected node" else "Nodes you run", topDp = 4))
            addView(roll)

            if (!singleNode) {
                // One-time / everyday actions as single clean buttons
                addView(OperatorUi.sectionDivider(this@OperatorActivity, "Actions", topDp = 22))
                addView(
                    OperatorUi.primaryButton(this@OperatorActivity, "Launch a new node", fill = accent) {
                        openLaunchModal()
                    },
                )
                addView(
                    OperatorUi.secondaryButton(this@OperatorActivity, "Browse Resource Store") {
                        startActivity(Intent(this@OperatorActivity, OfferingActivity::class.java).putExtra("by", by))
                    },
                )

                // 2. Advanced options (below everyday options)
                addView(OperatorUi.sectionDivider(this@OperatorActivity, "Advanced options", topDp = 24))
                addView(
                    OperatorUi.secondaryButton(this@OperatorActivity, "Enroll an existing node") {
                        openEnrollModal()
                    },
                )
                addView(
                    OperatorUi.secondaryButton(this@OperatorActivity, "View node-control SSH key") {
                        showControlKey()
                    },
                )
            } else {
                // In single-node mode, SSH key sits cleanly under Advanced options below the node card's everyday actions
                addView(OperatorUi.sectionDivider(this@OperatorActivity, "Advanced options", topDp = 22))
                addView(
                    OperatorUi.secondaryButton(this@OperatorActivity, "View node-control SSH key") {
                        showControlKey()
                    },
                )
            }
        }

        val headerTitle = if (singleNode) {
            val host = hostOf(manageAt!!).ifEmpty { manageAt!! }
            "Manage node ($host)"
        } else {
            "Operator"
        }
        setContentView(Screen.pinnedPage(this, headerTitle, body))
        drawInstances()
    }

    override fun onResume() {
        super.onResume()
        if (resumedOnce && !isFinishing) {
            drawInstances()
        }
        resumedOnce = true
    }

    private fun drawInstances() {
        roll.removeAllViews()
        val allHeld = instances()
        val held = manageAt?.let { target -> allHeld.filter { it.at == target } } ?: allHeld

        Upkeep.now(this, by) { lines ->
            if (lines.isNotEmpty()) {
                runOnUiThread {
                    val plain = operatorPlainStatus(lines, "", "", null)
                    progress.update(plain, lines)
                }
            }
        }
        sendInvitations()

        if (held.isEmpty()) {
            roll.addView(
                OperatorUi.card(this, topMarginDp = 4).apply {
                    addView(
                        TextView(this@OperatorActivity).apply {
                            textSize = 14f
                            setTextColor(Palette.now.sub)
                            text = if (manageAt != null) {
                                "This node is no longer registered on this device."
                            } else {
                                "No nodes yet. Launch a new node at a cloud provider or enroll an existing one below."
                            }
                        },
                    )
                },
            )
            return
        }

        val assignable = if (OperatorStore.unassigned(held).isEmpty()) {
            emptyList()
        } else {
            OperatorStore.assignable(Gateway.subnets(by).map(Meet.Scope::of))
        }
        val accent = OperatorUi.identityAccent(this, by)
        held.forEach { inst ->
            roll.addView(nodeCard(inst, assignable, accent))
        }
    }

    private fun nodeCard(i: Instance, assignable: List<Meet.Scope>, accent: Int): LinearLayout {
        val isStalled = stalled(i.label)
        val savedToken = tokenFor(i.at)
        val card = OperatorUi.card(this, accentBorder = accent, topMarginDp = 8, bottomMarginDp = 6)

        // Header: label + status pill
        val topRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(
                TextView(this@OperatorActivity).apply {
                    text = i.label.substringBefore(NOT_STARTED)
                    textSize = 16.5f
                    typeface = Type.bold
                    setTextColor(Palette.now.ink)
                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                },
            )
            val statusText = when {
                isStalled -> "Did not start"
                savedToken != null -> "Needs enrollment"
                i.unassigned -> "Unassigned"
                else -> "Active"
            }
            val statusColor = when {
                isStalled || savedToken != null -> Palette.now.warn
                i.unassigned -> Palette.CROWN_GOLD
                else -> accent
            }
            addView(OperatorUi.pill(this@OperatorActivity, statusText, fg = statusColor, border = statusColor))
        }
        card.addView(topRow)

        // Meta line: IP + provider/zone
        val meta = buildString {
            append(hostOf(i.at).ifEmpty { i.at.ifEmpty { "pending address" } })
            if (i.provider.isNotEmpty()) {
                append(" · ")
                append(i.provider.replaceFirstChar { it.uppercase() })
                if (i.zone.isNotEmpty()) append(" (${i.zone})")
            }
        }
        card.addView(
            TextView(this).apply {
                text = meta
                textSize = 12.5f
                typeface = Type.mono
                setTextColor(Palette.now.sub)
                setPadding(0, OperatorUi.dp(context, 4), 0, OperatorUi.dp(context, 10))
            },
        )

        // Inline subnet assignment when unassigned
        if (i.unassigned) {
            addAssignControls(card, i, assignable, accent)
        }

        // ---- Everyday actions ----
        card.addView(
            OperatorUi.primaryButton(this, "Open administration page", fill = accent) {
                startActivity(
                    Intent(this@OperatorActivity, NodePageActivity::class.java)
                        .putExtra("by", by)
                        .putExtra("at", i.at),
                )
            },
        )
        card.addView(
            OperatorUi.secondaryButton(this, "Resource Store") {
                startActivity(
                    Intent(this@OperatorActivity, OfferingActivity::class.java)
                        .putExtra("by", by)
                        .putExtra(OfferingActivity.EXTRA_TARGET_AT, i.at),
                )
            },
        )

        if (!isStalled && savedToken == null && i.at.isNotEmpty()) {
            addInstalledPackagesSection(card, i, accent)
        }

        if (i.remoteId.isNotEmpty() && isStalled) {
            card.addView(
                OperatorUi.secondaryButton(this, "Retry boot & enroll") { btn ->
                    tryAgain(i, btn)
                },
            )
        }
        if (savedToken != null || isStalled) {
            card.addView(
                OperatorUi.secondaryButton(this, "Finish enrollment") {
                    openEnrollModal(prefillAt = i.at, prefillToken = savedToken, prefillEndpoint = i.endpoint)
                },
            )
        }

        // ---- Advanced option (below everyday) ----
        if (i.remoteId.isNotEmpty()) {
            card.addView(OperatorUi.divider(this, verticalMarginDp = 12))
            card.addView(
                OperatorUi.secondaryButton(this, "Move to a new machine") {
                    openMoveModal(i)
                },
            )
        }

        // ---- Destructive options (very bottom: orange = recoverable, red = non-recoverable) ----
        card.addView(OperatorUi.divider(this, verticalMarginDp = 12))
        card.addView(
            OperatorUi.cautionPinstripeButton(
                this,
                label = "Forget this node locally",
                subtitle = "Removes it from this device only; the server keeps running.",
            ) {
                confirmForget(i)
            },
        )
        if (i.remoteId.isNotEmpty()) {
            val provName = i.provider.replaceFirstChar { it.uppercase() }
            card.addView(
                OperatorUi.dangerPinstripeButton(
                    this,
                    label = "Destroy machine at $provName",
                    subtitle = "Permanently deletes the server and all data on it.",
                ).apply {
                    setOnClickListener { confirmDestroy(i) }
                },
            )
        }
        return card
    }

    /**
     * Load and render direct admin links for every resource package hosted on
     * instance [i], so the operator can always open any package's admin page
     * or permission grants directly from Node options.
     */
    private fun addInstalledPackagesSection(card: LinearLayout, i: Instance, accent: Int) {
        val ctx = this
        card.addView(OperatorUi.divider(ctx, verticalMarginDp = 10))
        card.addView(
            TextView(ctx).apply {
                text = "Installed packages"
                textSize = 13f
                typeface = Type.bold
                setTextColor(Palette.now.ink)
                setPadding(0, 0, 0, OperatorUi.dp(ctx, 4))
            },
        )
        val box = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            addView(
                TextView(ctx).apply {
                    text = "Loading installed packages…"
                    textSize = 12.5f
                    setTextColor(Palette.now.sub)
                    setPadding(0, OperatorUi.dp(ctx, 2), 0, OperatorUi.dp(ctx, 4))
                },
            )
        }
        card.addView(box)

        Thread {
            val actsRes = Provision.exchange(by, i.at, "GET", "/node/acts", null)
            val pkgsRes = Provision.exchange(by, i.at, "GET", "/node/packages", null)
            val reachable = actsRes.isSuccess || pkgsRes.isSuccess
            val hosted = if (reachable) {
                OperatorStore.parseHostedPackages(
                    actsJson = actsRes.getOrNull(),
                    packagesText = pkgsRes.getOrNull(),
                )
            } else {
                emptyList()
            }
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                box.removeAllViews()
                if (!reachable) {
                    box.addView(
                        TextView(ctx).apply {
                            text = "Could not reach node to list installed packages."
                            textSize = 12.5f
                            setTextColor(Palette.now.sub)
                        },
                    )
                    return@runOnUiThread
                }
                if (hosted.isEmpty()) {
                    box.addView(
                        TextView(ctx).apply {
                            text = "No resource packages installed yet."
                            textSize = 12.5f
                            setTextColor(Palette.now.sub)
                        },
                    )
                    return@runOnUiThread
                }
                hosted.forEach { pkg ->
                    val row = LinearLayout(ctx).apply {
                        orientation = LinearLayout.VERTICAL
                        setPadding(
                            OperatorUi.dp(ctx, 10),
                            OperatorUi.dp(ctx, 8),
                            OperatorUi.dp(ctx, 10),
                            OperatorUi.dp(ctx, 8),
                        )
                        background = OperatorUi.roundedBg(
                            fill = Palette.now.ground,
                            stroke = Palette.now.rule,
                            radiusPx = OperatorUi.dp(ctx, 8),
                            strokePx = OperatorUi.dp(ctx, 1),
                        )
                        layoutParams = LinearLayout.LayoutParams(
                            LinearLayout.LayoutParams.MATCH_PARENT,
                            LinearLayout.LayoutParams.WRAP_CONTENT,
                        ).apply {
                            topMargin = OperatorUi.dp(ctx, 6)
                        }
                    }
                    row.addView(
                        TextView(ctx).apply {
                            text = pkg.displayName()
                            textSize = 14.5f
                            typeface = Type.bold
                            setTextColor(Palette.now.ink)
                        },
                    )
                    val subtitle = buildString {
                        if (pkg.name.isNotBlank() && pkg.authority.isNotBlank() && pkg.name != pkg.authority) {
                            append(pkg.authority)
                            append(" · ")
                        }
                        append(pkg.resource.take(12))
                        append("…")
                    }
                    row.addView(
                        TextView(ctx).apply {
                            text = subtitle
                            textSize = 11.5f
                            typeface = Type.mono
                            setTextColor(Palette.now.sub)
                            setPadding(0, OperatorUi.dp(ctx, 2), 0, OperatorUi.dp(ctx, 6))
                        },
                    )
                    val actions = LinearLayout(ctx).apply {
                        orientation = LinearLayout.HORIZONTAL
                    }
                    actions.addView(
                        OperatorUi.secondaryButton(ctx, "Admin page") {
                            startActivity(
                                Intent(this@OperatorActivity, NodePageActivity::class.java)
                                    .putExtra("by", by)
                                    .putExtra("at", i.at)
                                    .putExtra(NodePageActivity.EXTRA_PATH, "/?resource=${pkg.resource}"),
                            )
                        }.apply {
                            setTextColor(accent)
                            layoutParams = LinearLayout.LayoutParams(
                                0,
                                LinearLayout.LayoutParams.WRAP_CONTENT,
                                1f,
                            ).apply { marginEnd = OperatorUi.dp(ctx, 6) }
                        },
                    )
                    actions.addView(
                        OperatorUi.secondaryButton(ctx, "Permissions") {
                            startActivity(
                                Intent(this@OperatorActivity, ActActivity::class.java)
                                    .putExtra("by", by)
                                    .putExtra("at", i.at)
                                    .putExtra("act", "grant")
                                    .putExtra("query", "resource=${pkg.resource}"),
                            )
                        }.apply {
                            layoutParams = LinearLayout.LayoutParams(
                                0,
                                LinearLayout.LayoutParams.WRAP_CONTENT,
                                1f,
                            )
                        },
                    )
                    row.addView(actions)
                    if (pkg.installed) {
                        row.addView(
                            OperatorUi.secondaryButton(ctx, "Upgrade package") {
                                startActivity(
                                    Intent(this@OperatorActivity, OfferingActivity::class.java)
                                        .putExtra("by", by)
                                        .putExtra(OfferingActivity.EXTRA_TARGET_AT, i.at)
                                        .putExtra(OfferingActivity.EXTRA_UPGRADE_RESOURCE, pkg.resource)
                                        .putExtra(OfferingActivity.EXTRA_UPGRADE_AUTHORITY, pkg.authority)
                                        .putExtra(OfferingActivity.EXTRA_UPGRADE_NAME, pkg.displayName())
                                        .putExtra(OfferingActivity.EXTRA_UPGRADE_PORT, pkg.port)
                                        .putExtra(OfferingActivity.EXTRA_UPGRADE_IMAGE, pkg.image),
                                )
                            },
                        )
                    }
                    box.addView(row)
                }
            }
        }.start()
    }

    private fun addAssignControls(container: LinearLayout, i: Instance, to: List<Meet.Scope>, accent: Int) {
        container.addView(
            TextView(this).apply {
                textSize = 13f
                setTextColor(Palette.now.sub)
                setPadding(0, 0, 0, OperatorUi.dp(context, 6))
                text = if (to.isEmpty()) {
                    "Not serving a subnet yet. Adopt a member first, or assign a subnet once you hold one."
                } else {
                    "Choose a subnet for this node to serve:"
                }
            },
        )
        to.forEach { s ->
            container.addView(
                OperatorUi.secondaryButton(this, "Serve ${s.label()}") { btn ->
                    btn.isEnabled = false
                    progress.update("Assigning node to ${s.label()}…", busy = true)
                    Thread {
                        val now = instances().firstOrNull { it.at == i.at }?.takeIf { it.unassigned }
                        val (plain, raw, err) = if (now == null) {
                            Triple("Node is already assigned.", emptyList(), false)
                        } else {
                            val placed = OperatorStore.assign(this@OperatorActivity, by, now, s)
                            val state = if (placed.taken) "assigned" else "refused"
                            Diag.event("operator.assign", "state" to state, "subnet" to s.id.take(8))
                            if (placed.taken) {
                                Triple("Node is now serving ${s.label()}.", placed.said, false)
                            } else {
                                Triple("Could not assign node to ${s.label()}.", placed.said, true)
                            }
                        }
                        runOnUiThread {
                            if (isFinishing) return@runOnUiThread
                            progress.update(plain, raw, busy = false, error = err)
                            btn.isEnabled = true
                            drawInstances()
                        }
                    }.start()
                },
            )
        }
        container.addView(OperatorUi.divider(this, verticalMarginDp = 8))
    }

    // ---- Sheet 1: Launch a new node (full-screen with russet header + back) ----

    private fun openLaunchModal() {
        val scopes = Gateway.subnets(by).map(Meet.Scope::of)
        var chosen: Meet.Scope? = scopes.singleOrNull()
        val accent = OperatorUi.identityAccent(this, by)
        val g = Screen.gutter(this)
        val picker = ProviderPickerForm(this, by)

        val credentials = OperatorUi.input(this, hint = "48-hour credentials", value = "7", numeric = true)
        val registry = OperatorUi.input(this, hint = "Container registry", value = Launch.REGISTRY_DEFAULT, mono = true)
        val tag = OperatorUi.input(this, hint = "Image tag", value = Launch.TAG_DEFAULT, mono = true)

        val modalProgress = OperatorUi.ExpandableProgress(this)

        // ---- Self-hosted / other-provider expandable form ----
        val selfAt = OperatorUi.input(this, hint = "Server address (IP or hostname)", mono = true)
        val selfToken = OperatorUi.input(this, hint = "Enrollment token (64 hex chars)", mono = true)
        val selfEndpoint = OperatorUi.input(this, hint = "Public endpoint (host:port, optional)", mono = true)
        val selfCreds = OperatorUi.input(this, hint = "48-hour credentials", value = "7", numeric = true)
        val scriptPreview = TextView(this).apply {
            textSize = 11f
            typeface = Type.mono
            setTextColor(Palette.now.muted)
            setTextIsSelectable(true)
            setPadding(OperatorUi.dp(context, 10), OperatorUi.dp(context, 8), OperatorUi.dp(context, 10), OperatorUi.dp(context, 8))
            background = OperatorUi.roundedBg(
                fill = Palette.now.ground,
                stroke = Palette.now.rule,
                radiusPx = OperatorUi.dp(context, 6),
                strokePx = OperatorUi.dp(context, 1),
            )
            visibility = View.GONE
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply {
                topMargin = OperatorUi.dp(context, 6)
                bottomMargin = OperatorUi.dp(context, 8)
            }
        }
        var generatedScript: String? = null
        val scriptActions = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            visibility = View.GONE
            val copyBtn = OperatorUi.secondaryButton(this@OperatorActivity, "Copy") {
                val s = generatedScript ?: return@secondaryButton
                copy("Node setup script", s)
                modalProgress.update("Setup script copied to clipboard.")
            }.apply {
                textSize = 13f
                setPadding(OperatorUi.dp(context, 10), OperatorUi.dp(context, 8), OperatorUi.dp(context, 10), OperatorUi.dp(context, 8))
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                    marginEnd = OperatorUi.dp(context, 5)
                    bottomMargin = OperatorUi.dp(context, 6)
                }
            }
            val saveBtn = OperatorUi.secondaryButton(this@OperatorActivity, "Save to file") {
                val s = generatedScript ?: return@secondaryButton
                pendingScript = s
                pendingScriptProgress = modalProgress
                val saveIntent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TITLE, "fuerosnet-node-setup.sh")
                }
                runCatching {
                    @Suppress("DEPRECATION")
                    startActivityForResult(saveIntent, SAVE_SCRIPT_REQUEST)
                }.onFailure {
                    modalProgress.update("No file picker is available on this device.", error = true)
                }
            }.apply {
                textSize = 13f
                setPadding(OperatorUi.dp(context, 10), OperatorUi.dp(context, 8), OperatorUi.dp(context, 10), OperatorUi.dp(context, 8))
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                    marginStart = OperatorUi.dp(context, 5)
                    bottomMargin = OperatorUi.dp(context, 6)
                }
            }
            addView(copyBtn)
            addView(saveBtn)
        }
        val selfHostedForm = OperatorUi.card(this, topMarginDp = 8, bottomMarginDp = 8).apply {
            visibility = View.GONE
            addView(
                TextView(this@OperatorActivity).apply {
                    text = "Run a node on any Linux VPS or your own hardware. Generate a one-time cloud-init / shell setup script for a fresh server, or enter the details for a node you have already started."
                    textSize = 13f
                    setTextColor(Palette.now.muted)
                    setPadding(0, 0, 0, OperatorUi.dp(context, 10))
                },
            )
            addView(
                OperatorUi.secondaryButton(this@OperatorActivity, "Generate setup script") {
                    val material = Gateway.materialHex(by)
                    if (material == null) {
                        modalProgress.update("The kernel is not running yet.", error = true)
                        return@secondaryButton
                    }
                    val minted = selfToken.text.toString().trim().takeIf { it.length == 64 } ?: Launch.token()
                    selfToken.setText(minted)
                    val script = Launch.userData(
                        by,
                        material,
                        minted,
                        registry.text.toString().trim().ifEmpty { Launch.REGISTRY_DEFAULT },
                        tag.text.toString().trim().ifEmpty { Launch.TAG_DEFAULT },
                    )
                    generatedScript = script
                    scriptPreview.text = script
                    scriptPreview.visibility = View.VISIBLE
                    scriptActions.visibility = View.VISIBLE
                    modalProgress.update(
                        "Setup script generated. Copy it or save it to a file, run it as root on your server, then enter its address below and enroll.",
                    )
                },
            )
            addView(scriptPreview)
            addView(scriptActions)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Server address", topDp = 10))
            addView(selfAt)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Enrollment token", topDp = 4))
            addView(selfToken)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Public endpoint (optional)", topDp = 4))
            addView(selfEndpoint)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Initial credentials (48h each)", topDp = 4))
            addView(selfCreds)
        }

        val imageAdvBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Container registry", topDp = 8))
            addView(registry)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Image tag", topDp = 4))
            addView(tag)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Initial credentials (48h each)", topDp = 4))
            addView(credentials)
        }
        val imageAdvToggle = TextView(this).apply {
            text = "Custom container image options ▸"
            textSize = 12.5f
            typeface = Type.bold
            setTextColor(Palette.now.sub)
            setPadding(0, OperatorUi.dp(context, 12), 0, OperatorUi.dp(context, 4))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                val open = imageAdvBox.visibility != View.VISIBLE
                imageAdvBox.visibility = if (open) View.VISIBLE else View.GONE
                text = if (open) "Custom container image options ▾" else "Custom container image options ▸"
            }
        }

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 12), g, OperatorUi.dp(context, 48))
            if (scopes.size > 1) {
                addView(OperatorUi.heading(this@OperatorActivity, "Subnet to serve", topDp = 4))
                val group = RadioGroup(this@OperatorActivity)
                scopes.forEachIndexed { idx, s ->
                    group.addView(
                        RadioButton(this@OperatorActivity).apply {
                            id = idx + 1
                            text = s.label()
                            setTextColor(Palette.now.ink)
                            setOnClickListener { chosen = s }
                        },
                    )
                }
                addView(group)
            } else {
                addView(
                    TextView(this@OperatorActivity).apply {
                        textSize = 13f
                        setTextColor(Palette.now.sub)
                        setPadding(0, 0, 0, OperatorUi.dp(context, 8))
                        text = when (val s = scopes.singleOrNull()) {
                            null -> "You are not in a subnet yet; this node will launch unassigned."
                            else -> "Subnet: ${s.label()}"
                        }
                    },
                )
            }
            addView(picker.view)
            addView(modalProgress.view)
        }

        val sheet = OperatorUi.fullScreenSheet(this, "Launch a new node", content)

        val launchBtn = OperatorUi.primaryButton(this, "Launch & enroll", fill = accent) { btn ->
            val picked = picker.current(registry.text.toString().trim(), tag.text.toString().trim())
            if (picked == null) {
                modalProgress.update("Load regions and sizes first, and pick one of each.", error = true)
                return@primaryButton
            }
            if (scopes.size > 1 && chosen == null) {
                modalProgress.update("Select which subnet this node should serve.", error = true)
                return@primaryButton
            }
            val material = Gateway.materialHex(by) ?: run {
                modalProgress.update("The kernel is not running yet.", error = true)
                return@primaryButton
            }
            val (provider, plan, cred) = picked
            val creds = credentials.text.toString().trim().toIntOrNull() ?: 7
            val subnet = chosen?.id?.takeIf { it.length == 64 }
            val label = chosen?.label() ?: NO_SUBNET
            btn.isEnabled = false
            btn.alpha = 0.5f
            runLaunch(provider, plan, cred, material, creds, subnet, label, modalProgress) { ok ->
                btn.isEnabled = true
                btn.alpha = 1f
                if (ok && sheet.isShowing) {
                    sheet.dismiss()
                }
            }
        }
        content.addView(launchBtn)

        val selfEnrollBtn = OperatorUi.primaryButton(this, "Verify & enroll self-hosted node", fill = accent) { btn ->
            if (scopes.size > 1 && chosen == null) {
                modalProgress.update("Select which subnet this node should serve.", error = true)
                return@primaryButton
            }
            val addr = selfAt.text.toString().trim()
            val tok = selfToken.text.toString().trim()
            if (addr.isEmpty() || tok.isEmpty()) {
                modalProgress.update("Enter both the server address and enrollment token.", error = true)
                return@primaryButton
            }
            val creds = selfCreds.text.toString().trim().toIntOrNull() ?: 7
            val ep = selfEndpoint.text.toString().trim().ifEmpty { "$addr:${Launch.QUIC_PORT}" }
            runEnrol(btn, chosen, addr, tok, creds, ep, modalProgress) {
                if (sheet.isShowing) sheet.dismiss()
            }
        }
        selfHostedForm.addView(selfEnrollBtn)

        // ---- Advanced options below Launch & enroll ----
        content.addView(OperatorUi.sectionDivider(this, "Advanced options", topDp = 22))
        val selfToggleBtn = OperatorUi.secondaryButton(this, "Launch on another provider or self-hosted server  ▸") { btn ->
            val open = selfHostedForm.visibility != View.VISIBLE
            selfHostedForm.visibility = if (open) View.VISIBLE else View.GONE
            (btn as TextView).text = if (open) {
                "Launch on another provider or self-hosted server  ▾"
            } else {
                "Launch on another provider or self-hosted server  ▸"
            }
        }
        content.addView(selfToggleBtn)
        content.addView(selfHostedForm)
        content.addView(imageAdvToggle)
        content.addView(imageAdvBox)

        sheet.show()
        picker.autoFetchIfSaved(modalProgress)
    }

    private fun runLaunch(
        provider: Launch.Provider,
        plan: Launch.Plan,
        cred: String,
        material: String,
        creds: Int,
        subnet: String?,
        label: String,
        targetProgress: OperatorUi.ExpandableProgress,
        onDone: (Boolean) -> Unit,
    ) {
        val minted = Launch.token()
        val nodeName = "rhtn-${minted.take(8)}"
        val hostKey = uniffi.rhtn_ffi.launchHostKey()

        targetProgress.update("Creating $nodeName at ${provider.name}…", busy = true)
        progress.update("Creating $nodeName at ${provider.name}…", busy = true)

        Thread {
            val said = mutableListOf<String>()
            var ip: String? = null
            fun report(busy: Boolean = true, error: Boolean = false, overridePlain: String? = null) {
                val plain = overridePlain ?: operatorPlainStatus(said, provider.name, nodeName, ip)
                runOnUiThread {
                    targetProgress.update(plain, said, busy = busy, error = error)
                    progress.update(plain, said, busy = busy, error = error)
                }
            }

            val launched = provider.launch(
                cred,
                plan,
                nodeName,
                Launch.userData(by, material, minted, plan.registry, plan.tag, hostKey = hostKey),
            )
            val id = launched.getOrElse {
                said += tokenRefused(provider, it.message) ?: "launch refused: ${it.message}"
                report(busy = false, error = true)
                runOnUiThread { onDone(false) }
                return@Thread
            }.id
            said += "${provider.name} created machine $id in ${plan.region}; waiting for its address"
            report(overridePlain = "$nodeName created by ${provider.name} — waiting for IP address…")

            val deadline = System.currentTimeMillis() + 5 * 60_000
            while (ip == null && System.currentTimeMillis() < deadline) {
                Thread.sleep(5_000)
                val st = provider.standing(cred, id).getOrNull() ?: continue
                if (st.status == "active" && st.ipv4 != null) ip = st.ipv4
            }
            if (ip == null) {
                said += "no address within five minutes; machine $id is running at ${provider.name}"
                remember(Instance("", subnet, "$label — launching, no address", provider.name.lowercase(), id, Launch.RUNNER_VERSION))
                report(busy = false, error = true, overridePlain = "Timed out waiting for IP address from ${provider.name}.")
                runOnUiThread { drawInstances(); onDone(false) }
                return@Thread
            }

            val surface = ip
            OperatorStore.pinHostKey(this@OperatorActivity, by, surface, hostKey.publicLine)
            said += "address $surface; waiting for the node to install, pull the image and open its surface"
            report(overridePlain = "$nodeName launched by ${provider.name} at $surface — installing…")

            val began = System.currentTimeMillis()
            val up = began + 8 * 60_000
            var answered = false
            var reachedSsh = false
            var waited = 0L
            var boot: Launch.Boot? = null
            while (!answered && System.currentTimeMillis() < up) {
                Thread.sleep(10_000)
                waited = (System.currentTimeMillis() - began) / 1000
                answered = Provision.fetch(by, surface).isSuccess
                if (answered) break
                reachedSsh = Launch.reachable(surface, 22)
                boot = if (reachedSsh) Launch.boot(by, surface, provider.name, id) else null
                if (boot?.failed == true) break
                if (boot == null && reachedSsh && waited >= Launch.firstBootSeconds()) break
                if (said.isNotEmpty() && said.last().startsWith("waiting ")) said.removeAt(said.size - 1)
                said += boot?.lines ?: Launch.silence(reachedSsh, false, waited, false, surface, provider.name, id)
                report()
            }
            if (!answered) {
                if (said.isNotEmpty() && said.last().startsWith("waiting ")) said.removeAt(said.size - 1)
                said += boot?.takeIf { it.failed }?.lines
                    ?: Launch.silence(reachedSsh, false, waited, true, surface, provider.name, id)
                val how = boot?.takeIf { it.failed }?.label ?: Launch.silenceLabel(reachedSsh, false, waited, true)
                remember(
                    Instance(
                        surface, subnet, "$label$NOT_STARTED$how", provider.name.lowercase(), id, Launch.RUNNER_VERSION,
                        endpoint = "$surface:${Launch.QUIC_PORT}", asn = provider.asn, zone = plan.region,
                    ),
                )
                rememberToken(surface, minted)
                report(busy = false, error = true, overridePlain = "$nodeName at $surface did not finish starting — expand details or retry.")
                runOnUiThread { drawInstances(); onDone(false) }
                return@Thread
            }

            said += "its surface answers; enrolling"
            report(overridePlain = "Enrolling $nodeName at $surface…")
            val region = Launch.Region(plan.region, plan.region, true)
            val enrolled = Gateway.enrol(
                by,
                surface, minted, creds, "$surface:${Launch.QUIC_PORT}", subnet,
                provider.asn, region.slug,
            )
            said += enrolled.said
            val took = enrolled.ok
            runOnUiThread {
                if (took) {
                    val none = said.contains(Gateway.SERVES_NONE)
                    remember(
                        Instance(
                            surface, subnet, if (none) NO_SUBNET else label, provider.name.lowercase(), id,
                            Launch.RUNNER_VERSION,
                            unassigned = none,
                            endpoint = "$surface:${Launch.QUIC_PORT}",
                            asn = provider.asn,
                            zone = region.slug,
                        ),
                    )
                    forgetToken(surface)
                    pageAt = surface
                    open.isEnabled = true
                    open.visibility = View.VISIBLE
                    Gateway.keyhash(by)?.let { me ->
                        Attachments.serveFrom(by, this@OperatorActivity, me, "$surface:${Launch.QUIC_PORT}")
                    }
                    report(busy = false, error = false, overridePlain = "$nodeName is live at $surface.")
                    assertHorizon(surface, said, nodeName)
                    drawInstances()
                    onDone(true)
                } else {
                    remember(
                        Instance(
                            surface, subnet, "$label$NOT_STARTED${STALLED.last()}", provider.name.lowercase(), id,
                            Launch.RUNNER_VERSION,
                            endpoint = "$surface:${Launch.QUIC_PORT}",
                            asn = provider.asn,
                            zone = plan.region,
                        ),
                    )
                    rememberToken(surface, minted)
                    report(busy = false, error = true, overridePlain = "Enrollment at $surface did not complete — expand details.")
                    drawInstances()
                    onDone(false)
                }
            }
        }.start()
    }

    // ---- Modal 2: Move node to a new machine (works in BOTH full & single-node mode!) ----

    private fun openMoveModal(drawn: Instance) {
        val i = instances().firstOrNull { it.at == drawn.at } ?: drawn
        if (i.runner == 1) {
            progress.update("This server was launched with an older runner and cannot be moved in place.", listOf(Runner.EARLIER), error = true)
            return
        }
        val accent = OperatorUi.identityAccent(this, by)
        val g = Screen.gutter(this)
        val picker = ProviderPickerForm(this, by)
        val modalProgress = OperatorUi.ExpandableProgress(this)

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 12), g, OperatorUi.dp(context, 48))
            addView(
                TextView(this@OperatorActivity).apply {
                    text = "Choose where to move ${i.label} (${hostOf(i.at).ifEmpty { i.at }}). State and package data transfer directly between machines."
                    textSize = 13.5f
                    setTextColor(Palette.now.sub)
                    setPadding(0, 0, 0, OperatorUi.dp(context, 10))
                },
            )
            addView(picker.view)
            addView(modalProgress.view)
        }

        val sheet = OperatorUi.fullScreenSheet(this, "Move to a new machine", content)

        val moveBtn = OperatorUi.primaryButton(this, "Start move", fill = accent) { btn ->
            val picked = picker.current(Launch.REGISTRY_DEFAULT, Launch.TAG_DEFAULT)
            if (picked == null) {
                modalProgress.update("Load regions and sizes first, and pick a destination.", error = true)
                return@primaryButton
            }
            val (provider, plan, cred) = picked
            btn.isEnabled = false
            btn.alpha = 0.5f
            runMove(i, provider, plan, cred, modalProgress) { ok ->
                btn.isEnabled = true
                btn.alpha = 1f
                if (ok && sheet.isShowing) sheet.dismiss()
            }
        }
        content.addView(moveBtn)
        sheet.show()
        picker.autoFetchIfSaved(modalProgress)
    }

    private fun runMove(
        i: Instance,
        provider: Launch.Provider,
        plan: Launch.Plan,
        cred: String,
        targetProgress: OperatorUi.ExpandableProgress,
        onDone: (Boolean) -> Unit,
    ) {
        val oldCred = Gateway.providerCredentials(by)[i.provider]
        val oldProvider = Launch.providers().firstOrNull { it.name.lowercase() == i.provider }
        val material = Gateway.materialHex(by) ?: run {
            targetProgress.update("The kernel is not running.", error = true)
            onDone(false)
            return
        }
        Thread {
            val said = mutableListOf<String>()
            var newIp: String? = null
            fun report(busy: Boolean = true, error: Boolean = false, overridePlain: String? = null) {
                val plain = overridePlain ?: operatorPlainStatus(said, provider.name, i.label, newIp)
                runOnUiThread {
                    targetProgress.update(plain, said, busy = busy, error = error)
                    progress.update(plain, said, busy = busy, error = error)
                }
            }
            fun stop(plain: String, detail: String) {
                said += detail
                report(busy = false, error = true, overridePlain = plain)
                runOnUiThread { drawInstances(); onDone(false) }
            }

            report(overridePlain = "Preparing ${hostOf(i.at)} for transfer…")
            Runner.bring(this, by, i.at)?.let { why ->
                return@Thread stop("Could not ready the current machine to move.", "the machine at ${i.at} could not be readied to move: $why")
            }
            val hostKey = uniffi.rhtn_ffi.launchHostKey()
            val fresh = Launch.token()
            val launched = provider.launch(
                cred,
                plan,
                "rhtn-${fresh.take(8)}",
                Launch.userData(by, material, fresh, plan.registry, plan.tag, hostKey = hostKey),
            )
            val id = launched.getOrElse {
                return@Thread stop("Provider refused to create the destination server.", Launch.credentialSaid(it.message) ?: "launch refused: ${it.message}")
            }.id
            said += "${provider.name} created machine $id in ${plan.region}; waiting for its address"
            report(overridePlain = "Destination server created at ${provider.name} — waiting for IP…")

            val deadline = System.currentTimeMillis() + 5 * 60_000
            while (newIp == null && System.currentTimeMillis() < deadline) {
                Thread.sleep(5_000)
                val st = provider.standing(cred, id).getOrNull() ?: continue
                if (st.status == "active" && st.ipv4 != null) newIp = st.ipv4
            }
            val surface = newIp ?: return@Thread stop("Timed out waiting for destination IP.", "no address within five minutes; machine $id is running at ${provider.name}")
            OperatorStore.pinHostKey(this, by, surface, hostKey.publicLine)
            said += "address $surface; waiting for it to install"
            report(overridePlain = "Destination launched by ${provider.name} at $surface — installing…")

            val up = System.currentTimeMillis() + 8 * 60_000
            while (Provision.fetch(by, surface).isFailure && System.currentTimeMillis() < up) Thread.sleep(10_000)
            if (Provision.fetch(by, surface).isFailure) {
                return@Thread stop("Destination server did not finish starting.", "$surface never answered; machine $id can be destroyed")
            }
            val key = Gateway.hostRunnerPrivateKey(by) ?: return@Thread stop("Could not derive host key.", "this device could not derive the key for the machine")
            said += "sending the node to $surface"
            report(overridePlain = "Transferring node data to $surface…")
            val sent = Provision.act(by, i.at, "move", listOf("to" to surface, "host" to hostKey.publicLine, "key" to key))
            if (sent.isFailure) {
                val gone = provider.destroy(cred, id).isSuccess
                if (gone) forget(surface)
                return@Thread stop(
                    "Transfer failed — your node is still running at ${hostOf(i.at)}.",
                    "move failed: ${sent.exceptionOrNull()?.message}; destination machine $id ${if (gone) "destroyed" else "still running"}",
                )
            }
            report(overridePlain = "Waiting for node to come online at $surface…")
            val landed = System.currentTimeMillis() + 10 * 60_000
            while (Gateway.own(by, surface).isFailure && System.currentTimeMillis() < landed) Thread.sleep(10_000)
            if (Gateway.own(by, surface).isFailure) {
                return@Thread stop("Node did not come online at $surface within 10 minutes.", "node did not arrive at $surface")
            }
            said += "it answers at $surface; signing its records for the new address"
            report(overridePlain = "Updating node address records for $surface…")
            val point = Gateway.point("$surface:${Launch.QUIC_PORT}", provider.asn, plan.region)
            said += if (i.unassigned) {
                listOf("unassigned node; no records to re-sign")
            } else if (point == null) {
                listOf("$surface is not a valid address for records")
            } else {
                Gateway.readdress(by, surface, listOf(point), i.subnet)
            }
            remember(
                i.copy(
                    at = surface,
                    provider = provider.name.lowercase(),
                    remoteId = id,
                    runner = Launch.RUNNER_VERSION,
                    endpoint = "$surface:${Launch.QUIC_PORT}",
                    asn = provider.asn,
                    zone = plan.region,
                ),
            )
            forget(i.at)
            if (manageAt == i.at) manageAt = surface
            Gateway.keyhash(by)?.let { me -> Attachments.serveFrom(by, this@OperatorActivity, me, "$surface:${Launch.QUIC_PORT}") }
            if (oldProvider != null && oldCred != null) {
                val gone = oldProvider.destroy(oldCred, i.remoteId)
                said += gone.fold({ "destroyed old machine ${i.remoteId}" }, { "old machine ${i.remoteId} was not destroyed: ${it.message}" })
            }
            said += "moved. Your members are invited at $surface."
            report(busy = false, error = false, overridePlain = "${i.label} moved to $surface.")
            runOnUiThread { drawInstances(); onDone(true) }
        }.start()
    }

    // ---- Sheet 3: Enroll an existing node (advanced one-time action) ----

    private fun openEnrollModal(
        prefillAt: String? = null,
        prefillToken: String? = null,
        prefillEndpoint: String? = null,
    ) {
        val scopes = Gateway.subnets(by).map(Meet.Scope::of)
        var chosen: Meet.Scope? = scopes.singleOrNull()
        val accent = OperatorUi.identityAccent(this, by)
        val g = Screen.gutter(this)

        val at = OperatorUi.input(this, hint = "Server address (IP or hostname)", value = prefillAt.orEmpty(), mono = true)
        val token = OperatorUi.input(this, hint = "Enrollment token (64 hex chars)", value = prefillToken.orEmpty(), mono = true)
        val endpoint = OperatorUi.input(this, hint = "Public endpoint (host:port, optional)", value = prefillEndpoint.orEmpty(), mono = true)
        val credentials = OperatorUi.input(this, hint = "48h credentials", value = "7", numeric = true)
        val modalProgress = OperatorUi.ExpandableProgress(this)

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 12), g, OperatorUi.dp(context, 48))
            addView(
                TextView(this@OperatorActivity).apply {
                    text = "Verify an existing node's enrollment proof and sign its initial credentials."
                    textSize = 13.5f
                    setTextColor(Palette.now.sub)
                    setPadding(0, 0, 0, OperatorUi.dp(context, 10))
                },
            )
            if (scopes.size > 1) {
                addView(OperatorUi.heading(this@OperatorActivity, "Subnet to serve", topDp = 4))
                val group = RadioGroup(this@OperatorActivity)
                scopes.forEachIndexed { idx, s ->
                    group.addView(
                        RadioButton(this@OperatorActivity).apply {
                            id = idx + 1
                            text = s.label()
                            setTextColor(Palette.now.ink)
                            setOnClickListener { chosen = s }
                        },
                    )
                }
                addView(group)
            }
            addView(OperatorUi.heading(this@OperatorActivity, "Server details", topDp = 6))
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Server address", topDp = 4))
            addView(at)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Enrollment token", topDp = 4))
            addView(token)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Endpoint to publish (optional)", topDp = 4))
            addView(endpoint)
            addView(OperatorUi.sectionHeading(this@OperatorActivity, "Initial credentials", topDp = 4))
            addView(credentials)
            addView(modalProgress.view)
        }

        val sheet = OperatorUi.fullScreenSheet(this, "Enroll an existing node", content)

        val enrollBtn = OperatorUi.primaryButton(this, "Verify & enroll", fill = accent) { btn ->
            if (scopes.size > 1 && chosen == null) {
                modalProgress.update("Choose which subnet this node serves.", error = true)
                return@primaryButton
            }
            val addr = at.text.toString().trim()
            val tok = token.text.toString().trim()
            if (addr.isEmpty() || tok.isEmpty()) {
                modalProgress.update("Enter both the server address and enrollment token.", error = true)
                return@primaryButton
            }
            val creds = credentials.text.toString().trim().toIntOrNull() ?: 7
            val ep = endpoint.text.toString().trim().ifEmpty { null }
            runEnrol(btn, chosen, addr, tok, creds, ep, modalProgress) {
                if (sheet.isShowing) sheet.dismiss()
            }
        }
        content.addView(enrollBtn)
        sheet.show()
    }

    private fun runEnrol(
        btn: View,
        chosen: Meet.Scope?,
        addr: String,
        tok: String,
        creds: Int,
        ep: String?,
        modalProgress: OperatorUi.ExpandableProgress,
        onSuccess: () -> Unit,
    ) {
        val subnet = chosen?.id?.takeIf { it.length == 64 }
        btn.isEnabled = false
        btn.alpha = 0.5f
        modalProgress.update("Verifying proof and enrolling $addr…", busy = true)
        Thread {
            val enrolled = Gateway.enrol(by, addr, tok, creds, ep, subnet)
            val said = enrolled.said
            runOnUiThread {
                btn.isEnabled = true
                btn.alpha = 1f
                pageAt = if (enrolled.ok) addr else null
                open.isEnabled = pageAt != null
                open.visibility = if (pageAt != null) View.VISIBLE else View.GONE
                if (enrolled.ok) {
                    val s = chosen
                    val none = said.contains(Gateway.SERVES_NONE)
                    remember(
                        Instance(
                            addr,
                            s?.id,
                            if (none) NO_SUBNET else s?.label() ?: "Node",
                            unassigned = none,
                            endpoint = ep.orEmpty(),
                        ),
                    )
                    forgetToken(addr)
                    if (ep != null) {
                        Gateway.keyhash(by)?.let { me -> Attachments.serveFrom(by, this@OperatorActivity, me, ep) }
                    }
                    progress.update("Enrolled node at $addr.", said)
                    assertHorizon(addr, said.toMutableList(), addr)
                    drawInstances()
                    onSuccess()
                } else {
                    modalProgress.update("Enrollment failed — expand details for the reason.", said, error = true)
                }
            }
        }.start()
    }

    // ---- Retry stalled boot ----

    private fun tryAgain(i: Instance, button: View) {
        val token = tokenFor(i.at) ?: run {
            progress.update("This device does not hold the enrollment token for ${hostOf(i.at)}.", error = true)
            return
        }
        button.isEnabled = false
        button.alpha = 0.5f
        progress.update("Checking ${hostOf(i.at)}…", busy = true)
        Thread {
            val said = mutableListOf<String>()
            fun report(busy: Boolean = true, error: Boolean = false, overridePlain: String? = null) {
                val plain = overridePlain ?: operatorPlainStatus(said, i.provider, i.label, i.at)
                runOnUiThread { progress.update(plain, said, busy = busy, error = error) }
            }
            var answered = Provision.fetch(by, i.at).isSuccess
            var boot: Launch.Boot? = null
            if (!answered) {
                if (!Launch.bootAgain(by, i.at)) {
                    said += "the machine at ${hostOf(i.at)} did not answer"
                    report(busy = false, error = true, overridePlain = "Could not reach ${hostOf(i.at)} over SSH.")
                    runOnUiThread { button.isEnabled = true; button.alpha = 1f }
                    return@Thread
                }
                said += "waiting for ${hostOf(i.at)}: trying again"
                report(overridePlain = "Retrying first boot on ${hostOf(i.at)}…")
                val up = System.currentTimeMillis() + 10 * 60_000
                while (!answered && System.currentTimeMillis() < up) {
                    Thread.sleep(10_000)
                    answered = Provision.fetch(by, i.at).isSuccess
                    if (answered) break
                    boot = Launch.boot(by, i.at, i.provider, i.remoteId)
                    if (boot?.failed == true) break
                    if (said.isNotEmpty() && said.last().startsWith("waiting ")) said.removeAt(said.size - 1)
                    said += boot?.lines ?: listOf("waiting for ${hostOf(i.at)}")
                    report()
                }
                if (said.isNotEmpty() && said.last().startsWith("waiting ")) said.removeAt(said.size - 1)
                if (!answered) {
                    said += boot?.takeIf { it.failed }?.lines
                        ?: listOf("the node on ${hostOf(i.at)} has not answered yet")
                    report(busy = false, error = true, overridePlain = "Node at ${hostOf(i.at)} still did not start — expand details.")
                    runOnUiThread { button.isEnabled = true; button.alpha = 1f; drawInstances() }
                    return@Thread
                }
            }
            said += "its node answers; enrolling"
            report(overridePlain = "Enrolling node at ${hostOf(i.at)}…")
            val enrolled = Gateway.enrol(by, i.at, token, 7, i.endpoint.ifEmpty { null }, i.subnet, i.asn, i.zone.ifEmpty { null })
            said += enrolled.said
            runOnUiThread {
                button.isEnabled = true
                button.alpha = 1f
                if (enrolled.ok) {
                    val none = said.contains(Gateway.SERVES_NONE)
                    remember(i.copy(label = if (none) NO_SUBNET else i.label.substringBeforeLast(NOT_STARTED), unassigned = none))
                    forgetToken(i.at)
                    if (i.endpoint.isNotEmpty()) {
                        Gateway.keyhash(by)?.let { me -> Attachments.serveFrom(by, this@OperatorActivity, me, i.endpoint) }
                    }
                    report(busy = false, error = false, overridePlain = "Node at ${hostOf(i.at)} is live.")
                    assertHorizon(i.at, said, i.label)
                } else {
                    report(busy = false, error = true, overridePlain = "Enrollment did not complete — expand details.")
                }
                drawInstances()
            }
        }.start()
    }

    // ---- Destructive confirmations ----

    private fun confirmForget(i: Instance) {
        AlertDialog.Builder(this)
            .setTitle("Forget this node locally?")
            .setMessage(
                "Remove ${i.label} (${hostOf(i.at).ifEmpty { i.at }}) from this device's list? " +
                    "The server itself keeps running and can be re-enrolled later.",
            )
            .setPositiveButton("Forget") { _, _ ->
                forget(i.at)
                progress.update("Removed ${hostOf(i.at).ifEmpty { i.at }} from this device.")
                drawInstances()
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun confirmDestroy(i: Instance) {
        AlertDialog.Builder(this)
            .setTitle("Destroy server permanently?")
            .setMessage(
                "Destroy ${i.label} at ${i.at.substringBefore(':')} (${i.provider})? " +
                    "Everything on that machine will be permanently deleted and cannot be recovered.",
            )
            .setPositiveButton("Destroy") { _, _ -> destroy(i) }
            .setNegativeButton("Keep it", null)
            .show()
    }

    private fun destroy(i: Instance) {
        val provider = Launch.providers().firstOrNull { it.name.lowercase() == i.provider } ?: return
        val cred = Gateway.providerCredentials(by)[i.provider] ?: run {
            progress.update("No ${provider.name} API token is saved on this device. Open 'Launch a new node' to enter one first.", error = true)
            return
        }
        progress.update("Destroying server at ${provider.name}…", busy = true)
        Thread {
            val r = provider.destroy(cred, i.remoteId)
            runOnUiThread {
                if (r.isSuccess) {
                    forget(i.at)
                    progress.update("Server ${i.remoteId} destroyed at ${provider.name}.", listOf("destroyed machine ${i.remoteId}"))
                    drawInstances()
                } else {
                    val detail = Launch.credentialSaid(r.exceptionOrNull()?.message) ?: "destroy refused: ${r.exceptionOrNull()?.message}"
                    progress.update("Could not destroy server — expand details.", listOf(detail), error = true)
                }
            }
        }.start()
    }

    // ---- SSH control key ----

    private fun showControlKey() {
        val line = Gateway.hostControlPublicKey(by)
        if (line == null) {
            progress.update("This device holds no identity seed, so it cannot derive a host SSH key.", error = true)
            return
        }
        AlertDialog.Builder(this)
            .setTitle("Node-control SSH key")
            .setMessage(
                "This public key is installed in root's authorized_keys on every machine you launch:\n\n$line\n\n" +
                    "It is derived from your identity seed, so restoring your seed phrase on any device restores SSH access to your servers.",
            )
            .setPositiveButton("Copy public key") { _, _ -> copy("Public SSH key", line) }
            .setNeutralButton("Show private key") { _, _ -> showPrivateKey() }
            .setNegativeButton("Close", null)
            .show()
    }

    private fun showPrivateKey() {
        val key = Gateway.hostControlPrivateKey(by)
        if (key == null) {
            progress.update("This device holds no identity seed, so it cannot derive a host SSH key.", error = true)
            return
        }
        val text = TextView(this).apply {
            textSize = 10.5f
            typeface = Type.mono
            setTextColor(Palette.now.ink)
            setTextIsSelectable(true)
            this.text = key
            setPadding(Screen.gutter(context), 12, Screen.gutter(context), 12)
        }
        AlertDialog.Builder(this)
            .setTitle("Private SSH key — secret")
            .setView(ScrollView(this).apply { addView(text) })
            .setPositiveButton("Copy") { _, _ -> copy("Private SSH key", key) }
            .setNegativeButton("Close", null)
            .show()
        Diag.event("operator", "op" to "control-key", "state" to "shown")
    }

    private fun copy(what: String, value: String) {
        val clip = getSystemService(android.content.ClipboardManager::class.java)
        if (clip == null) {
            progress.update("Clipboard is unavailable on this device.", error = true)
            return
        }
        clip.setPrimaryClip(android.content.ClipData.newPlainText("rhtn-host-control", value))
        progress.update("$what copied to clipboard.")
    }

    private fun tokenRefused(provider: Launch.Provider, refusal: String?): String? {
        val said = Launch.credentialSaid(refusal) ?: return null
        return said + "\n\n" + provider.tokenWalkthrough.withIndex()
            .joinToString("\n") { (n, step) -> "${n + 1}. $step" }
    }

    private fun assertHorizon(at: String, priorRaw: MutableList<String>, label: String) {
        Thread {
            val rows = Gateway.horizonRows(by)
            if (rows.isEmpty()) return@Thread
            val line = Provision.assertHorizon(by, at, rows).fold(
                onSuccess = { p ->
                    val refused = if (p.refused.isEmpty()) "" else "\n" + p.refused.joinToString("\n") { "  refused — $it" }
                    "the node holds ${p.taken} of ${rows.size} member(s) of its horizon$refused"
                },
                onFailure = { "the horizon could not be sent: ${it.message ?: "refused"}" },
            )
            priorRaw.add(line)
            val plain = operatorPlainStatus(priorRaw, "", label, at)
            runOnUiThread { progress.update(plain, priorRaw) }
        }.start()
    }

    /**
     * Reusable cloud provider + API token + server sizing + mutually-narrowed
     * region & size picker used inside both the **Launch** and **Move** screens.
     */
    private inner class ProviderPickerForm(
        private val activity: Activity,
        private val identityId: String,
    ) {
        val view: LinearLayout
        private val all = Launch.providers().sortedBy { Gateway.crowded(identityId, it.asn).first }
        private var provider = all.first()
        private val heldFor = { p: Launch.Provider -> Gateway.providerCredentials(identityId)[p.name.lowercase()] ?: "" }
        private val credential = OperatorUi.input(activity, hint = "${provider.name} API token", value = heldFor(provider), secret = true)
        private val providerStatus = TextView(activity).apply {
            textSize = 12.5f
            setTextColor(Palette.now.sub)
            setPadding(0, OperatorUi.dp(activity, 2), 0, OperatorUi.dp(activity, 6))
        }
        private var allRegions: List<Launch.Region> = emptyList()
        private var allSizes: List<Launch.Size> = emptyList()
        private var regionRows: List<Launch.Region> = emptyList()
        private var sizeRows: List<Launch.Size> = emptyList()
        private var regionLabels: List<String> = emptyList()
        private var sizeLabels: List<String> = emptyList()
        private var selectedRegionIndex = -1
        private var selectedSizeIndex = -1
        private var crowding: Map<String, Pair<Int, Boolean>> = emptyMap()
        private var heldRegion: String? = null
        private var heldSize: String? = null
        private var statusTarget: OperatorUi.ExpandableProgress? = null

        private val providerPicker: OperatorUi.PickerControl
        private val regionPicker: OperatorUi.PickerControl
        private val sizePicker: OperatorUi.PickerControl

        private fun providerLabel(p: Launch.Provider): String {
            val (count, crowded) = Gateway.crowded(identityId, p.asn)
            return "${p.name} (AS${p.asn})" + if (crowded) " — $count in your horizon" else ""
        }

        init {
            val getToken = OperatorUi.secondaryButton(activity, "Get an API token at ${provider.name}") {
                val steps = provider.tokenWalkthrough.withIndex().map { (n, step) -> "${n + 1}. $step" }
                statusTarget?.update("Opening ${provider.name} token page…", steps)
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(provider.tokenPage))) }
                    .onFailure { statusTarget?.update("Open ${provider.tokenPage} to create a token.", steps) }
            }

            providerPicker = OperatorUi.PickerControl(activity, providerLabel(provider)) {
                val labels = all.map { providerLabel(it) }.toTypedArray()
                val currentIdx = all.indexOf(provider).coerceAtLeast(0)
                AlertDialog.Builder(activity)
                    .setTitle("Choose a cloud provider")
                    .setSingleChoiceItems(labels, currentIdx) { dlg, which ->
                        provider = all[which]
                        providerPicker.setText(providerLabel(provider))
                        describe()
                        getToken.text = "Get an API token at ${provider.name}"
                        credential.hint = "${provider.name} API token"
                        credential.setText(heldFor(provider))
                        regionRows = emptyList()
                        sizeRows = emptyList()
                        regionLabels = emptyList()
                        sizeLabels = emptyList()
                        selectedRegionIndex = -1
                        selectedSizeIndex = -1
                        crowding = mapOf()
                        regionPicker.setText("Load regions & sizes above")
                        sizePicker.setText("Load regions & sizes above")
                        dlg.dismiss()
                        if (credential.text.toString().trim().isNotEmpty()) {
                            fetchCatalog()
                        }
                    }
                    .show()
            }

            regionPicker = OperatorUi.PickerControl(activity, "Load regions & sizes above") {
                if (regionLabels.isEmpty()) {
                    statusTarget?.update("Load regions & sizes for ${provider.name} first.", error = true)
                    return@PickerControl
                }
                AlertDialog.Builder(activity)
                    .setTitle("Choose a region")
                    .setSingleChoiceItems(regionLabels.toTypedArray(), selectedRegionIndex.coerceAtLeast(0)) { dlg, which ->
                        val picked = regionRows.getOrNull(which) ?: return@setSingleChoiceItems
                        heldRegion = picked.slug
                        heldSize = null
                        narrowPickers(keepRegion = picked.slug)
                        dlg.dismiss()
                    }
                    .show()
            }

            sizePicker = OperatorUi.PickerControl(activity, "Load regions & sizes above") {
                if (sizeLabels.isEmpty()) {
                    statusTarget?.update("Load regions & sizes for ${provider.name} first.", error = true)
                    return@PickerControl
                }
                AlertDialog.Builder(activity)
                    .setTitle("Choose a server size")
                    .setSingleChoiceItems(sizeLabels.toTypedArray(), selectedSizeIndex.coerceAtLeast(0)) { dlg, which ->
                        val picked = sizeRows.getOrNull(which) ?: return@setSingleChoiceItems
                        selectedSizeIndex = which
                        sizePicker.setText(sizeLabels[which])
                        if (heldRegion == null) {
                            heldSize = picked.slug
                            narrowPickers(keepSize = picked.slug)
                        }
                        dlg.dismiss()
                    }
                    .show()
            }

            val ordering = TextView(activity).apply {
                textSize = 12.5f
                setTextColor(Palette.now.sub)
                setPadding(0, OperatorUi.dp(activity, 2), 0, OperatorUi.dp(activity, 8))
                text = Disclosure.words(Disclosure.Topic.PROVISIONING).joinToString("\n\n")
            }
            val fetchBtn = OperatorUi.secondaryButton(activity, "Load regions & sizes") {
                fetchCatalog()
            }
            val sizingConsequence = TextView(activity).apply {
                textSize = 13f
                setTextColor(Palette.now.muted)
                setPadding(0, 0, 0, OperatorUi.dp(activity, 8))
                text = launchSizingNote()
            }
            describe()
            view = LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                addView(OperatorUi.heading(activity, "Cloud provider", topDp = 6))
                addView(providerPicker.view)
                addView(providerStatus)
                addView(ordering)
                addView(credential)
                addView(getToken)
                addView(fetchBtn)
                addView(OperatorUi.heading(activity, "Server sizing", topDp = 20))
                addView(OperatorUi.subheading(activity, launchSizingSpec(), topDp = 2))
                addView(sizingConsequence)
                addView(OperatorUi.heading(activity, "Region", topDp = 12))
                addView(regionPicker.view)
                addView(OperatorUi.heading(activity, "Server size", topDp = 10))
                addView(sizePicker.view)
            }
        }

        fun autoFetchIfSaved(progressBox: OperatorUi.ExpandableProgress) {
            statusTarget = progressBox
            if (credential.text.toString().trim().isNotEmpty()) {
                fetchCatalog()
            }
        }

        private fun describe() {
            val (count, crowded) = Gateway.crowded(identityId, provider.asn)
            providerStatus.text = "${provider.name} (AS${provider.asn}): " +
                if (crowded) "$count in your horizon already run here." else "nobody in your horizon runs here yet."
        }

        private fun narrowPickers(keepRegion: String? = null, keepSize: String? = null) {
            val drawn = launchPickers(
                allRegions.map { OfferedRegion(it.slug, it.name) },
                allSizes.map { OfferedSize(it.slug, it.memoryMb.toULong(), it.vcpus.toULong(), it.monthly, it.regions) },
                heldSize,
                heldRegion,
                crowding.map { (zone, held) -> Crowded(zone, held.first.toUInt(), held.second) },
            )
            regionRows = drawn.regions.mapNotNull { row -> allRegions.firstOrNull { it.slug == row.slug } }
            sizeRows = drawn.sizes.mapNotNull { row -> allSizes.firstOrNull { it.slug == row.slug } }
            regionLabels = drawn.regions.map { it.label }
            sizeLabels = drawn.sizes.map { it.label }

            selectedRegionIndex = when {
                regionRows.isEmpty() -> -1
                keepRegion != null -> regionRows.indexOfFirst { it.slug == keepRegion }.takeIf { it >= 0 } ?: 0
                else -> 0
            }
            selectedSizeIndex = when {
                sizeRows.isEmpty() -> -1
                keepSize != null -> sizeRows.indexOfFirst { it.slug == keepSize }.takeIf { it >= 0 } ?: 0
                else -> sizeLabels.indexOfFirst { it.startsWith("★ ") }.takeIf { it >= 0 } ?: 0
            }
            regionPicker.setText(regionLabels.getOrNull(selectedRegionIndex) ?: "No regions available")
            sizePicker.setText(sizeLabels.getOrNull(selectedSizeIndex) ?: "No sizes available")
        }

        private fun fetchCatalog() {
            val cred = credential.text.toString().trim()
            if (cred.isEmpty()) {
                statusTarget?.update("Paste your ${provider.name} API token first.", error = true)
                return
            }
            statusTarget?.update("Loading ${provider.name} regions and sizes…", busy = true)
            Thread {
                val r = provider.regions(cred)
                val s = provider.sizes(cred)
                runOnUiThread {
                    if (r.isFailure || s.isFailure) {
                        val why = (r.exceptionOrNull() ?: s.exceptionOrNull())?.message
                        val detail = tokenRefused(provider, why) ?: why ?: "refused"
                        statusTarget?.update("${provider.name} refused the request — expand details.", listOf(detail), error = true)
                        return@runOnUiThread
                    }
                    allRegions = r.getOrThrow().filter { it.available }
                    allSizes = s.getOrThrow().sortedBy { it.monthly }
                    crowding = Gateway.crowdedZones(by, provider.asn, allRegions.map { it.slug })
                    heldRegion = null
                    heldSize = null
                    narrowPickers()
                    val err = Gateway.holdProviderCredential(identityId, provider.name.lowercase(), cred)
                    if (err != null) {
                        statusTarget?.update(err, error = true)
                    } else {
                        statusTarget?.update("${regionRows.size} regions and ${sizeRows.size} sizes ready.")
                    }
                }
            }.start()
        }

        fun current(registry: String, tag: String): Triple<Launch.Provider, Launch.Plan, String>? {
            val region = regionRows.getOrNull(selectedRegionIndex)
            val size = sizeRows.getOrNull(selectedSizeIndex)
            val cred = credential.text.toString().trim()
            if (region == null || size == null || cred.isEmpty()) return null
            return Triple(provider, Launch.Plan(region.slug, size.slug, registry = registry, tag = tag), cred)
        }
    }
}
