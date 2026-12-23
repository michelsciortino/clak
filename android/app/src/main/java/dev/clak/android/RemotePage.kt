package dev.clak.android

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.text.format.DateFormat
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import dev.clak.android.Ui.Kind
import org.json.JSONObject
import java.util.Date

/** Remote access: the tunnel, the address to give an agent, and who has signed in. */
class RemotePage(private val activity: MainActivity, private val ui: Ui) {
    private val settings = TunnelSettings(activity)
    private var tunnel = settings.chosen

    /** While the user can write in them. */
    private var fields = emptyMap<Setting, EditText>()

    /** The state the page was drawn from. */
    private var drawn: JSONObject? = null

    private fun string(id: Int, vararg with: Any) = activity.getString(id, *with)

    private fun clock(epoch: Double) = DateFormat.getTimeFormat(activity).format(Date((epoch * 1000).toLong()))

    /** Whether the user can be writing in it, and nothing has changed. */
    fun holds() = fields.isNotEmpty() && drawn === HubState.remote

    fun draw(into: LinearLayout) {
        val remote = HubState.remote
        drawn = remote
        fields = emptyMap()
        ui.title(into, string(R.string.remote), activity::back)
        if (HubState.port == null) {
            ui.card(into) { ui.quiet(this, string(R.string.hub_needed)) }
            return
        }
        when {
            remote.optBoolean("on") -> on(into, remote)
            remote.optBoolean("starting") -> ui.card(into) {
                ui.text(this, string(R.string.remote_starting), bold = true)
                ui.button(this, string(R.string.cancel)) { say("off") }
            }
            else -> off(into, remote)
        }
        agents(into, remote)
    }

    // --- off --------------------------------------------------------------------------------

    private fun off(into: LinearLayout, remote: JSONObject) {
        ui.card(into) {
            ui.text(this, string(R.string.remote_off), bold = true)
            ui.quiet(this, string(R.string.remote_off_detail))
            remote.text("error")?.let { ui.text(this, it, R.color.danger, R.dimen.text_small) }
        }
        ui.section(into, string(R.string.tunnel))
        ui.card(into) {
            choice(this)
            ui.text(this, string(tunnel.detail))
            ui.text(this, string(tunnel.reads), R.color.caution, R.dimen.text_small)
            ui.button(this, string(tunnel.helpTitle)) { open(tunnel.help) }
            fields = tunnel.settings.associateWith { field(this, it) }
            ui.button(this, string(R.string.remote_turn_on), Kind.MAIN, ::turnOn)
            if (tunnel.settings.any { it.secret && settings.has(tunnel, it) }) {
                ui.button(this, string(R.string.tunnel_forget), Kind.DANGER) {
                    settings.forget(tunnel)
                    activity.redraw(Place.Remote)
                }
            }
        }
    }

    private fun choice(into: LinearLayout) {
        val group = RadioGroup(activity)
        for (kind in Tunnels) {
            val button = RadioButton(activity).apply {
                id = View.generateViewId()
                text = string(kind.title)
                minHeight = ui.size(R.dimen.target)
            }
            group.addView(button, RadioGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            if (kind == tunnel) group.check(button.id)
            button.setOnClickListener {
                tunnel = kind
                activity.redraw(Place.Remote)
            }
        }
        into.addView(group)
    }

    private fun field(into: LinearLayout, setting: Setting): EditText {
        val name = ui.text(into, string(setting.label), size = R.dimen.text_small)
        name.setPadding(0, ui.size(R.dimen.space_3), 0, 0)
        val field = EditText(activity).apply {
            id = View.generateViewId()
            inputType = setting.type
            // A secret that is already here isn't shown.
            hint = string(if (setting.secret && settings.has(tunnel, setting)) R.string.saved else setting.hint)
            if (!setting.secret) setText(settings.read(tunnel, setting))
            minHeight = ui.size(R.dimen.target)
            // Android makes the window again when the theme changes, and would keep what is written.
            isSaveEnabled = false
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        }
        name.labelFor = field.id
        into.addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        return field
    }

    private fun turnOn() {
        val values = fields.mapValues { (setting, field) ->
            val written = field.text.toString().trim()
            if (written.isEmpty() && setting.secret) settings.read(tunnel, setting) else written
        }
        val missing = values.entries.firstOrNull { (setting, value) -> setting.needed && value.isEmpty() }?.key
        if (missing != null) {
            fields[missing]?.error = string(R.string.needed)
            fields[missing]?.requestFocus()
            return
        }
        values.forEach { (setting, value) -> settings.write(tunnel, setting, value) }
        settings.chosen = tunnel
        say("on") {
            put("tunnel", tunnel.name)
            values.forEach { (setting, value) -> put(setting.name, value) }
        }
    }

    // --- on ---------------------------------------------------------------------------------

    private fun on(into: LinearLayout, remote: JSONObject) {
        ui.card(into) {
            ui.text(this, string(R.string.remote_on), R.color.ok, bold = true)
            ui.quiet(this, string(R.string.remote_until, clock(remote.getDouble("until"))))
            ui.button(this, string(R.string.remote_turn_off)) { say("off") }
        }
        val address = remote.getString("address")
        ui.section(into, string(R.string.address))
        ui.card(into) {
            ui.text(this, address, mono = true).setTextIsSelectable(true)
            ui.quiet(this, string(R.string.address_detail))
            ui.button(this, string(R.string.copy)) {
                val clipboard = activity.getSystemService(ClipboardManager::class.java)
                clipboard.setPrimaryClip(ClipData.newPlainText(string(R.string.address), address))
            }
            ui.button(this, string(R.string.share)) {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, address)
                activity.startActivity(Intent.createChooser(send, null))
            }
        }
        ui.section(into, string(R.string.sign_in))
        ui.card(into) {
            val until = remote.optDouble("pairing_until", 0.0)
            if (until * 1000 > System.currentTimeMillis()) {
                ui.text(this, string(R.string.pairing), R.color.caution, bold = true)
                ui.quiet(this, string(R.string.pairing_detail, clock(until)))
            } else {
                ui.quiet(this, string(R.string.sign_in_detail))
                ui.button(this, string(R.string.connect_agent), Kind.MAIN) { say("pair") }
            }
        }
    }

    private fun agents(into: LinearLayout, remote: JSONObject) {
        val agents = remote.optJSONArray("agents")?.objects().orEmpty()
        if (agents.isEmpty()) return
        ui.section(into, string(R.string.signed_in))
        for (agent in agents) ui.card(into) {
            val revoke = ui.words(string(R.string.revoke), Kind.DANGER) { say("revoke") { put("id", agent.getString("id")) } }
            ui.line(this, null, revoke) {
                ui.text(this, agent.getString("name"), bold = true)
                ui.quiet(this, agent.getString("from"))
                ui.quiet(this, string(R.string.signed_in_when, activity.ago(agent.getDouble("since"))))
                ui.quiet(this, string(R.string.used_when, activity.ago(agent.getDouble("last"))))
            }
        }
    }

    private fun say(what: String, with: JSONObject.() -> Unit = {}) {
        // The hub can have stopped in the meantime: the page is about to say so.
        runCatching { Clak.hub.remote(JSONObject().put("do", what).apply(with).toString()) }
    }

    private fun open(page: String) {
        runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page))) }
    }
}
