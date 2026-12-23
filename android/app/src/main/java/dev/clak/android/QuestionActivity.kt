package dev.clak.android

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject

/**
 * A question of the hub, in full: who, what, on which program and for how long, in the same
 * order and words as on the desktop (docs/design-system.md).
 */
class QuestionActivity : Activity() {
    private var id: String? = null
    private val hubChanged = { if (id !in HubState.questions) next() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) window.setHideOverlayWindows(true)
        show(intent.getStringExtra(ID))
        HubState.listen(hubChanged)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        show(intent.getStringExtra(ID))
    }

    override fun onDestroy() {
        HubState.forget(hubChanged)
        super.onDestroy()
    }

    /** Another question that waits, or nothing more to ask. */
    private fun next() {
        val waiting = HubState.questions.keys.firstOrNull()
        if (waiting == null) finish() else show(waiting)
    }

    private fun show(asked: String?) {
        val question = HubState.questions[asked] ?: return
        id = asked
        setContentView(R.layout.question)
        keepClearOfTheBars(findViewById(R.id.page))
        text(R.id.title, question.getString("question"))
        text(R.id.warning, question.text("warning"))
        text(R.id.note, question.getString("note"))

        val facts = findViewById<LinearLayout>(R.id.facts)
        lines(facts, question.getJSONArray("who"))
        lines(facts, question.getJSONArray("what"))
        val commands = findViewById<LinearLayout>(R.id.commands)
        for (tool in question.getJSONArray("tools").objects()) {
            line(commands, listOfNotNull(tool.getString("name"), tool.text("note")).joinToString(" · "), tool.getString("description"))
            lines(commands, tool.getJSONArray("changes"))
            lines(commands, tool.getJSONArray("parameters"))
        }
        lines(commands, question.getJSONArray("arguments"))
        commands.visibility = if (commands.childCount == 0) View.GONE else View.VISIBLE

        val choices = question.optJSONObject("choices")
        val scopes = findViewById<RadioGroup>(R.id.scopes)
        for ((index, scope) in choices?.getJSONArray("scopes").orEmpty().withIndex()) {
            scopes.addView(
                RadioButton(this).apply {
                    id = View.generateViewId()
                    tag = scope.getString("value")
                    text = scope.getString("label")
                    minHeight = resources.getDimensionPixelSize(R.dimen.target)
                    isChecked = index == 0
                },
            )
        }
        val always = findViewById<CheckBox>(R.id.always)
        text(R.id.always, choices?.text("always"))

        val allow = findViewById<Button>(R.id.allow)
        fun scope() = scopes.findViewById<View>(scopes.checkedRadioButtonId)?.tag as String?
        fun label() = allow.setText(
            when (scope()) {
                "once" -> R.string.allow_once
                "session" -> R.string.allow_session
                "approve" -> R.string.approve
                else -> R.string.allow
            },
        )
        scopes.setOnCheckedChangeListener { _, _ -> label() }
        label()
        allow.setOnClickListener { answer(scope() ?: "once", always.isChecked) }
        findViewById<Button>(R.id.deny).setOnClickListener { answer("deny") }
        val block = findViewById<Button>(R.id.block)
        text(R.id.block, choices?.text("block"))
        block.setOnClickListener { answer("block") }

        // A tap meant for what was here before must not answer.
        val answers = listOf(allow, findViewById(R.id.deny), block)
        answers.forEach {
            it.isEnabled = false
            it.filterTouchesWhenObscured = true
        }
        allow.postDelayed({ answers.forEach { it.isEnabled = true } }, SETTLE)
    }

    private fun answer(answer: String, always: Boolean = false) {
        id?.let { HubService.answer(this, it, answer, always) }
    }

    private fun text(view: Int, text: String?) = with(findViewById<TextView>(view)) {
        this.text = text
        visibility = if (text.isNullOrEmpty()) View.GONE else View.VISIBLE
    }

    private fun lines(into: LinearLayout, lines: JSONArray) =
        lines.objects().forEach { line(into, it.getString("label"), it.getString("value")) }

    private fun line(into: ViewGroup, label: String, value: String) {
        val line = layoutInflater.inflate(R.layout.line, into, false)
        line.findViewById<TextView>(R.id.label).text = label
        line.findViewById<TextView>(R.id.value).text = value
        into.addView(line)
    }

    private fun JSONArray?.orEmpty() = this?.objects().orEmpty()

    companion object {
        private const val ID = "id"
        private const val SETTLE = 600L

        fun of(context: Context, id: String): Intent = Intent(context, QuestionActivity::class.java)
            .putExtra(ID, id)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
}
