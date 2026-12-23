package dev.clak.android

import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import dev.clak.android.Ui.Kind
import org.json.JSONArray

/**
 * A question of the hub, in full: who, what, on which program and for how long, in the same
 * order and words as on the desktop (docs/design-system.md). Leaving the page is not an answer.
 */
class QuestionPage(private val activity: MainActivity, private val ui: Ui) {
    private fun string(id: Int) = activity.getString(id)

    fun draw(into: LinearLayout, id: String) {
        ui.title(into, string(R.string.question), activity::back)
        val question = HubState.questions[id] ?: return
        ui.text(into, question.getString("question"), bold = true).setPadding(0, 0, 0, ui.size(R.dimen.space_3))
        question.text("warning")?.let { warning ->
            ui.text(into, warning, R.color.caution).apply {
                setBackgroundResource(R.drawable.caution)
                val side = ui.size(R.dimen.space_3)
                setPadding(side, side, side, side)
                layoutParams = ui.below(R.dimen.space_2)
            }
        }
        ui.card(into) {
            lines(this, question.getJSONArray("who"))
            lines(this, question.getJSONArray("what"))
        }
        val tools = question.getJSONArray("tools").objects()
        val arguments = question.getJSONArray("arguments")
        if (tools.isNotEmpty() || arguments.length() > 0) {
            ui.card(into) {
                for (tool in tools) {
                    ui.text(this, listOfNotNull(tool.getString("name"), tool.text("note")).joinToString(" · "), bold = true, mono = true)
                    ui.quiet(this, tool.getString("description")).setPadding(0, 0, 0, ui.size(R.dimen.space_2))
                    lines(this, tool.getJSONArray("changes"))
                    lines(this, tool.getJSONArray("parameters"))
                }
                lines(this, arguments)
            }
        }
        ui.quiet(into, question.getString("note"))

        val choices = question.optJSONObject("choices")
        val scopes = RadioGroup(activity)
        for (scope in choices?.optJSONArray("scopes")?.objects().orEmpty()) {
            val choice = RadioButton(activity).apply {
                this.id = View.generateViewId()
                tag = scope.getString("value")
                text = scope.getString("label")
                minHeight = ui.size(R.dimen.target)
            }
            scopes.addView(choice, RadioGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            // The first is the narrowest.
            if (scopes.childCount == 1) scopes.check(choice.id)
        }
        into.addView(scopes, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        val always = choices?.text("always")?.let { words ->
            CheckBox(activity).apply {
                text = words
                minHeight = ui.size(R.dimen.target)
                into.addView(this, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            }
        }

        fun scope() = scopes.findViewById<View>(scopes.checkedRadioButtonId)?.tag as String?
        fun label() = string(
            when (scope()) {
                "once" -> R.string.allow_once
                "session" -> R.string.allow_session
                "approve" -> R.string.approve
                else -> R.string.allow
            },
        )
        fun answer(answer: String, always: Boolean = false) {
            HubService.answer(activity, id, answer, always)
        }
        val allow = ui.button(into, label(), Kind.MAIN) { answer(scope() ?: "once", always?.isChecked == true) }
        scopes.setOnCheckedChangeListener { _, _ -> allow.text = label() }
        val deny = ui.button(into, string(R.string.deny)) { answer("deny") }
        val block = choices?.text("block")?.let { ui.button(into, it, Kind.DANGER) { answer("block") } }

        // A tap meant for what was here before must not answer.
        val answers = listOfNotNull(allow, deny, block)
        answers.forEach {
            it.isEnabled = false
            it.filterTouchesWhenObscured = true
        }
        allow.postDelayed({ answers.forEach { it.isEnabled = true } }, SETTLE)
    }

    private fun lines(into: LinearLayout, lines: JSONArray) =
        lines.objects().forEach { ui.fact(into, it.getString("label"), it.getString("value")) }

    private companion object {
        const val SETTLE = 600L
    }
}
