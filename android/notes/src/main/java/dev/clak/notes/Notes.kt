package dev.clak.notes

import android.app.Application
import android.content.pm.ApplicationInfo
import android.os.Handler
import android.os.Looper
import dev.clak.kit.ClakProgram
import dev.clak.kit.ClakProgram.State
import org.json.JSONObject
import java.util.concurrent.FutureTask

/**
 * The note, and its connection to Clak. They belong to the app and not to its page, which Android
 * makes again at every turn of the phone. All of it is used on the main thread.
 */
class Notes : Application() {
    private val lines = mutableListOf<String>()
    val text get() = lines.joinToString("\n")

    lateinit var clak: ClakProgram
        private set
    var state = State.DISCONNECTED
        private set

    /** The page, while there is one to keep up to date. */
    var onChange: (() -> Unit)? = null

    override fun onCreate() {
        super.onCreate()
        clak = ClakProgram(this, name = "Notes", title = "Shopping", clak = clakHere()) {
            state = it
            onChange?.invoke()
        }
        clak.command("read", "The whole text of the note.") { onMain { text } }
        clak.command(
            "append",
            "Adds a line at the end of the note.",
            JSONObject(
                """{"type": "object", "required": ["line"],
                    "properties": {"line": {"type": "string", "description": "The line to add."}}}""",
            ),
        ) { arguments ->
            // What it throws is told to the agent.
            val line = arguments.getString("line")
            onMain {
                lines += line
                onChange?.invoke()
            }
            "added"
        }
    }

    /** A debug build looks for Clak's debug build, which has another name. */
    private fun clakHere(): String {
        val debug = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        return if (debug) "dev.clak.android.debug" else "dev.clak.android"
    }

    /** Commands run on a thread of their own. */
    private fun <T> onMain(what: () -> T): T {
        val task = FutureTask(what)
        Handler(Looper.getMainLooper()).post(task)
        return task.get()
    }
}
