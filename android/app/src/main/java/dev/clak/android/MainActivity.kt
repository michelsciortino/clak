package dev.clak.android

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.app.NotificationManager
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/** Starts and stops the hub, shows the connected apps and tries their commands. */
class MainActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var programs: LinearLayout
    private var shown = ""
    private val hubChanged = ::showHub

    /** The connected apps, while this screen is in front and the user has let it see them. */
    private val look = object : Runnable {
        override fun run() {
            if (HubState.port != null) {
                ask(JSONObject().put("op", "status")) { status ->
                    if (status.optBoolean("authorized")) list()
                }
            }
            main.postDelayed(this, 2000)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.main)
        keepClearOfTheBars(findViewById(R.id.page))
        programs = findViewById(R.id.programs)
        findViewById<TextView>(R.id.note).text = getString(R.string.prototype, Hub.version())
        findViewById<Button>(R.id.toggle).setOnClickListener {
            if (HubState.port == null) start() else startService(HubService.stopping(this))
        }
        findViewById<Button>(R.id.see).setOnClickListener { list() }
        HubState.listen(hubChanged)
    }

    override fun onResume() {
        super.onResume()
        inFront = true
        showHub()
        look.run()
    }

    override fun onPause() {
        inFront = false
        main.removeCallbacks(look)
        super.onPause()
    }

    override fun onDestroy() {
        HubState.forget(hubChanged)
        super.onDestroy()
    }

    private fun start() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 0)
        }
        HubService.start(this)
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        // The service was already running: only now can its notification be shown.
        if (results.firstOrNull() == PackageManager.PERMISSION_GRANTED) HubService.start(this)
        showHub()
    }

    private fun showHub() {
        val port = HubState.port
        val error = HubState.error
        findViewById<Button>(R.id.toggle).setText(if (port == null) R.string.start else R.string.stop)
        with(findViewById<TextView>(R.id.state)) {
            setText(
                when {
                    port != null -> R.string.hub_running
                    error != null -> R.string.hub_failed
                    else -> R.string.hub_stopped
                },
            )
            setTextColor(getColor(if (port != null) R.color.ok else if (error != null) R.color.danger else R.color.text))
        }
        with(findViewById<TextView>(R.id.detail)) {
            text = if (port != null) getString(R.string.hub_running_detail) else error
            visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
        }
        val silent = !getSystemService(NotificationManager::class.java).areNotificationsEnabled()
        findViewById<View>(R.id.silent).visibility = if (port != null && silent) View.VISIBLE else View.GONE
        findViewById<View>(R.id.see).visibility = if (port != null && shown.isEmpty()) View.VISIBLE else View.GONE
        if (port == null) {
            shown = ""
            programs.removeAllViews()
        }
    }

    /** Asks the hub as an agent. An answer that comes when the screen has gone is dropped. */
    private fun ask(request: JSONObject, then: (JSONObject) -> Unit) {
        runCatching {
            Hub.request(request.toString()) { answer ->
                main.post { if (!isDestroyed) then(JSONObject(answer)) }
            }
        }
    }

    private fun list() = ask(JSONObject().put("op", "list")) { answer ->
        val connected = answer.optJSONArray("resources")
        if (connected == null) {
            say(getString(R.string.not_allowed), answer.optString("error"))
        } else if (HubState.port != null && connected.toString() != shown) {
            shown = connected.toString()
            show(connected)
            showHub()
        }
    }

    private fun show(connected: JSONArray) {
        programs.removeAllViews()
        fun row(label: String, value: String) = layoutInflater.inflate(R.layout.line, programs, false).also {
            it.findViewById<TextView>(R.id.label).text = label
            it.findViewById<TextView>(R.id.value).text = value
            programs.addView(it)
        }
        if (connected.length() == 0) row(getString(R.string.programs), getString(R.string.no_programs))
        for (program in connected.objects()) {
            val count = program.getInt("tools")
            val row = row(program.getString("app"), resources.getQuantityString(R.plurals.commands, count, count))
            row.isClickable = true
            row.setBackgroundResource(R.drawable.row)
            row.setOnClickListener { commands(program.getString("name")) }
        }
    }

    private fun commands(program: String) =
        ask(JSONObject().put("op", "tools").put("resource", program)) { answer ->
            val tools = answer.optJSONArray("tools")?.objects().orEmpty()
            AlertDialog.Builder(this)
                .setTitle(program)
                .setItems(tools.map { it.getString("name") }.toTypedArray()) { _, which -> compose(program, tools[which]) }
                .setNegativeButton(R.string.close, null)
                .show()
        }

    /** The command's arguments, one field each, as text or as JSON. */
    private fun compose(program: String, tool: JSONObject) {
        val schema = tool.optJSONObject("input_schema")?.optJSONObject("properties") ?: JSONObject()
        val names = schema.keys().asSequence().toList()
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val side = resources.getDimensionPixelSize(R.dimen.dialog_side)
            setPadding(side, 0, side, 0)
        }
        val fields = names.associateWith { name -> EditText(this).apply { hint = name }.also(form::addView) }
        AlertDialog.Builder(this)
            .setTitle(tool.getString("name"))
            .setMessage(tool.getString("description"))
            .setView(form)
            .setPositiveButton(R.string.run) { _, _ ->
                val arguments = JSONObject()
                for ((name, field) in fields) {
                    val text = field.text.toString()
                    if (text.isEmpty()) continue
                    val isText = schema.optJSONObject(name)?.optString("type") == "string"
                    arguments.put(name, if (isText) text else runCatching { JSONTokener(text).nextValue() }.getOrDefault(text))
                }
                val call = JSONObject().put("op", "call").put("resource", program)
                    .put("tool", tool.getString("name")).put("arguments", arguments)
                ask(call) { answer ->
                    if (answer.optBoolean("ok")) {
                        result(tool.getString("name"), answer.opt("content"))
                    } else {
                        say(getString(R.string.not_run), answer.optString("error"))
                    }
                }
            }
            .setNegativeButton(R.string.cancel, null)
            .show()
    }

    /** What the command returned: text, or blocks of text and images. */
    private fun result(command: String, content: Any?) {
        val blocks = (content as? JSONArray)?.takeIf { it.optJSONObject(0)?.has("type") == true }
            ?: return say(command, content.toString())
        val view = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val side = resources.getDimensionPixelSize(R.dimen.dialog_side)
            setPadding(side, side, side, 0)
        }
        for (block in blocks.objects()) {
            if (block.optString("type") == "image") {
                val bytes = Base64.decode(block.getString("data"), Base64.DEFAULT)
                view.addView(
                    ImageView(this).apply {
                        adjustViewBounds = true
                        contentDescription = command
                        setImageBitmap(BitmapFactory.decodeByteArray(bytes, 0, bytes.size))
                    },
                )
            } else {
                view.addView(TextView(this).apply { text = block.optString("text") })
            }
        }
        AlertDialog.Builder(this).setTitle(command).setView(ScrollView(this).apply { addView(view) })
            .setPositiveButton(R.string.close, null).show()
    }

    private fun say(title: String, text: String) {
        AlertDialog.Builder(this).setTitle(title).setMessage(text).setPositiveButton(R.string.close, null).show()
    }

    companion object {
        /** Whether a question can open at once, over this screen. */
        var inFront = false
            private set
    }
}
