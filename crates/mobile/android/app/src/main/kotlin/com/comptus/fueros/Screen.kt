package com.comptus.fueros

import android.app.Activity
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * **What every screen does about the system bars, in one place**
 * [2026-10-27].
 *
 * The defect this closes: a screen that set its padding and
 * `fitsSystemWindows` on the same view had that padding **replaced** by the
 * window insets rather than added to, so its own margins went, and the
 * bottom inset landed inside a `ScrollView` where it scrolls away — which
 * put the foot of every scrolling screen under the system navigation bar.
 * The thread's send box sat behind the gesture pill.
 *
 * `MeetActivity` had already met this and solved it by hand, with the
 * reason beside it: *Android 15 draws edge to edge and does not honour
 * `fitsSystemWindows` on a plain layout*. So the mechanism is not in doubt
 * and this is that mechanism, shared: **the insets are added to what a
 * view already carries, never substituted for it**, and they are added to
 * the frame rather than to the scrolling content, so nothing is ever drawn
 * under a bar in the first place.
 *
 * The arithmetic is kept apart from the view so a test on the JVM can say
 * it, which is the half that was wrong.
 */
object Screen {

    /**
     * **The side gutter every screen but the optical exchange carries**
     * (`Robot/light-client-screens.md`, the gutter rule).
     *
     * The ruling is *none on the optical exchange, very narrow everywhere
     * else* [author, 2026-10-27]. **This is the drawing's own number**,
     * not a guess at what narrow means: the artboards set 14 against a
     * 390-wide phone, so 14dp is that at any density. It stood at zero
     * while nothing was drawn to the design, which was what the framework
     * had been doing by accident, and read as text flush to the glass the
     * moment a screen was dark. One edit here moves every screen.
     */
    const val GUTTER_DP = 14

    /** The gutter in this screen's pixels. */
    fun gutter(context: android.content.Context): Int =
        (GUTTER_DP * context.resources.displayMetrics.density).toInt()

    /** A view's four paddings, or the four insets, in raw pixels. */
    data class Pad(val left: Int, val top: Int, val right: Int, val bottom: Int)

    /**
     * **The padding a frame carries once the bars are accounted for:
     * added, never substituted.** The whole of the defect was a
     * substitution, so this is the rule stated as arithmetic.
     */
    fun padding(own: Pad, bars: Pad): Pad =
        Pad(own.left + bars.left, own.top + bars.top, own.right + bars.right, own.bottom + bars.bottom)

    /**
     * Hold `frame` clear of the system bars for as long as it lives: its
     * own padding, plus whatever the bars take, re-applied whenever they
     * change — a keyboard, a rotation, a gesture bar that comes and goes.
     *
     * Called on the view the screen's content sits in: the `ScrollView`
     * where one is the content view, the root otherwise. The insets are
     * passed on rather than consumed, so a child that wants them still
     * sees them.
     */
    fun insetting(frame: View) {
        val own = Pad(frame.paddingLeft, frame.paddingTop, frame.paddingRight, frame.paddingBottom)
        frame.setOnApplyWindowInsetsListener { v, insets ->
            // **and the keyboard** [author, 2026-11-12]: the inset the IME
            // takes joins the bars', so a send box at the foot stays above
            // it rather than behind it; the union is the larger per side
            val b = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
            val p = padding(own, Pad(b.left, b.top, b.right, b.bottom))
            v.setPadding(p.left, p.top, p.right, p.bottom)
            insets
        }
        // **in case the bars were dispatched before this was set**: a
        // listener installed after the first pass would otherwise wait for
        // a rotation to take effect
        frame.requestApplyInsets()
    }

    /**
     * **Pinned header bar for options and sub-pages** [author, 2026-12-03]:
     * fixed at the top of the screen so it never scrolls with the content,
     * styled in the same russet colour as the left gutter ([Palette.RAIL])
     * with [Palette.RAIL_INK] text and `‹` back arrow.
     */
    fun pinnedHeader(
        context: android.content.Context,
        title: String,
        trailing: List<View> = emptyList(),
        onBack: (() -> Unit)? = null,
    ): LinearLayout {
        val d = context.resources.displayMetrics.density
        fun dp(v: Int) = (v * d).toInt()
        return LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Palette.RAIL)
            elevation = dp(2).toFloat()
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            )
            if (onBack != null) {
                setPadding(dp(8), dp(12), dp(16), dp(12))
                addView(
                    TextView(context).apply {
                        text = "‹"
                        textSize = 26f
                        setTextColor(Palette.RAIL_INK)
                        setPadding(dp(8), 0, dp(14), dp(2))
                        contentDescription = "Back"
                        isClickable = true
                        isFocusable = true
                        setOnClickListener { onBack() }
                    },
                )
            } else {
                setPadding(dp(16), dp(14), dp(16), dp(14))
            }
            addView(
                TextView(context).apply {
                    text = title
                    textSize = 19f
                    typeface = Type.bold
                    setTextColor(Palette.RAIL_INK)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                },
            )
            for (action in trailing) {
                addView(action)
            }
        }
    }

    /**
     * Wrap a scrolling content view beneath a pinned [pinnedHeader] bar,
     * keeping the header fixed at the top while [body] scrolls underneath.
     */
    fun pinnedPage(
        activity: Activity,
        title: String,
        body: View,
        scrollable: Boolean = true,
        trailing: List<View> = emptyList(),
        onBack: () -> Unit = { activity.finish() },
    ): LinearLayout {
        val root = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Palette.now.ground)
            addView(pinnedHeader(activity, title, trailing, onBack))
            val contentView: View = if (scrollable) {
                ScrollView(activity).apply { addView(body) }
            } else {
                body
            }
            addView(
                contentView,
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f),
            )
        }
        insetting(root)
        return root
    }
}
