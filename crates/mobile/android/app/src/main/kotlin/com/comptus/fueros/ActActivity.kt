package com.comptus.fueros

import android.app.Activity
import android.content.Context
import android.os.Bundle
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * **One act an instance declared, drawn from its declaration**
 * (`infra-client-requirements.md` §8.3; [Acts]).
 *
 * This screen has no knowledge of any act. It is handed a name, fetches
 * the instance's declaration, finds the act there, and draws a field per
 * declared parameter from the closed set of kinds — so a node that gains
 * an act gains a screen here without this client changing, which is what
 * §8.3's division is for.
 *
 * **Three things it does that the node's page cannot.**
 *
 *  - **It reaches the surface.** The surface is a socket on the machine,
 *    reached over the machine's ssh with a key derived from the signing
 *    seed ([Gateway.surface]), which a page in a frame has no way to.
 *  - **It brings the credential.** Where the declaration says the act
 *    needs the host key, this derives it from the signing seed for that
 *    one act — and **asks first**, because an act that reaches the
 *    operator's machine is one they should be looking at. The frame is
 *    isolated from the seed by design (§8.3, design §23.3), so this is the
 *    only place it could happen.
 *  - **It confirms.** Nothing is sent until the person says so. The
 *    declaration arrived from a node, a seized node is planned for (design
 *    §18.1), and the hints that pre-fill these fields came from that
 *    node's own page — so they are **text in a field and never an act**.
 */
class ActActivity : Activity() {
    /**
     * **The identity this screen acts for**, named by whoever opened it
     * [restructure step 4, 2026-11-14]: never read from the focus here,
     * so a screen opened for one identity cannot act for another.
     */
    private lateinit var by: String

    private lateinit var narration: TextView
    private lateinit var answer: TextView
    private lateinit var fields: LinearLayout

    /**
     * **The step an install leaves owed** (`light-client-requirements.md`
     * §10): a package's roles start bound to nobody, so an operator who
     * has just installed one is offered the grant, rather than left to
     * look for why it refuses them. Shown only once the node has said
     * that nothing reaches the resource.
     */
    private lateinit var granting: Button
    private var at: String = ""
    private var act: Acts.Act? = null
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

