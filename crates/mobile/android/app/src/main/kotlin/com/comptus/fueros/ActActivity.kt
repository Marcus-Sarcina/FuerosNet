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

/**
 * **One act an instance declared, drawn from its declaration**
 * (`infra-client-requirements.md` §8.3; `rhtn_shell::acts`).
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

        narration = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.sub)
            text = actWords(at).reading
        }
        answer = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.muted)
        }
        fields = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        granting = Button(this).apply {
            text = actWords(at).chooseWho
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
            narration.text = actWords(at).unnamed
            return
        }
        Thread {
            val said = Provision.acts(by, at)
            runOnUiThread { found(said, name, query) }
        }.start()
    }

    /**
     * What came back from the declaration, and the act in it. **Reading
     * it, finding the act under the resource the link names, and what its
     * form holds are `rhtn_shell::acts`'s** [author, 2026-11-29]; this
     * screen draws the form it is handed.
     */
    private fun found(said: Result<String>, name: String, query: String?) {
        val text = said.getOrElse {
            narration.text = actUnreached(at, "${it.message}")
            return
        }
        when (val opened = actOpened(text, name, query, at)) {
            is Opened.Said -> narration.text = opened.words
            is Opened.Form -> {
                act = opened.form.act
                opened.form.answers.forEach { answers[it.name] = it.value }
                draw(opened.form)
            }
        }
    }

    private fun draw(form: Form) {
        narration.text = form.heading
        fields.removeAllViews()
        for (f in form.fields) {
            fields.addView(label(f.label))
            fields.addView(field(f))
        }
        for (note in form.notes) fields.addView(label(note))
        fields.addView(
            Button(this).apply {
                text = form.make
                setOnClickListener { send(form.act, this) }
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
    private fun field(f: Field): LinearLayout {
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        when (val d = f.drawn) {
            is Drawn.Flag -> box.addView(
                CheckBox(this).apply {
                    text = d.text
                    isChecked = d.on
                    setOnCheckedChangeListener { _, on -> answers[f.name] = if (on) "on" else "off" }
                },
            )
            is Drawn.Choice -> box.addView(
                android.widget.RadioGroup(this).apply {
                    orientation = android.widget.RadioGroup.VERTICAL
                    for ((i, one) in d.of.withIndex()) {
                        addView(
                            android.widget.RadioButton(this@ActActivity).apply {
                                id = i + 1
                                this.text = one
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
                        isChecked = one in d.picked
                        setOnCheckedChangeListener { _, on ->
                            answers[f.name] = actSeveralChanged(answers[f.name].orEmpty(), one, on)
                        }
                    },
                )
            }
            is Drawn.Member -> {
                val me = Gateway.keyhash(by)?.let { Person(it, Gateway.defaultAlias(by).orEmpty()) }
                val held = Gateway.contacts(by).map { c ->
                    Person(Provision.hex(c.keyhash), c.alias.orEmpty())
                }
                val list = actMembers(me, held, f.held)
                box.addView(
                    picker(list.names, list.start.toInt()) { at ->
                        answers[f.name] = list.answers.getOrNull(at).orEmpty()
                    },
                )
            }
            is Drawn.Expiry -> {
                val list = actExpiry(f.held, f.held.toLongOrNull()?.let { day(it) })
                var spinner: android.widget.Spinner? = null
                spinner = picker(list.names, list.start.toInt()) { at ->
                    val now = System.currentTimeMillis() / 1000
                    when (val lapsing = actExpiryChosen(at.toUInt(), now, f.held)) {
                        is Lapsing.At -> answers[f.name] = lapsing.seconds
                        is Lapsing.AskForADay -> pickDate { seconds ->
                            answers[f.name] = seconds.toString()
                            (spinner?.selectedView as? TextView)?.text = actExpiryOn(day(seconds))
                        }
                    }
                }
                box.addView(spinner)
            }
            is Drawn.Entry -> box.addView(
                EditText(this).apply {
                    textSize = 13f
                    typeface = Type.mono
                    setText(f.held)
                    hint = d.hint
                    addTextChangedListener(
                        object : android.text.TextWatcher {
                            override fun afterTextChanged(s: android.text.Editable?) {
                                answers[f.name] = s?.toString() ?: ""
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

    private fun send(a: Act, button: Button) {
        val fields = when (val checked = actChecked(a, answers)) {
            is Checked.Refused -> {
                answer.text = checked.words
                return
            }
            is Checked.Fields -> checked.fields.map { it.name to it.value }.toMutableList()
        }
        val words = actWords(at)
        button.isEnabled = false
        answer.text = words.asking
        Thread {
            val brought = if (a.brings == Brings.HOST_KEY) Runner.bring(this, by, at) else null
            if (a.brings == Brings.HOST_KEY || a.brings == Brings.SIGNED_RUNNER) {
                val key = Gateway.hostRunnerPrivateKey(by)
                if (key == null) {
                    runOnUiThread {
                        answer.text = words.noKey
                        button.isEnabled = true
                    }
                    return@Thread
                }
                fields.add("key" to key)
            }
            if (a.brings == Brings.SIGNED_RUNNER) {
                val signed = Gateway.hostRunnerRefresh(by)
                if (signed == null) {
                    runOnUiThread {
                        answer.text = words.noRunner
                        button.isEnabled = true
                    }
                    return@Thread
                }
                fields.add("runner" to signed.runner)
                fields.add("signature" to signed.signature)
            }
            val said = Provision.act(by, at, a.name, fields)
            said.getOrNull()?.let { text ->
                OperatorStore.runnerSaid(text)?.let { v -> OperatorStore.recordRunner(this, by, at, v) }
            }
            runOnUiThread {
                answer.text = said.fold(
                    { it.trim() },
                    { "${it.message}" + (brought?.let { why -> "\n($why)" } ?: "") },
                )
                button.isEnabled = true
                // **the step an install leaves owed**, where the node said
                // nothing reaches the resource: which act, and on what, is
                // the shared crate's to say
                actNext(said.getOrNull(), answers["resource"].orEmpty())?.let { next ->
                    granting.visibility = android.view.View.VISIBLE
                    granting.setOnClickListener {
                        startActivity(
                            android.content.Intent(this, ActActivity::class.java)
                                .putExtra("by", by)
                                .putExtra("at", at)
                                .putExtra("act", next.name)
                                .putExtra("query", next.query),
                        )
                    }
                }
            }
        }.start()
    }
}
