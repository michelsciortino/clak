package dev.clak.android

import android.graphics.BitmapFactory
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.Base64
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import dev.clak.android.Ui.Kind
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/** The apps that connect, their commands, and who may run them. */
class ProgramPages(private val activity: MainActivity, private val ui: Ui) {
    /** What the user wrote for a command, and what it returned: a question can come in between. */
    private class Draft {
        val fields = HashMap<String, String>()
        var running = false
        var answer: JSONObject? = null
    }

    private val drafts = HashMap<Place.Command, Draft>()

    /** The counts of the commands last asked for: other counts, other commands. */
    private var asked: String? = null

    private fun string(id: Int, vararg with: Any) = activity.getString(id, *with)

    private fun find(id: String) = HubState.list("resources").find { it.getString("id") == id }

    private fun tell(message: JSONObject) = Clak.hub.panel(message.toString())

    fun refresh(place: Place?) {
        val id = when (place) {
            is Place.Program -> place.id
            is Place.Command -> place.program
            else -> null
        }
        val key = id?.let(::find)?.text("cache")
        if (key == null) {
            asked = null
            return
        }
        val counts = HubState.list("commands").find { it.getString("key") == key }.toString()
        if (counts == asked) return
        asked = counts
        tell(JSONObject().put("type", "commands").put("key", key))
    }

    // --- the list ---------------------------------------------------------------------------

    fun list(into: LinearLayout) {
        ui.title(into, string(R.string.programs))
        if (HubState.port == null) {
            ui.card(into) { ui.quiet(this, string(R.string.hub_needed)) }
            return
        }
        val connected = HubState.list("resources")
        ui.section(into, string(R.string.connected))
        if (connected.isEmpty()) ui.card(into) { ui.quiet(this, string(R.string.no_programs)) }
        for (program in connected) {
            ui.card(into, { activity.go(Place.Program(program.getString("id"))) }) {
                ui.line(this, ui.iconOf(program.getJSONObject("origin").text("exe"))) {
                    val resource = program.getJSONObject("resource")
                    ui.text(this, resource.getString("app"), bold = true)
                    val count = program.getJSONArray("tools").length()
                    ui.quiet(this, "${resource.getString("title")} · ${activity.resources.getQuantityString(R.plurals.command_count, count, count)}")
                }
            }
        }
        val here = connected.mapNotNull { it.text("key") }.toSet()
        val away = HubState.list("apps").filter { it.getString("key") !in here }
        if (away.isEmpty()) return
        ui.section(into, string(R.string.allowed_apps))
        for (app in away) {
            ui.card(into) {
                ui.line(this, ui.iconOf(app.text("exe"))) {
                    ui.text(this, app.getString("name"), bold = true)
                    ui.quiet(this, string(R.string.allowed_when, activity.ago(app.getDouble("since"))))
                }
                forget(this, app.getString("key"))
            }
        }
    }

    private fun forget(into: LinearLayout, key: String) {
        ui.button(into, string(R.string.forget), Kind.DANGER) {
            tell(JSONObject().put("type", "forget_app").put("key", key))
        }
        ui.quiet(into, string(R.string.forget_detail)).setPadding(0, ui.size(R.dimen.space_1), 0, 0)
    }

    // --- one app ----------------------------------------------------------------------------

    fun program(into: LinearLayout, id: String) {
        val program = find(id) ?: return gone(into)
        val resource = program.getJSONObject("resource")
        val origin = program.getJSONObject("origin")
        ui.title(into, resource.getString("app"), activity::back)
        ui.card(into) {
            ui.line(this, ui.iconOf(origin.text("exe"))) {
                ui.text(this, resource.getString("title"), bold = true)
                ui.quiet(this, origin.text("exe").orEmpty(), mono = true)
                ui.quiet(this, string(R.string.connected_when, activity.ago(program.getDouble("since"))))
            }
        }
        ui.section(into, string(R.string.commands))
        for (command in commands(program)) {
            val name = command.getString("name")
            ui.card(into, { activity.go(Place.Command(id, name)) }) {
                ui.text(this, name, bold = true, mono = true)
                ui.quiet(this, command.text("description").orEmpty())
                when (command.getString("status")) {
                    "approved" -> ui.badge(this, string(R.string.state_approved), R.color.ok)
                    "off" -> ui.badge(this, string(R.string.state_off), R.color.danger)
                    else -> ui.badge(this, string(R.string.state_ask), R.color.caution)
                }
            }
        }
        program.text("key")?.let { forget(into, it) }
    }

    /** The ones it offers now, not those it had once. */
    private fun commands(program: JSONObject) =
        HubState.commands[program.text("cache")].orEmpty().filter { it.isNull("missing_since") }

    private fun gone(into: LinearLayout) {
        ui.title(into, string(R.string.programs), activity::back)
        ui.card(into) { ui.quiet(this, string(R.string.gone)) }
    }

    // --- one command ------------------------------------------------------------------------