        narration = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.sub)
            text = "reading what $at declares…"
        }
        answer = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.muted)
        }
        fields = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        granting = Button(this).apply {
            text = "Choose who may reach it"
            visibility = android.view.View.GONE
        }

        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val g = Screen.gutter(this@ActActivity)
            setPadding(g, g, g, g)
            addView(narration)
            addView(fields)
            addView(answer)
            addView(granting)
        }
        val root = ScrollView(this).apply { addView(body) }
        Screen.insetting(root)
        setContentView(root)

        if (at.isEmpty() || name.isEmpty()) {
            narration.text = "No act was named."
            return
        }
        Thread {
            val said = Provision.acts(by, at)
            runOnUiThread { found(said, name, query) }
        }.start()
    }

    /** What came back from the declaration, and the act in it. */
    private fun found(said: Result<String>, name: String, query: String?) {
        val text = said.getOrElse {
            narration.text = "could not read what $at declares: ${it.message}"
            return
        }
        val declared = Acts.read(text).getOrElse {
            narration.text = "what $at declares does not read: ${it.message}"
            return
        }
        // **a vocabulary this client does not read is said, not guessed
        // at** (§8.3): the fields may mean something else in it
        if (!declared.understood) {
            narration.text = "that instance declares its acts in `${declared.surface}` and this " +
                "client reads `${Acts.SURFACE}`. A newer client will draw them."
            return
        }
        val a = declared.act(name)
        if (a == null) {
            narration.text = "`$name` is not an act $at declares. It may have been removed, or " +
                "this client may be older than the instance."
            return
        }
        val why = Acts.undrawable(a)
        if (why != null) {
            narration.text = why
            return
        }
        act = a
        answers.putAll(Acts.hints(a, query))
        draw(a)
    }

    private fun draw(a: Acts.Act) {
        narration.text = buildString {
            append(a.label)
            if (a.help.isNotEmpty()) {
                append("\n\n")
                append(a.help)
            }
            append("\n\non $at")
        }
        fields.removeAllViews()
        for (p in a.parameters) {
            fields.addView(label(p.label.ifEmpty { p.name }))
            fields.addView(field(p))
        }
        if (a.brings == Acts.Brings.SIGNED_RUNNER) {
            fields.addView(
                label(
                    "This act updates the program on the machine that limits what this node " +
                        "may ask of it, signed here with your own key, which the node never holds. " +
                        "This app does it by itself before any act that needs it.",
                ),
            )
        }
        if (a.brings == Acts.Brings.HOST_KEY) {
            fields.addView(
                label(
                    "This act asks the machine itself. Making it hands the instance the " +
                        "restricted key for its host, derived here for this one act and bound " +
                        "on the machine to one program.",
                ),
            )
        }
        fields.addView(
            Button(this).apply {
                text = "Make this act"
                setOnClickListener { send(a, this) }
            },
        )
    }

    private fun label(text: String) = TextView(this).apply {
        textSize = 12f
        typeface = Type.mono
        setTextColor(Palette.now.sub)
        setPadding(0, Screen.gutter(this@ActActivity), 0, 0)
        this.text = text
    }

    /** A list to choose one of, opened on `start`, telling `chose` each choice. */
    private fun picker(names: List<String>, start: Int, chose: (Int) -> Unit) =
        android.widget.Spinner(this).apply {
            adapter = android.widget.ArrayAdapter(
                this@ActActivity,
                android.R.layout.simple_spinner_dropdown_item,
                names,
            )
            setSelection(start.coerceIn(0, names.size - 1))
            onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
                override fun onItemSelected(
                    parent: android.widget.AdapterView<*>?,
                    view: android.view.View?,
                    position: Int,
                    id: Long,
                ) = chose(position)

                override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
            }
        }

    /** A day, as a person reads one. */
    private fun day(seconds: Long): String =
        java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM).format(java.util.Date(seconds * 1000))

    /** Ask for a day, and hand back the end of it in seconds since the epoch. */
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

    /**
     * One field for one declared parameter, from the closed set.
     *
     * **A hint pre-fills it and nothing more.** The value came from the
     * node's own page; it is shown where the person can see and change it,
     * which is the whole of what a bounce is for.
     */
    private fun field(p: Acts.Parameter): LinearLayout {
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val held = answers[p.name] ?: ""
        when (val k = p.kind) {
            is Acts.Kind.Flag -> box.addView(
                CheckBox(this).apply {
                    text = p.name
                    isChecked = held == "on"
                    answers[p.name] = if (isChecked) "on" else "off"
                    setOnCheckedChangeListener { _, on -> answers[p.name] = if (on) "on" else "off" }
                },
            )
            // **one of a list, and exactly one**: a group, so ticking one
            // unticks the rest without this screen redrawing itself from
            // inside a listener on a view it is about to remove
            is Acts.Kind.Choice -> box.addView(
                android.widget.RadioGroup(this).apply {
                    orientation = android.widget.RadioGroup.VERTICAL
                    for ((i, one) in k.of.withIndex()) {
                        addView(
                            android.widget.RadioButton(this@ActActivity).apply {
                                id = i + 1
                                this.text = one
                                isChecked = held == one
                            },
                        )
                    }
                    setOnCheckedChangeListener { _, id ->
                        k.of.getOrNull(id - 1)?.let { answers[p.name] = it }
                    }
                },
            )
            is Acts.Kind.Several -> {
                val picked = held.split(',').filter { it.isNotEmpty() }.toMutableSet()
                for (one in k.of) {
                    box.addView(
                        CheckBox(this).apply {
                            text = one
                            isChecked = one in picked
                            setOnCheckedChangeListener { _, on ->
                                if (on) picked.add(one) else picked.remove(one)
                                answers[p.name] = picked.joinToString(",")
                            }
                        },
                    )
                }
                answers[p.name] = picked.joinToString(",")
            }
            // **a person is chosen, never typed** [author, 2026-11-28]:
            // this identity first, then whoever it holds as a contact
            is Acts.Kind.Member -> {
                val me = Gateway.keyhash(by)?.let { Acts.Person(it, Gateway.defaultAlias(by).orEmpty()) }
                val held8 = Gateway.contacts(by).map { c ->
                    Acts.Person(Provision.hex(c.keyhash), c.alias.orEmpty())
                }
                val people = Acts.people(me, held8, held)
                val names = listOf("nobody chosen") + people.map { it.name }
                box.addView(
                    picker(names, 1 + people.indexOfFirst { it.hex == held }) { at ->
                        answers[p.name] = people.getOrNull(at - 1)?.hex ?: ""
                    },
                )
            }
            // **a time is chosen as never, a span or a date** [author,
            // 2026-11-28], and sent as the instance reads it
            is Acts.Kind.Expiry -> {
                val names = mutableListOf("never")
                names += Acts.SPANS.map { "in $it days" }
                names += "on a date…"
                val suggested = held.toLongOrNull()
                if (suggested != null) names += "as suggested: ${day(suggested)}"
                val start = if (suggested != null) names.size - 1 else 0
                var spinner: android.widget.Spinner? = null
                spinner = picker(names, start) { at ->
                    val now = System.currentTimeMillis() / 1000
                    when {
                        at == 0 -> answers[p.name] = ""
                        at <= Acts.SPANS.size -> answers[p.name] = Acts.lapsesIn(Acts.SPANS[at - 1], now)
                        at == Acts.SPANS.size + 1 -> pickDate { seconds ->
                            answers[p.name] = seconds.toString()
                            (spinner?.selectedView as? TextView)?.text = "on ${day(seconds)}"
                        }
                        else -> answers[p.name] = held
                    }
                }
                box.addView(spinner)
            }
            else -> box.addView(
                EditText(this).apply {
                    textSize = 13f
                    typeface = Type.mono
                    setText(held)
                    hint = when (k) {
                        is Acts.Kind.Number -> "a number, ${k.low} to ${k.high}"
                        is Acts.Kind.Text -> "text, at most ${k.max} characters"
                        is Acts.Kind.Keyhash -> "64 hex digits"
                        else -> p.name
                    }
                    addTextChangedListener(
                        object : android.text.TextWatcher {
                            override fun afterTextChanged(s: android.text.Editable?) {
                                answers[p.name] = s?.toString() ?: ""
                            }

                            override fun beforeTextChanged(
                                s: CharSequence?,
                                start: Int,
                                count: Int,
                                after: Int,
                            ) = Unit

                            override fun onTextChanged(
                                s: CharSequence?,
                                start: Int,
                                before: Int,
                                count: Int,
                            ) = Unit
                        },
                    )
                },
            )
        }
        return box
    }

    /**
     * Send it, once every declared bound holds.
     *
     * **The bounds are checked here because they were declared**: a number
     * outside its range is the instance's refusal, and meeting it on the
     * screen the person is looking at is better than meeting it after a
     * round trip.
     */
    private fun send(a: Acts.Act, button: Button) {
        for (p in a.parameters) {
            val given = answers[p.name] ?: ""
            // an empty optional field is left out rather than refused;
            // what the act needs, the instance names
            if (given.isEmpty()) continue
            val why = Acts.refused(p, given)
            if (why != null) {
                answer.text = "`${p.name}`: $why"
                return
            }
        }
        val fields = Acts.body(a, answers).toMutableList()
        button.isEnabled = false
        answer.text = "asking $at…"
        Thread {
            // **a machine behind this app is brought up first** [author,
            // 2026-11-17], unasked and unnamed: why it was not is said only
            // if the act fails too
            val brought = if (a.brings == Acts.Brings.HOST_KEY) Runner.bring(this, by, at) else null
            // **the credential, derived for this act and held no longer**:
            // the kernel holds the seed, and nothing of the key is written
            // down here or there
            if (a.brings == Acts.Brings.HOST_KEY || a.brings == Acts.Brings.SIGNED_RUNNER) {
                val key = Gateway.hostRunnerPrivateKey(by)
                if (key == null) {
                    runOnUiThread {
                        answer.text = "this device could not derive the key for that machine; " +
                            "is the kernel running under the identity that launched it?"
                        button.isEnabled = true
                    }
                    return@Thread
                }
                fields.add("key" to key)
            }
            if (a.brings == Acts.Brings.SIGNED_RUNNER) {
                val signed = Gateway.hostRunnerRefresh(by)
                if (signed == null) {
                    runOnUiThread {
                        answer.text = "this device could not sign the runner; is the kernel " +
                            "running under the identity that launched the machine?"
                        button.isEnabled = true
                    }
                    return@Thread
                }
                fields.add("runner" to signed.runner)
                fields.add("signature" to signed.signature)
            }
            val said = Provision.act(by, at, a.name, fields)
            // **what the machine now runs, recorded where the prompt reads it**
            said.getOrNull()?.let { text ->
                OperatorStore.runnerSaid(text)?.let { v -> OperatorStore.recordRunner(this, by, at, v) }
            }
            runOnUiThread {
                answer.text = said.fold(
                    { it.trim() },
                    { "${it.message}" + (brought?.let { why -> "\n($why)" } ?: "") },
                )
                button.isEnabled = true
                // **nobody may reach it yet, and the grant is the next
                // step** (§10): the node says so in a line of its own, and
                // the resource is the one this act named
                val resource = answers["resource"].orEmpty()
                if (Acts.ungranted(said.getOrNull()) && resource.isNotEmpty()) {
                    granting.visibility = android.view.View.VISIBLE
                    granting.setOnClickListener {
                        startActivity(
                            android.content.Intent(this, ActActivity::class.java)
                                .putExtra("by", by)
                                .putExtra("at", at)
                                .putExtra("act", "grant")
                                .putExtra("query", "resource=$resource"),
                        )
                    }
                }
            }
        }.start()
    }
}
