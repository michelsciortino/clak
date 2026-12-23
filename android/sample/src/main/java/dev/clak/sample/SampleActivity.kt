package dev.clak.sample

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import dev.clak.kit.ClakProgram
import dev.clak.kit.ClakProgram.State
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.concurrent.FutureTask

/** The smallest app that agents can use through Clak: a note, and its picture. */
class SampleActivity : Activity() {
    private lateinit var note: EditText
    private lateinit var clak: ClakProgram
    private var state = State.DISCONNECTED

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.sample)
        note = findViewById(R.id.note)
        clak = ClakProgram(this, getString(R.string.app_name), "Note", CLAK, ::show)
        clak.command("read_note", "Returns the note.") { onScreen { note.text.toString() } }
        clak.command(
            "add_line",
            "Adds a line at the end of the note.",
            JSONObject(
                """{"type": "object", "required": ["line"],
                    "properties": {"line": {"type": "string", "description": "The line to add."}}}""",
            ),
        ) { arguments ->
            val line = arguments.getString("line")
            onScreen { note.append(if (note.text.isEmpty()) line else "\n$line") }
            "Added"
        }
        clak.command("draw_note", "Returns the note as a small picture.") { draw(onScreen { note.text.toString() }) }
        findViewById<Button>(R.id.toggle).setOnClickListener {
            if (state == State.CONNECTED || state == State.WAITING) clak.disconnect() else clak.connect()
        }
        show(State.DISCONNECTED)
    }

    override fun onDestroy() {
        clak.disconnect()
        super.onDestroy()
    }

    private fun show(state: State) {
        this.state = state
        findViewById<TextView>(R.id.state).setText(
            when (state) {
                State.DISCONNECTED -> R.string.disconnected
                State.WAITING -> R.string.waiting
                State.CONNECTED -> R.string.connected
                State.DENIED -> R.string.denied
                State.UNAVAILABLE -> R.string.unavailable
            },
        )
        val on = state == State.CONNECTED || state == State.WAITING
        findViewById<Button>(R.id.toggle).setText(if (on) R.string.disconnect else R.string.connect)
    }

    /** Commands run on a thread of their own; the views belong to the main one. */
    private fun <T> onScreen(what: () -> T): T {
        val task = FutureTask(what)
        Handler(Looper.getMainLooper()).post(task)
        return task.get()
    }

    private fun draw(text: String): JSONArray {
        val picture = Bitmap.createBitmap(480, 320, Bitmap.Config.ARGB_8888)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.BLACK
            textSize = 28f
        }
        with(Canvas(picture)) {
            drawColor(Color.WHITE)
            text.lines().take(8).forEachIndexed { row, line -> drawText(line, 24f, 48f + row * 36f, paint) }
        }
        val png = ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val image = JSONObject().put("type", "image").put("mimeType", "image/png")
            .put("data", Base64.encodeToString(png.toByteArray(), Base64.NO_WRAP))
        return JSONArray().put(image)
    }

    private companion object {
        /** The prototype, until there is a release. */
        const val CLAK = "dev.clak.android.debug"
    }
}