    fun command(into: LinearLayout, place: Place.Command) {
        val program = find(place.program) ?: return gone(into)
        val command = commands(program).find { it.getString("name") == place.name } ?: return gone(into)
        ui.title(into, place.name, activity::back)
        ui.text(into, command.text("description").orEmpty())

        ui.section(into, string(R.string.who_may))
        ui.card(into) { states(this, program.getString("cache"), command) }

        ui.section(into, string(R.string.try_it))
        val draft = drafts.getOrPut(place, ::Draft)
        val schema = command.optJSONObject("input_schema")?.optJSONObject("properties") ?: JSONObject()
        ui.card(into) {
            for (name in schema.keys()) field(this, name, schema.optJSONObject(name), draft)
            ui.button(this, string(R.string.run), Kind.MAIN) {
                run(place, draft) { done -> Clak.hub.run(place.program, place.name, arguments(schema, draft).toString(), done) }
            }.isEnabled = !draft.running
            ui.button(this, string(R.string.run_as_agent)) {
                val request = JSONObject().put("op", "call").put("resource", program.getString("name"))
                    .put("tool", place.name).put("arguments", arguments(schema, draft))
                run(place, draft) { done -> Clak.hub.request(request.toString(), done) }
            }.isEnabled = !draft.running
        }
        if (draft.running) ui.quiet(into, string(R.string.running))
        draft.answer?.let { result(into, it) }
    }

    /** What happens when an agent runs it: the desktop's three choices. */
    private fun states(into: LinearLayout, key: String, command: JSONObject) {
        val now = when (command.getString("status")) {
            "approved" -> "approved"
            "off" -> "off"
            else -> "ask"
        }
        val group = RadioGroup(activity)
        for ((state, title, detail) in STATES) {
            val choice = RadioButton(activity).apply {
                id = View.generateViewId()
                tag = state
                text = activity.getString(title)
                minHeight = ui.size(R.dimen.target)
            }
            group.addView(choice, RadioGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            ui.quiet(group, string(detail)).setPadding(2 * ui.size(R.dimen.space_4), 0, 0, ui.size(R.dimen.space_2))
            if (state == now) group.check(choice.id)
        }
        group.setOnCheckedChangeListener { _, id ->
            val state = group.findViewById<View>(id)?.tag as String? ?: return@setOnCheckedChangeListener
            tell(
                JSONObject().put("type", "command_state").put("key", key).put("name", command.getString("name"))
                    // Approved as it was read here: if it has changed since, it isn't.
                    .put("state", state).put("digest", command.text("digest")),
            )
        }
        into.addView(group)
    }

    private fun field(into: LinearLayout, name: String, schema: JSONObject?, draft: Draft) {
        val label = ui.text(into, name, mono = true, size = R.dimen.text_small)
        schema?.text("description")?.let { ui.quiet(into, it) }
        val field = EditText(activity).apply {
            id = View.generateViewId()
            setText(draft.fields[name].orEmpty())
            inputType = when (schema?.optString("type")) {
                "integer", "number" ->
                    InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_SIGNED or InputType.TYPE_NUMBER_FLAG_DECIMAL
                else -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            }
            minHeight = ui.size(R.dimen.target)
            addTextChangedListener(
                object : TextWatcher {
                    override fun beforeTextChanged(text: CharSequence?, start: Int, count: Int, after: Int) = Unit
                    override fun onTextChanged(text: CharSequence?, start: Int, before: Int, count: Int) = Unit
                    override fun afterTextChanged(text: Editable) {
                        draft.fields[name] = text.toString()
                    }
                },
            )
        }
        label.labelFor = field.id
        into.addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    /** Text as it is; anything else as JSON, or as text if it isn't: the app will say what is wrong. */
    private fun arguments(schema: JSONObject, draft: Draft) = JSONObject().also { arguments ->
        for ((name, text) in draft.fields) {
            if (text.isEmpty()) continue
            val isText = schema.optJSONObject(name)?.optString("type") == "string"
            arguments.put(name, if (isText) text else runCatching { JSONTokener(text).nextValue() }.getOrDefault(text))
        }
    }

    private fun run(place: Place.Command, draft: Draft, call: (java.util.function.Consumer<String>) -> Unit) {
        draft.running = true
        draft.answer = null
        activity.call(call) { answer ->
            draft.running = false
            draft.answer = answer
            activity.redraw(place)
        }
        activity.redraw(place)
    }

    /** What the command returned: text, or blocks of text and images. */
    private fun result(into: LinearLayout, answer: JSONObject) {
        ui.section(into, string(R.string.result))
        ui.card(into) {
            val failed = !answer.optBoolean("ok")
            val content = if (failed) answer.opt("error") else answer.opt("content")
            if (failed || answer.optBoolean("is_error")) {
                ui.text(this, string(R.string.not_run), R.color.danger, bold = true)
            }
            val blocks = (content as? JSONArray)?.takeIf { it.optJSONObject(0)?.has("type") == true }?.objects()
            for (block in blocks.orEmpty()) {
                if (block.optString("type") == "image") image(this, block) else said(this, block.optString("text"))
            }
            if (blocks == null) {
                said(
                    this,
                    when (content) {
                        null, JSONObject.NULL, "" -> string(R.string.empty_result)
                        is JSONObject -> content.toString(2)
                        is JSONArray -> content.toString(2)
                        else -> content.toString()
                    },
                )
            }
        }
    }

    private fun said(into: LinearLayout, text: String) = ui.text(into, text).setTextIsSelectable(true)

    private fun image(into: LinearLayout, block: JSONObject) {
        val picture = runCatching {
            val bytes = Base64.decode(block.getString("data"), Base64.DEFAULT)
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
        }.getOrNull()
        if (picture == null) {
            said(into, block.optString("mimeType"))
            return
        }
        val view = ImageView(activity).apply {
            adjustViewBounds = true
            contentDescription = activity.getString(R.string.result)
            setImageBitmap(picture)
        }
        into.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    private companion object {
        val STATES = listOf(
            Triple("approved", R.string.state_approved, R.string.state_approved_detail),
            Triple("ask", R.string.state_ask, R.string.state_ask_detail),
            Triple("off", R.string.state_off, R.string.state_off_detail),
        )
    }
}
