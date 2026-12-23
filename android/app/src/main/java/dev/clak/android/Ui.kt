package dev.clak.android

import android.app.Activity
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/**
 * The parts the pages are made of, as `ui/panel-kit.js` is for the desktop: every size and
 * color comes from here (docs/design-system.md).
 */
class Ui(private val activity: Activity) {
    fun size(dimension: Int): Int = activity.resources.getDimensionPixelSize(dimension)

    private fun color(color: Int) = activity.getColor(color)

    fun text(
        into: LinearLayout,
        text: CharSequence,
        color: Int = R.color.text,
        size: Int = R.dimen.text_body,
        bold: Boolean = false,
        mono: Boolean = false,
    ): TextView = TextView(activity).also {
        it.text = text
        it.setTextColor(color(color))
        it.setTextSize(TypedValue.COMPLEX_UNIT_PX, activity.resources.getDimension(size))
        it.typeface = Typeface.create(if (mono) Typeface.MONOSPACE else Typeface.DEFAULT, if (bold) Typeface.BOLD else Typeface.NORMAL)
        into.addView(it, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    fun quiet(into: LinearLayout, text: CharSequence, mono: Boolean = false) =
        text(into, text, R.color.quiet, R.dimen.text_small, mono = mono)

    /** A page's title; inside a program or a question, with the way back. */
    fun title(into: LinearLayout, text: String, back: (() -> Unit)? = null) {
        val line = LinearLayout(activity).apply { gravity = Gravity.CENTER_VERTICAL }
        if (back != null) {
            val arrow = ImageView(activity).apply {
                setImageResource(R.drawable.ic_back)
                setColorFilter(color(R.color.text))
                setBackgroundResource(R.drawable.pressed)
                scaleType = ImageView.ScaleType.CENTER
                contentDescription = activity.getString(R.string.back)
                setOnClickListener { back() }
            }
            line.addView(arrow, LinearLayout.LayoutParams(size(R.dimen.target), size(R.dimen.target)))
        }
        val words = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        text(words, text, size = R.dimen.text_title, bold = true).isAccessibilityHeading = true
        line.addView(words, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        into.addView(line, below(R.dimen.space_3))
    }

    fun section(into: LinearLayout, text: String) {
        val heading = text(into, text, R.color.quiet, R.dimen.text_small, bold = true)
        heading.isAccessibilityHeading = true
        val space = size(R.dimen.space_2)
        heading.setPadding(size(R.dimen.space_1), space, 0, space)
    }

    /** A surface with [content]; with [click], the whole of it is a button. */
    fun card(into: LinearLayout, click: (() -> Unit)? = null, content: LinearLayout.() -> Unit): LinearLayout =
        LinearLayout(activity).also { card ->
            card.orientation = LinearLayout.VERTICAL
            card.setBackgroundResource(if (click == null) R.drawable.card else R.drawable.row)
            val side = size(R.dimen.space_4)
            card.setPadding(side, size(R.dimen.space_3), side, size(R.dimen.space_3))
            click?.let { act ->
                card.setOnClickListener { act() }
                card.minimumHeight = size(R.dimen.target)
            }
            card.content()
            into.addView(card, below(R.dimen.space_2))
        }

    /** A picture and, beside it, lines of text; [end] goes on the right. */
    fun line(into: LinearLayout, picture: Drawable?, end: View? = null, content: LinearLayout.() -> Unit) {
        val line = LinearLayout(activity).apply { gravity = Gravity.CENTER_VERTICAL }
        if (picture != null) {
            val tile = ImageView(activity).apply { setImageDrawable(picture) }
            val beside = LinearLayout.LayoutParams(size(R.dimen.tile), size(R.dimen.tile))
            beside.marginEnd = size(R.dimen.space_3)
            line.addView(tile, beside)
        }
        val words = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            content()
        }
        line.addView(words, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        if (end != null) line.addView(end)
        into.addView(line, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    /** A label and its value, one under the other. */
    fun fact(into: LinearLayout, label: String, value: String) {
        quiet(into, label).setPadding(0, size(R.dimen.space_1), 0, 0)
        text(into, value).setPadding(0, 0, 0, size(R.dimen.space_1))
    }

    enum class Kind { MAIN, PLAIN, DANGER }

    fun button(into: LinearLayout, text: String, kind: Kind = Kind.PLAIN, click: () -> Unit): Button =
        make(text, if (kind == Kind.MAIN) R.drawable.button else R.drawable.row, colorOf(kind), click).also {
            val place = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
            place.topMargin = size(R.dimen.space_2)
            into.addView(it, place)
        }

    /** A button that is only its words, for the end of a line. */
    fun words(text: String, kind: Kind = Kind.PLAIN, click: () -> Unit): Button =
        make(text, R.drawable.pressed, if (kind == Kind.PLAIN) R.color.quiet else colorOf(kind), click).apply {
            minWidth = 0
            minimumWidth = 0
        }

    private fun colorOf(kind: Kind) = when (kind) {
        Kind.MAIN -> R.color.accent_text
        Kind.PLAIN -> R.color.text
        Kind.DANGER -> R.color.danger
    }

    private fun make(text: String, background: Int, color: Int, click: () -> Unit) = Button(activity).apply {
        this.text = text
        isAllCaps = false
        stateListAnimator = null
        setBackgroundResource(background)
        setTextColor(color(color))
        setTextSize(TypedValue.COMPLEX_UNIT_PX, activity.resources.getDimension(R.dimen.text_body))
        val side = size(R.dimen.space_3)
        setPadding(side, 0, side, 0)
        minHeight = size(R.dimen.target)
        setOnClickListener { click() }
    }

    /** A label and, under it, where the user writes. Neither the system nor another app keeps it. */
    fun field(into: LinearLayout, label: CharSequence, value: String, type: Int, hint: String = "", mono: Boolean = false): EditText {
        val name = text(into, label, size = R.dimen.text_small, mono = mono)
        name.setPadding(0, size(R.dimen.space_3), 0, 0)
        val field = EditText(activity).apply {
            id = View.generateViewId()
            inputType = type
            this.hint = hint
            setText(value)
            minHeight = size(R.dimen.target)
            isSaveEnabled = false
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        }
        name.labelFor = field.id
        into.addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        return field
    }

    fun badge(into: LinearLayout, text: String, color: Int) {
        val badge = text(into, text, color, R.dimen.text_label, bold = true)
        badge.setBackgroundResource(R.drawable.badge)
        badge.setPadding(size(R.dimen.space_2), size(R.dimen.space_1) / 2, size(R.dimen.space_2), size(R.dimen.space_1) / 2)
        badge.layoutParams = LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = size(R.dimen.space_1) }
    }

    fun below(space: Int) = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = size(space) }

    /** An app's own icon, if Android lets Clak see the app. */
    fun iconOf(name: String?): Drawable? =
        name?.let { runCatching { activity.packageManager.getApplicationIcon(it) }.getOrNull() }
}
