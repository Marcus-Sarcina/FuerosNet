package com.comptus.fueros

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.View
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.TextView
import uniffi.rhtn_shell.Act
import uniffi.rhtn_shell.Brings
import uniffi.rhtn_shell.Checked
import uniffi.rhtn_shell.Drawn
import uniffi.rhtn_shell.Field
import uniffi.rhtn_shell.Form
import uniffi.rhtn_shell.Lapsing
import uniffi.rhtn_shell.Opened
import uniffi.rhtn_shell.Person
import uniffi.rhtn_shell.actChecked
import uniffi.rhtn_shell.actExpiry
import uniffi.rhtn_shell.actExpiryChosen
import uniffi.rhtn_shell.actExpiryOn
import uniffi.rhtn_shell.actMembers
import uniffi.rhtn_shell.actNext
import uniffi.rhtn_shell.actOpened
import uniffi.rhtn_shell.actSeveralChanged
import uniffi.rhtn_shell.actUnreached
import uniffi.rhtn_shell.actWords
import uniffi.rhtn_shell.hostOf

/**
 * **Screen 4D: Declared node-action confirmation**
 * (`infra-client-requirements.md` §8.3; `rhtn_shell::acts`).
 *
 * Fetches the instance's declared vocabulary, draws typed fields for the
 * chosen act, warns explicitly whenever the act brings the operator's derived
 * host key, and presents plain-language progress with expandable raw output.
 */
class ActActivity : Activity() {
    companion object {
        /** Non-null when `install` is upgrading an existing installed package in place. */
        const val EXTRA_UPGRADE_LABEL = "upgrade_label"
    }

