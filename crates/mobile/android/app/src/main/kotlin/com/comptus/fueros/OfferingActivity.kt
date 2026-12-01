package com.comptus.fueros

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import uniffi.rhtn_shell.Going
import uniffi.rhtn_shell.Offered
import uniffi.rhtn_shell.offeringInstall
import uniffi.rhtn_shell.offeringPasting
import uniffi.rhtn_shell.offeringShown
import uniffi.rhtn_shell.offeringUnread

/**
 * **A package offered for installation, read from a link or a code**
 * (`light-client-requirements.md` §10; `infra-client-requirements.md`
 * §9.1, §9.4; `rhtn_client::offering`).
 *
 * A distributor publishes one string carrying the image, a suggested
 * authority and port, and **the package's own manifest** — which §9.1 puts
 * with the package, so it has to come from them. Opening it here hands
 * this client everything an install wants except what only the operator
 * has.
 *
 * ## It authorises nothing
 *
 * **This is untrusted content.** It arrived from a page, a message or a
 * sticker on a wall, and every field in it is text that fills a screen the
 * operator confirms. Four things keep that true:
 *
 *  - **What the format cannot say.** There is no resource identity in it
 *    (this client mints one), no owner (that is the operator's own
 *    identity), no instance (which of theirs is their choice) and no key
 *    (derived here, for the act). An offering naming any of them is read
 *    without them, because they are not fields.
 *  - **The manifest is shown before they agree**, because that is what
 *    they are admitting: §9.1's supply chain is *trusting the package
 *    author's judgment about access*, and `resource-requirements.md` §7.3
 *    has that author's incentive run toward breadth.
 *  - **The name is a claim and is presented as one.** Nothing compares it
 *    against the image or the manifest.
 *  - **Bounded on the way in**, by the reader rather than by this screen
 *    (`rhtn_client::offering`), so a refusal reaches the person here
 *    rather than reaching the instance.
 *
 * The install itself is the declared act, made the way any other is
 * ([ActActivity], `rhtn_shell::acts`): this screen's work is to fill it in.
 */
class OfferingActivity : Activity() {
    /**
     * **The identity this screen acts for**, named by whoever opened it
     * [restructure step 4, 2026-11-14]: never read from the focus here,
     * so a screen opened for one identity cannot act for another.
     */
    private lateinit var by: String

    private lateinit var narration: TextView
    private lateinit var answer: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // OperatorActivity passes `by` explicitly; an external `fueros://install`
        // deep link carries no extra, so fall back to the active identity
        // (matching InviteActivity) [bench, 2026-11-30].
        by = intent.getStringExtra("by")?.takeIf { it.isNotEmpty() }
            ?: Identities.focused().takeIf { it.isNotEmpty() }
            ?: Identities.identities(applicationContext).firstOrNull()?.id
            ?: run {
                Diag.warn("offering.opened", "why" to "no identity named")
                finish()
                return
            }
        val g = Screen.gutter(this)

