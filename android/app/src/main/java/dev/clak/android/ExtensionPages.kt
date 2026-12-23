package dev.clak.android

import android.widget.LinearLayout
import dev.clak.android.Ui.Kind
import org.json.JSONObject

/** The apps with an extension for Clak: they connect by themselves, once the user has said yes. */
class ExtensionPages(private val activity: MainActivity, private val ui: Ui, private val commands: CommandPages) {
    private fun string(id: Int, vararg with: Any) = activity.getString(id, *with)

    private fun connected() = HubState.list("resources").filter { it.getJSONObject("origin").text("kind") == "package" }

    fun list(into: LinearLayout) {
        val connected = connected()
        val here = connected.mapNotNull { it.text("key") }.toSet()
        val away = HubState.list("apps").filter { it.getString("key") !in here }
        if (connected.isEmpty() && away.isEmpty()) return
        ui.section(into, string(R.string.extensions))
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

    fun program(into: LinearLayout, id: String) {
        val program = connected().find { it.getString("id") == id }
        if (program == null) {
            ui.title(into, string(R.string.programs), activity::back)
            ui.card(into) { ui.quiet(this, string(R.string.gone)) }
            return
        }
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
        commands.list(into, id)
        program.text("key")?.let { forget(into, it) }
    }

    private fun forget(into: LinearLayout, key: String) {
        ui.button(into, string(R.string.forget), Kind.DANGER) {
            Clak.hub.panel(JSONObject().put("type", "forget_app").put("key", key).toString())
        }
        ui.quiet(into, string(R.string.forget_detail)).setPadding(0, ui.size(R.dimen.space_1), 0, 0)
    }
}