    private lateinit var by: String
    private lateinit var summaryText: TextView
    private lateinit var fields: LinearLayout
    private lateinit var progress: OperatorUi.ExpandableProgress
    private lateinit var nextBox: LinearLayout
    private lateinit var headerTitleView: TextView
    private var at: String = ""
    private var upgradeLabel: String? = null
    private var act: Act? = null
    private val answers = LinkedHashMap<String, String>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by") ?: run {
            Diag.warn("act.opened", "why" to "no identity named")
            finish()
            return
        }
        at = intent.getStringExtra("at") ?: ""
        val name = intent.getStringExtra("act") ?: ""
        val query = intent.getStringExtra("query")
        upgradeLabel = intent.getStringExtra(EXTRA_UPGRADE_LABEL)?.takeIf { it.isNotBlank() }

        val g = Screen.gutter(this)
        val initialTitle = if (upgradeLabel != null && name == "install") {
            "Upgrade $upgradeLabel"
        } else {
            name.replace('_', ' ').replaceFirstChar { it.uppercase() }.ifBlank { "Node action" }
        }

        summaryText = TextView(this).apply {
            textSize = 14f
            setTextColor(Palette.now.sub)
            setPadding(0, 0, 0, OperatorUi.dp(this@ActActivity, 8))
            text = "Loading action details from ${hostOf(at).ifEmpty { at }}…"
        }
        fields = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        progress = OperatorUi.ExpandableProgress(this)
        nextBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }

        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, OperatorUi.dp(context, 14), g, OperatorUi.dp(context, 36))
            addView(
                TextView(this@ActActivity).apply {
                    textSize = 12f
                    typeface = Type.mono
                    setTextColor(Palette.now.sub)
                    setPadding(0, 0, 0, OperatorUi.dp(context, 6))
                    text = hostOf(at).ifEmpty { at }
                },
            )
            addView(summaryText)
            addView(fields)
            addView(progress.view)
            addView(nextBox)
        }
        val page = Screen.pinnedPage(this, initialTitle, body)
        // Capture title TextView inside pinned header so we can update it once the declaration loads.
        val header = page.getChildAt(0) as? LinearLayout
        headerTitleView = (header?.getChildAt(1) as? TextView) ?: TextView(this)
        setContentView(page)

        if (at.isEmpty() || name.isEmpty()) {
            progress.update("No node or action was specified.", listOf(actWords(at).unnamed), error = true)
            summaryText.visibility = View.GONE
            return
        }
        progress.update("Reading action details from node…", busy = true)
        Thread {
            val said = Provision.acts(by, at)
            runOnUiThread { found(said, name, query) }
        }.start()
    }

    private fun found(said: Result<String>, name: String, query: String?) {
        val text = said.getOrElse {
            summaryText.visibility = View.GONE
            progress.update(
                "Could not reach ${hostOf(at).ifEmpty { at }} to load this action.",
                listOf(actUnreached(at, "${it.message}")),
                error = true,
            )
            return
        }
        progress.update("", emptyList())
        when (val opened = actOpened(text, name, query, at)) {
            is Opened.Said -> {
                summaryText.visibility = View.GONE
                progress.update("This action is not available on the node.", listOf(opened.words), error = true)
            }
            is Opened.Form -> {
                act = opened.form.act
                headerTitleView.text = if (upgradeLabel != null && opened.form.act.name == "install") {
                    "Upgrade $upgradeLabel"
                } else {
                    opened.form.act.label
                }
                opened.form.answers.forEach { answers[it.name] = it.value }
                draw(opened.form)
            }
        }
    }

    private fun draw(form: Form) {
        val isUpgrade = upgradeLabel != null && form.act.name == "install"
        summaryText.text = form.act.help.ifBlank { form.heading }
        fields.removeAllViews()

        if (isUpgrade) {
            fields.addView(
                OperatorUi.card(
                    this,
                    accentBorder = OperatorUi.identityAccent(this, by),
                    topMarginDp = 4,
                    bottomMarginDp = 10,
                ).apply {
                    addView(
                        TextView(this@ActActivity).apply {
                            text = "In-place upgrade: $upgradeLabel"
                            textSize = 13.5f
                            typeface = Type.bold
                            setTextColor(Palette.now.ink)
                        },
                    )
                    addView(
                        TextView(this@ActActivity).apply {
                            textSize = 13f
                            setTextColor(Palette.now.sub)
                            setPadding(0, OperatorUi.dp(context, 4), 0, 0)
                            text = "Reuses the existing resource identity so member links, permissions, and stored data stay intact."
                        },
                    )
                },
            )
        }

        if (form.act.brings == Brings.HOST_KEY || form.act.brings == Brings.SIGNED_RUNNER) {
            fields.addView(
                OperatorUi.card(this, accentBorder = Palette.CROWN_GOLD, topMarginDp = 4, bottomMarginDp = 10).apply {
                    addView(
                        TextView(this@ActActivity).apply {
                            text = "Host key required"
                            textSize = 13.5f
                            typeface = Type.bold
                            setTextColor(Palette.now.warn)
                        },
                    )
                    addView(
                        TextView(this@ActActivity).apply {
                            textSize = 13f
                            setTextColor(Palette.now.ink)
                            setPadding(0, OperatorUi.dp(context, 4), 0, 0)
                            text = "Confirming derives your identity's restricted host key for this one action so the node can ask its server machine to carry it out."
                        },
                    )
                },
            )
        }

        if (form.fields.isNotEmpty()) {
            val formCard = OperatorUi.card(this, topMarginDp = 4, bottomMarginDp = 8)
            for ((idx, f) in form.fields.withIndex()) {
                if (idx > 0) formCard.addView(OperatorUi.divider(this, verticalMarginDp = 10))
                formCard.addView(
                    TextView(this).apply {
                        text = f.label
                        textSize = 13f
                        typeface = Type.bold
                        setTextColor(Palette.now.ink)
                        setPadding(0, 0, 0, OperatorUi.dp(context, 4))
                    },
                )
                formCard.addView(field(f))
            }
            fields.addView(formCard)
        }

        if (form.notes.isNotEmpty()) {
            for (note in form.notes) {
                fields.addView(
                    TextView(this).apply {
                        text = note
                        textSize = 12.5f
                        setTextColor(Palette.now.sub)
                        setPadding(0, OperatorUi.dp(context, 6), 0, OperatorUi.dp(context, 4))
                    },
                )
            }
        }

        val accent = OperatorUi.identityAccent(this, by)
        val submitLabel = if (isUpgrade) "Upgrade package" else form.make
        val confirmBtn = OperatorUi.primaryButton(this, submitLabel, fill = accent) { btn ->
            send(form.act, btn)
        }
        fields.addView(confirmBtn)
    }

    private fun picker(
        title: String,
        names: List<String>,
        start: Int,
        chose: (Int) -> Unit,
    ): OperatorUi.PickerControl {
        var selected = start.coerceIn(0, (names.size - 1).coerceAtLeast(0))
        val initial = names.getOrNull(selected).orEmpty()
        lateinit var control: OperatorUi.PickerControl
        control = OperatorUi.PickerControl(this, initial) {
            if (names.isEmpty()) return@PickerControl
            AlertDialog.Builder(this)
                .setTitle(title)
                .setSingleChoiceItems(names.toTypedArray(), selected) { dialog, which ->
                    selected = which
                    control.setText(names.getOrNull(which).orEmpty())
                    chose(which)
                    dialog.dismiss()
                }
                .setNegativeButton("Cancel", null)
                .show()
        }
        if (names.isNotEmpty()) chose(selected)
        return control
    }

    private fun day(seconds: Long): String =
        java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM).format(java.util.Date(seconds * 1000))

    private fun pickDate(chosen: (Long) -> Unit) {
        val now = java.util.Calendar.getInstance()
        android.app.DatePickerDialog(
            this,
            { _, year, month, dayOfMonth ->
                val end = java.util.Calendar.getInstance().apply {
                    set(year, month, dayOfMonth, 23, 59, 59)
                    set(java.util.Calendar.MILLISECOND, 0)
                }
                chosen(end.timeInMillis / 1000)
            },
            now.get(java.util.Calendar.YEAR),
            now.get(java.util.Calendar.MONTH),
            now.get(java.util.Calendar.DAY_OF_MONTH),
        ).show()
    }

    private fun field(f: Field): LinearLayout {
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        when (val d = f.drawn) {
            is Drawn.Flag -> box.addView(
                CheckBox(this).apply {
                    text = d.text
                    setTextColor(Palette.now.ink)
                    isChecked = d.on
                    setOnCheckedChangeListener { _, on -> answers[f.name] = if (on) "on" else "off" }
                },
            )
            is Drawn.Choice -> box.addView(
                RadioGroup(this).apply {
                    orientation = RadioGroup.VERTICAL
                    for ((i, one) in d.of.withIndex()) {
                        addView(
                            RadioButton(this@ActActivity).apply {
                                id = i + 1
                                text = one
                                setTextColor(Palette.now.ink)
                                isChecked = d.chosen?.toInt() == i
                            },
                        )
                    }
                    setOnCheckedChangeListener { _, id ->
                        d.of.getOrNull(id - 1)?.let { answers[f.name] = it }
                    }
                },
            )
            is Drawn.Several -> for (one in d.of) {
                box.addView(
                    CheckBox(this).apply {
                        text = one
                        setTextColor(Palette.now.ink)
                        isChecked = one in d.picked
                        setOnCheckedChangeListener { _, on ->
                            answers[f.name] = actSeveralChanged(answers[f.name].orEmpty(), one, on)
                        }
                    },
                )
            }
            is Drawn.Member -> {
                val me = Gateway.keyhash(by)?.let { Person(it, Gateway.defaultAlias(by).orEmpty()) }
                if (act?.name == "install" && f.name == "owner") {
                    // On `install`, the operator's own horizon is the only valid
                    // owner; lock the field instead of showing a contact picker.
                    val ownerHex = me?.hex ?: f.held
                    answers[f.name] = ownerHex
                    val displayName = me?.name?.takeIf { it.isNotBlank() }?.let { "You ($it) — your horizon" }
                        ?: "You — your horizon"
                    box.addView(
                        TextView(this).apply {
                            text = displayName
                            textSize = 14f
                            typeface = Type.bold
                            setTextColor(Palette.now.ink)
                            setPadding(
                                OperatorUi.dp(context, 12),
                                OperatorUi.dp(context, 10),
                                OperatorUi.dp(context, 12),
                                OperatorUi.dp(context, 10),
                            )
                            background = OperatorUi.roundedBg(
                                fill = Palette.now.ground,
                                stroke = Palette.now.rule,
                                radiusPx = OperatorUi.dp(context, 8),
                                strokePx = OperatorUi.dp(context, 1),
                            )
                        },
                    )
                } else {
                    val held = Gateway.contacts(by).map { c ->
                        Person(Provision.hex(c.keyhash), c.alias.orEmpty())
                    }
                    val list = actMembers(me, held, f.held)
                    val control = picker(f.label, list.names, list.start.toInt()) { pos ->
                        answers[f.name] = list.answers.getOrNull(pos).orEmpty()
                    }
                    box.addView(control.view)
                }
            }
            is Drawn.Expiry -> {
                val list = actExpiry(f.held, f.held.toLongOrNull()?.let { day(it) })
                lateinit var control: OperatorUi.PickerControl
                control = picker(f.label, list.names, list.start.toInt()) { at ->
                    val now = System.currentTimeMillis() / 1000
                    when (val lapsing = actExpiryChosen(at.toUInt(), now, f.held)) {
                        is Lapsing.At -> answers[f.name] = lapsing.seconds
                        is Lapsing.AskForADay -> pickDate { seconds ->
                            answers[f.name] = seconds.toString()
                            control.setText(actExpiryOn(day(seconds)))
                        }
                    }
                }
                box.addView(control.view)
            }
            is Drawn.Entry -> box.addView(
                OperatorUi.input(
                    this,
                    hint = d.hint,
                    value = f.held,
                    mono = true,
                ).apply {
                    addTextChangedListener(
                        object : TextWatcher {
                            override fun afterTextChanged(s: Editable?) {
                                answers[f.name] = s?.toString() ?: ""
                            }

                            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                        },
                    )
                },
            )
        }
        return box
    }

    private fun plainVerb(a: Act): String = when {
        a.name.contains("install") -> "Downloading image and installing package…"
        a.name.contains("upgrade") -> "Downloading updated image and restarting node…"
        a.name.contains("remove") || a.name.contains("uninstall") -> "Removing package from node…"
        a.name.contains("grant") -> "Updating access permissions…"
        a.name.contains("stop") || a.name.contains("restart") -> "Updating service state…"
        else -> "${a.label}…"
    }

    private fun send(a: Act, button: View) {
        val checkedFields = when (val checked = actChecked(a, answers)) {
            is Checked.Refused -> {
                progress.update(checked.words, error = true)
                return
            }
            is Checked.Fields -> checked.fields.map { it.name to it.value }.toMutableList()
        }
        val words = actWords(at)
        button.isEnabled = false
        button.alpha = 0.5f
        nextBox.visibility = View.GONE
        nextBox.removeAllViews()
        progress.update(plainVerb(a), busy = true)

        Thread {
            val brought = if (a.brings == Brings.HOST_KEY) Runner.bring(this, by, at) else null
            if (a.brings == Brings.HOST_KEY || a.brings == Brings.SIGNED_RUNNER) {
                val key = Gateway.hostRunnerPrivateKey(by)
                if (key == null) {
                    runOnUiThread {
                        progress.update(words.noKey, error = true)
                        button.isEnabled = true
                        button.alpha = 1f
                    }
                    return@Thread
                }
                checkedFields.add("key" to key)
            }
            if (a.brings == Brings.SIGNED_RUNNER) {
                val signed = Gateway.hostRunnerRefresh(by)
                if (signed == null) {
                    runOnUiThread {
                        progress.update(words.noRunner, error = true)
                        button.isEnabled = true
                        button.alpha = 1f
                    }
                    return@Thread
                }
                checkedFields.add("runner" to signed.runner)
                checkedFields.add("signature" to signed.signature)
            }
            val said = Provision.act(by, at, a.name, checkedFields)
            said.getOrNull()?.let { text ->
                OperatorStore.runnerSaid(text)?.let { v -> OperatorStore.recordRunner(this, by, at, v) }
            }
            runOnUiThread {
                button.isEnabled = true
                button.alpha = 1f
                if (said.isSuccess) {
                    val raw = said.getOrThrow().trim()
                    val plainDone = if (a.name.contains("install") && upgradeLabel != null) {
                        "Package upgraded. Existing data, resource identity, and permissions were preserved."
                    } else if (a.name.contains("install")) {
                        "Package installed. You hold all declared roles; choose who else may access it below."
                    } else {
                        "${a.label} completed."
                    }
                    progress.update(plainDone, listOf(raw))
                    nextBox.visibility = View.VISIBLE
                    actNext(said.getOrNull(), answers["resource"].orEmpty())?.let { next ->
                        nextBox.addView(
                            OperatorUi.primaryButton(
                                this,
                                words.chooseWho,
                                fill = OperatorUi.identityAccent(this, by),
                            ) {
                                startActivity(
                                    Intent(this, ActActivity::class.java)
                                        .putExtra("by", by)
                                        .putExtra("at", at)
                                        .putExtra("act", next.name)
                                        .putExtra("query", next.query),
                                )
                                finish()
                            },
                        )
                    }
                    nextBox.addView(
                        OperatorUi.secondaryButton(this, "Done") { finish() },
                    )
                } else {
                    val err = "${said.exceptionOrNull()?.message}" + (brought?.let { "\n($it)" } ?: "")
                    progress.update(
                        "Action did not complete — expand details for the node's reply.",
                        listOf(err),
                        error = true,
                    )
                }
            }
        }.start()
    }
}