        narration = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.sub)
        }
        answer = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.muted)
        }
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, g, g, g)
            addView(narration)
        }
        val root = ScrollView(this).apply { addView(body) }
        Screen.insetting(root)
        setContentView(root)

        // **a deep link opens this screen cold too** [2026-11-04]: nothing
        // but the launcher brings the kernel up, and this screen needs one
        // to mint a resource and to name its owner. Idempotent, and the
        // bring-up runs on its own thread, so by the time an operator has
        // read a manifest it is there.
        if (Identities.hasIdentity(this)) {
            Attachments.start(this)
        }
        // **the link as it arrived**, from a tap or from this screen being
        // opened with one in hand; a code reader hands over the same text
        val link = intent.data?.toString()
            ?: intent.getStringExtra("offering")
            ?: ""
        // **what this screen says and what its fields start as are
        // `rhtn_shell::offering`'s** [author, 2026-11-29], so every shell
        // shows an offering the same way; the widgets are this screen's
        if (link.isEmpty()) {
            // **opened with nothing in hand**, which is an operator who
            // has an offering somewhere else: a field to put it in, since
            // a link that arrives by some route this client has no
            // handler for is still a link they can paste
            val pasting = offeringPasting()
            narration.text = pasting.prompt
            val pasted = EditText(this).apply {
                textSize = 13f
                typeface = Type.mono
                hint = pasting.hint
            }
            body.addView(pasted)
            body.addView(
                Button(this).apply {
                    this.text = pasting.read
                    setOnClickListener {
                        startActivity(
                            Intent(this@OfferingActivity, OfferingActivity::class.java).putExtra("by", by)
                                .putExtra("offering", pasted.text.toString().trim()),
                        )
                        finish()
                    }
                },
            )
            return
        }
        val o = runCatching { uniffi.rhtn_ffi.packageOfferingRead(link) }.getOrElse {
            // the kernel's own sentence, and not the binding's name for it
            narration.text = offeringUnread((it as? uniffi.rhtn_ffi.Refused.Reason)?.reason ?: "${it.message}")
            return
        }
        val offered = Offered(o.name, o.image, o.authority, o.port, o.manifest)
        val shown = offeringShown(offered)
        narration.text = shown.narration

        val instances = instances()
        if (instances.isEmpty()) {
            body.addView(label(shown.nowhere))
            return
        }
        // **what the offering could not say, asked for here**
        body.addView(label(shown.which))
        val instanceAt = EditText(this).apply {
            textSize = 13f
            typeface = Type.mono
            setText(instances.first())
            hint = instances.joinToString(", ")
        }
        body.addView(instanceAt)
        body.addView(label(shown.authorityLabel))
        val authority = EditText(this).apply {
            textSize = 13f
            typeface = Type.mono
            setText(shown.authority)
        }
        body.addView(authority)
        body.addView(label(shown.portLabel))
        val port = EditText(this).apply {
            textSize = 13f
            typeface = Type.mono
            setText(shown.port)
        }
        body.addView(port)
        body.addView(label(shown.minted))
        body.addView(
            Button(this).apply {
                this.text = shown.install
                setOnClickListener {
                    go(
                        offered,
                        instanceAt.text.toString().trim(),
                        authority.text.toString().trim(),
                        port.text.toString().trim(),
                    )
                }
            },
        )
        body.addView(answer)
    }

    private fun label(text: String) = TextView(this).apply {
        textSize = 12f
        typeface = Type.mono
        setTextColor(Palette.now.sub)
        setPadding(0, Screen.gutter(this@OfferingActivity), 0, 0)
        this.text = text
    }

    /** The instances this client was told about ([OperatorActivity]). */
    private fun instances(): List<String> =
        OperatorStore.instances(this, by)
            .map { it.at.trim() }
            .filter { it.isNotEmpty() }

    /**
     * **Hand it to the act**, filled in: the declared install, with what
     * the offering suggested and what this client supplied, for the person
     * to confirm there as they confirm any act.
     *
     * The resource is minted here because an offering cannot carry one and
     * the operator should not be typing one: a fresh identity, of which
     * only the keyhash is kept — a socket-backed package's resource is an
     * identifier its host hands out, and nothing signs with it in this
     * version.
     */
    private fun go(
        o: Offered,
        at: String,
        authority: String,
        port: String,
    ) {
        // **the act, pre-filled and not made**: every value goes into a
        // field on the act's own screen, where the person confirms it
        when (val going = offeringInstall(o, at, Gateway.keyhash(by), Gateway.mintResource(), authority, port)) {
            is Going.Refused -> answer.text = going.words
            is Going.Install -> {
                startActivity(
                    Intent(this, ActActivity::class.java).putExtra("by", by)
                        .putExtra("at", at)
                        .putExtra("act", going.act)
                        .putExtra("query", going.query),
                )
                finish()
            }
        }
    }
}
