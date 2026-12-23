package dev.clak.kit

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Binder
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.ParcelFileDescriptor
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID
import java.util.concurrent.Executors

/**
 * An app that agents can use through Clak: declare its commands, then [connect]. The first time
 * Clak asks the user.
 *
 * [name] is the app's name, always the same; [title] what is open in it. Commands run one at a
 * time, on a thread of their own. [connect] and [disconnect] belong to the main thread, where
 * [onState] is called.
 */
class ClakProgram(
    context: Context,
    private val name: String,
    private val title: String,
    private val clak: String = "dev.clak.android",
    private val onState: (State) -> Unit = {},
) {
    enum class State {
        DISCONNECTED,

        /** The user is being asked, in Clak. */
        WAITING,
        CONNECTED,

        /** The user said no, or didn't answer. */
        DENIED,

        /** Clak isn't installed, or its hub isn't running. */
        UNAVAILABLE,
    }

    private class Command(val description: String, val schema: JSONObject, val run: (JSONObject) -> Any)

    private val context = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val commands = LinkedHashMap<String, Command>()
    private val instance = UUID.randomUUID().toString()
    private var link: Link? = null

    /**
     * Declares a command, before [connect]. [schema] is the JSON Schema of its arguments. [run]
     * returns text, or JSON content as docs/protocol.md describes it (an image); what it throws
     * is told to the agent.
     */
    fun command(
        name: String,
        description: String,
        schema: JSONObject = JSONObject("""{"type": "object"}"""),
        run: (JSONObject) -> Any,
    ) {
        commands[name] = Command(description, schema, run)
    }

    fun connect() {
        if (link != null) return
        val opened = Link()
        link = opened
        val service = Intent().setComponent(ComponentName(clak, "dev.clak.android.ConnectService"))
        if (!context.bindService(service, opened, Context.BIND_AUTO_CREATE)) end(opened, State.UNAVAILABLE)
    }

    fun disconnect() {
        link?.let { end(it, State.DISCONNECTED) }
    }

    /** One connection, from the binding to its end. On the main thread. */
    private fun end(ended: Link, state: State) {
        if (link !== ended) return
        link = null
        ended.close()
        context.unbindService(ended)
        onState(state)
    }

    private inner class Link : ServiceConnection {
        private val app = Binder()
        private var service: IClak? = null
        private var pipe: ParcelFileDescriptor? = null
        private val worker = Executors.newSingleThreadExecutor()

        override fun onServiceConnected(name: ComponentName, binder: IBinder) {
            if (link !== this || pipe != null) return
            val clak = IClak.Stub.asInterface(binder)
            service = clak
            // The hub isn't running, or Clak refuses this app.
            val opened = runCatching { clak.connect(app) }.getOrNull()
            if (opened == null) {
                end(this, State.UNAVAILABLE)
                return
            }
            pipe = opened
            Thread({ talk(opened) }, "clak").start()
        }

        override fun onServiceDisconnected(name: ComponentName) = end(this, State.DISCONNECTED)

        override fun onBindingDied(name: ComponentName) = end(this, State.DISCONNECTED)

        override fun onNullBinding(name: ComponentName) = end(this, State.UNAVAILABLE)

        fun close() {
            runCatching { service?.release(app) }
            // It also wakes the thread that reads.
            runCatching { pipe?.fileDescriptor?.let { android.system.Os.shutdown(it, android.system.OsConstants.SHUT_RDWR) } }
            runCatching { pipe?.close() }
            worker.shutdown()
        }

        private fun talk(pipe: ParcelFileDescriptor) {
            var last = State.DISCONNECTED
            fun tell(state: State) {
                main.post { if (link === this) onState(state) }
            }
            runCatching {
                val socket = WebSocket(
                    ParcelFileDescriptor.AutoCloseInputStream(pipe.dup()),
                    ParcelFileDescriptor.AutoCloseOutputStream(pipe.dup()),
                )
                socket.send(register().toString())
                while (true) {
                    val message = JSONObject(socket.receive() ?: break)
                    when (message.optString("type")) {
                        "waiting" -> tell(State.WAITING)
                        "registered" -> tell(State.CONNECTED)
                        "denied" -> last = State.DENIED
                        "call" -> worker.execute { answer(socket, message) }
                    }
                }
            }
            main.post { end(this, last) }
        }
    }

    private fun register() = JSONObject()
        .put("type", "register")
        .put("protocol", 1)
        .put("resource", JSONObject().put("app", name).put("title", title).put("instance_id", instance))
        .put(
            "tools",
            JSONArray(
                commands.map { (name, command) ->
                    JSONObject()
                        .put("name", name)
                        .put("description", command.description)
                        .put("input_schema", command.schema)
                },
            ),
        )

    private fun answer(socket: WebSocket, call: JSONObject) {
        val result = JSONObject().put("type", "result").put("call_id", call.getString("call_id"))
        val command = commands[call.optString("tool")]
        val done = runCatching {
            requireNotNull(command) { "No such command" }.run(call.optJSONObject("arguments") ?: JSONObject())
        }
        done.onSuccess { result.put("content", it) }
            .onFailure { result.put("content", it.message ?: it.toString()).put("is_error", true) }
        // The hub has gone: there is no one to tell.
        runCatching { socket.send(result.toString()) }
    }
}
