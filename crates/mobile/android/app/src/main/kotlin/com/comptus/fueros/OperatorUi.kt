package com.comptus.fueros

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.text.InputType
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView

/**
 * Shared visual components for the Screen 4 operator flows
 * ([OperatorActivity], [NodePageActivity], [OfferingActivity], [ActActivity]).
 *
 * Keeps card elevation, section hierarchy (everyday -> advanced -> destructive),
 * expandable plain-language progress, and pinstripe warning controls consistent
 * with Screen 2/3 ([ShellActivity], [Palette], [Crowns]).
 */
object OperatorUi {

    fun dp(context: Context, v: Int): Int =
        (v * context.resources.displayMetrics.density).toInt()

    /** The active identity's colour in the active palette (carries [Palette.RAIL_INK] >= 4.5:1). */
    fun identityAccent(context: Context, by: String?): Int =
        Identities.colourOf(Identities.identityColours(context), by)

    fun roundedBg(
        fill: Int,
        stroke: Int = Palette.now.rule,
        radiusPx: Int = 20,
        strokePx: Int = 2,
    ): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = radiusPx.toFloat()
        setColor(fill)
        if (strokePx > 0) setStroke(strokePx, stroke)
    }

    /** Standard raised card used across operator screens. */
    fun card(
        context: Context,
        accentBorder: Int? = null,
        topMarginDp: Int = 10,
        bottomMarginDp: Int = 4,
    ): LinearLayout = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        val p = dp(context, 14)
        setPadding(p, p, p, p)
        background = roundedBg(
            fill = Palette.now.sunken,
            stroke = accentBorder ?: Palette.now.rule,
            radiusPx = dp(context, 10),
            strokePx = dp(context, if (accentBorder != null) 2 else 1),
        )
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply {
            setMargins(0, dp(context, topMarginDp), 0, dp(context, bottomMarginDp))
        }
    }

    /** Primary screen/section heading matching User Options & Screen 2E styling. */
    fun heading(context: Context, title: String, topDp: Int = 18): TextView =
        TextView(context).apply {
            text = title
            textSize = 17f
            typeface = Type.bold
            setTextColor(Palette.now.ink)
            setPadding(0, dp(context, topDp), 0, dp(context, 6))
        }

    /** Bold subheading (e.g. explicit hardware sizing recommendation). */
    fun subheading(context: Context, title: String, topDp: Int = 4): TextView =
        TextView(context).apply {
            text = title
            textSize = 14.5f
            typeface = Type.bold
            setTextColor(Palette.now.ink)
            setPadding(0, dp(context, topDp), 0, dp(context, 4))
        }

    /**
     * Muted section divider matching User Options' `"Serving node"` and
     * `"Nodes you run"` subheadings ([ShellActivity.sectionHeading]: 13sp bold,
     * sentence case, `Palette.now.muted`).
     */
    fun sectionDivider(context: Context, title: String, topDp: Int = 18): TextView =
        TextView(context).apply {
            text = title
            textSize = 13f
            typeface = Type.bold
            setTextColor(Palette.now.muted)
            setPadding(0, dp(context, topDp), 0, dp(context, 4))
        }

    /** Quiet uppercase subtext label (used for compact form labels). */
    fun sectionHeading(context: Context, title: String, topDp: Int = 20): TextView =
        TextView(context).apply {
            text = title.uppercase()
            textSize = 11.5f
            typeface = Type.bold
            letterSpacing = 0.06f
            setTextColor(Palette.now.sub)
            setPadding(0, dp(context, topDp), 0, dp(context, 6))
        }

    /**
     * Prominent single-line selectable picker button (`Label ▾`) that clearly
     * stands out as an interactive control.
     */
    class PickerControl(
        context: Context,
        initialLabel: String,
        onClick: (View) -> Unit,
    ) {
        private val labelView = TextView(context).apply {
            text = initialLabel
            textSize = 15f
            typeface = Type.bold
            setTextColor(Palette.now.ink)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        val view: LinearLayout = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(context, 14), dp(context, 12), dp(context, 14), dp(context, 12))
            background = roundedBg(
                fill = Palette.now.control,
                stroke = Palette.now.rule,
                radiusPx = dp(context, 8),
                strokePx = dp(context, 1),
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply {
                setMargins(0, dp(context, 4), 0, dp(context, 6))
            }
            isClickable = true
            isFocusable = true
            setOnClickListener(onClick)
            addView(labelView)
            addView(
                TextView(context).apply {
                    text = "▾"
                    textSize = 15f
                    typeface = Type.bold
                    setTextColor(Palette.now.muted)
                    setPadding(dp(context, 10), 0, 0, 0)
                },
            )
        }

        fun setText(value: String) {
            labelView.text = value
        }
    }

    /**
     * Full-screen modal sheet wearing the standard russet pinned title bar
     * with a `‹` back arrow, so one-time flows follow the same screen
     * conventions as every other Activity (no "Close" button at the bottom).
     */
    fun fullScreenSheet(
        activity: Activity,
        title: String,
        body: View,
        trailing: List<View> = emptyList(),
    ): Dialog {
        val dialog = Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar)
        val root = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Palette.now.ground)
            addView(Screen.pinnedHeader(activity, title, trailing) { dialog.dismiss() })
            addView(
                ScrollView(activity).apply { addView(body) },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f),
            )
        }
        Screen.insetting(root)
        dialog.setContentView(root)
        dialog.window?.apply {
            setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            setBackgroundDrawable(ColorDrawable(Palette.now.ground))
            @Suppress("DEPRECATION")
            statusBarColor = Palette.RAIL
            @Suppress("DEPRECATION")
            navigationBarColor = Palette.now.ground
        }
        return dialog
    }

    /** Thin horizontal divider inside cards or between tiers. */
    fun divider(context: Context, verticalMarginDp: Int = 12): View = View(context).apply {
        setBackgroundColor(Palette.now.rule)
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            dp(context, 1).coerceAtLeast(1),
        ).apply {
            setMargins(0, dp(context, verticalMarginDp), 0, dp(context, verticalMarginDp))
        }
    }

    /** Compact status / role / category pill. */
    fun pill(
        context: Context,
        label: String,
        fg: Int = Palette.now.ink,
        bg: Int = Palette.now.control,
        border: Int = Palette.now.rule,
    ): TextView = TextView(context).apply {
        text = label
        textSize = 11.5f
        typeface = Type.bold
        setTextColor(fg)
        setPadding(dp(context, 9), dp(context, 3), dp(context, 9), dp(context, 3))
        background = roundedBg(fill = bg, stroke = border, radiusPx = dp(context, 99), strokePx = dp(context, 1))
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply {
            setMargins(0, 0, dp(context, 6), dp(context, 6))
        }
    }

    /** Primary filled action button (tappable TextView styled for consistent dark/light contrast). */
    fun primaryButton(
        context: Context,
        label: String,
        fill: Int = Palette.now.accent,
        ink: Int = if (fill == Palette.now.accent) Palette.now.onAccent else Palette.RAIL_INK,
        onClick: (View) -> Unit,
    ): TextView = TextView(context).apply {
        text = label
        textSize = 14.5f
        typeface = Type.bold
        gravity = Gravity.CENTER
        setTextColor(ink)
        setPadding(dp(context, 16), dp(context, 12), dp(context, 16), dp(context, 12))
        background = roundedBg(fill = fill, stroke = fill, radiusPx = dp(context, 8), strokePx = 0)
        isClickable = true
        isFocusable = true
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply {
            setMargins(0, dp(context, 6), 0, dp(context, 4))
        }
        setOnClickListener(onClick)
    }

    /** Secondary outlined action button. */
    fun secondaryButton(
        context: Context,
        label: String,
        onClick: (View) -> Unit,
    ): TextView = TextView(context).apply {
        text = label
        textSize = 14f
        typeface = Type.bold
        gravity = Gravity.CENTER
        setTextColor(Palette.now.ink)
        setPadding(dp(context, 14), dp(context, 11), dp(context, 14), dp(context, 11))
        background = roundedBg(
            fill = Palette.now.control,
            stroke = Palette.now.rule,
            radiusPx = dp(context, 8),
            strokePx = dp(context, 1),
        )
        isClickable = true
        isFocusable = true
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply {
            setMargins(0, dp(context, 6), 0, dp(context, 4))
        }
        setOnClickListener(onClick)
    }

    /**
     * Recoverable destructive control (e.g. forgetting a node locally):
     * muted orange ground with FN Gold dexter pinstripes.
     */
    fun cautionPinstripeButton(
        context: Context,
        label: String,
        subtitle: String? = null,
        onClick: ((View) -> Unit)? = null,
    ): LinearLayout = pinstripeButton(context, Palette.CAUTION_GROUND, label, subtitle, onClick)

    /**
     * Non-recoverable destructive control (e.g. destroying a live server):
     * muted red ground with FN Gold dexter pinstripes (matching 2E Remove identity).
     */
    fun dangerPinstripeButton(
        context: Context,
        label: String,
        subtitle: String? = null,
        onClick: ((View) -> Unit)? = null,
    ): LinearLayout = pinstripeButton(context, Palette.DANGER_GROUND, label, subtitle, onClick)

    private fun pinstripeButton(
        context: Context,
        ground: Int,
        label: String,
        subtitle: String?,
        onClick: ((View) -> Unit)?,
    ): LinearLayout = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER_VERTICAL
        background = Crowns.dangerPinstripe(
            ground = ground,
            stripe = Palette.CROWN_GOLD,
            radiusPx = dp(context, 10),
            strokePx = dp(context, 2),
            spacingPx = dp(context, 14),
        )
        setPadding(dp(context, 14), dp(context, 12), dp(context, 14), dp(context, 12))
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply {
            setMargins(0, dp(context, 8), 0, 0)
        }
        isClickable = true
        isFocusable = true
        if (onClick != null) setOnClickListener(onClick)
        addView(
            TextView(context).apply {
                text = label
                textSize = 15f
                typeface = Type.bold
                setTextColor(Palette.RAIL_INK)
            },
        )
        if (!subtitle.isNullOrBlank()) {
            addView(
                TextView(context).apply {
                    text = subtitle
                    textSize = 12f
                    setTextColor(Palette.RAIL_INK)
                    alpha = 0.88f
                    setPadding(0, dp(context, 2), 0, 0)
                },
            )
        }
    }

    /** Styled text input matching the dark/light theme. */
    fun input(
        context: Context,
        hint: String,
        value: String = "",
        numeric: Boolean = false,
        secret: Boolean = false,
        mono: Boolean = false,
    ): EditText = EditText(context).apply {
        this.hint = hint
        setText(value)
        textSize = 14.5f
        setTextColor(Palette.now.ink)
        setHintTextColor(Palette.now.sub)
        setPadding(dp(context, 12), dp(context, 10), dp(context, 12), dp(context, 10))
        background = roundedBg(
            fill = Palette.now.control,
            stroke = Palette.now.rule,
            radiusPx = dp(context, 8),
            strokePx = dp(context, 1),
        )
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply {
            setMargins(0, dp(context, 4), 0, dp(context, 8))
        }
        when {
            numeric -> inputType = InputType.TYPE_CLASS_NUMBER
            secret -> inputType = InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_VARIATION_PASSWORD or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            mono -> {
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                typeface = Type.mono
            }
            else -> inputType = InputType.TYPE_CLASS_TEXT
        }
    }

    /**
     * Plain-language progress banner with an unobtrusive `Details ▸` toggle
     * revealing raw logs on demand (hidden by default).
     */
    class ExpandableProgress(context: Context) {
        val view: LinearLayout
        private val spinner: ProgressBar
        private val summary: TextView
        private val toggle: TextView
        private val rawView: TextView
        private var expanded = false
        private val rawLines = mutableListOf<String>()

        init {
            spinner = ProgressBar(context).apply {
                isIndeterminate = true
                visibility = View.GONE
                val sz = dp(context, 18)
                layoutParams = LinearLayout.LayoutParams(sz, sz).apply {
                    marginEnd = dp(context, 10)
                }
            }
            summary = TextView(context).apply {
                textSize = 14f
                setTextColor(Palette.now.ink)
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            toggle = TextView(context).apply {
                text = "Details ▸"
                textSize = 12f
                typeface = Type.bold
                setTextColor(Palette.now.muted)
                setPadding(dp(context, 8), dp(context, 4), dp(context, 2), dp(context, 4))
                visibility = View.GONE
                isClickable = true
                isFocusable = true
                setOnClickListener {
                    expanded = !expanded
                    rawView.visibility = if (expanded) View.VISIBLE else View.GONE
                    text = if (expanded) "Details ▾" else "Details ▸"
                }
            }
            rawView = TextView(context).apply {
                textSize = 11.5f
                typeface = Type.mono
                setTextColor(Palette.now.muted)
                setTextIsSelectable(true)
                setPadding(dp(context, 10), dp(context, 8), dp(context, 10), dp(context, 8))
                background = roundedBg(
                    fill = Palette.now.ground,
                    stroke = Palette.now.rule,
                    radiusPx = dp(context, 6),
                    strokePx = dp(context, 1),
                )
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                ).apply {
                    topMargin = dp(context, 8)
                }
                visibility = View.GONE
            }
            val row = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                addView(spinner)
                addView(summary)
                addView(toggle)
            }
            view = card(context, topMarginDp = 8, bottomMarginDp = 8).apply {
                visibility = View.GONE
                addView(row)
                addView(rawView)
            }
        }

        fun update(
            plain: String,
            raw: List<String> = emptyList(),
            busy: Boolean = false,
            error: Boolean = false,
        ) {
            if (plain.isBlank() && raw.isEmpty()) {
                view.visibility = View.GONE
                return
            }
            view.visibility = View.VISIBLE
            spinner.visibility = if (busy) View.VISIBLE else View.GONE
            summary.text = plain
            summary.setTextColor(if (error) Palette.now.warn else Palette.now.ink)
            rawLines.clear()
            rawLines.addAll(raw.filter { it.isNotBlank() })
            if (rawLines.isNotEmpty()) {
                rawView.text = rawLines.joinToString("\n")
                toggle.visibility = View.VISIBLE
            } else {
                rawView.text = ""
                toggle.visibility = View.GONE
                rawView.visibility = View.GONE
                expanded = false
            }
        }

        fun appendRaw(plain: String, line: String, busy: Boolean = false, error: Boolean = false) {
            if (line.isNotBlank()) rawLines.add(line)
            update(plain, rawLines.toList(), busy = busy, error = error)
        }
    }
}
