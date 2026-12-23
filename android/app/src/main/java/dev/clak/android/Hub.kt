package dev.clak.android

import java.util.function.Consumer

/** The hub, as the app uses it: one for the whole process. Objects travel as JSON. */
interface Hub {
    /**
     * Starts the hub on a folder of the app's, if it isn't running, and returns its port. [key] is
     * 32 bytes, for the secrets it keeps. Blocks.
     */
    fun start(home: String, key: ByteArray): Int

    /** Blocks. */
    fun stop()

    /** An app's connection. [socket] is a detached descriptor, the hub's from now on. */
    fun connect(socket: Int, packageName: String, certificate: String)

    /** The next question, withdrawal, message for the panel or app to reach; null once it has stopped. Blocks. */
    fun next(): String?

    /** `deny`, `block`, `once`, `session` or `approve`. False if the question is no longer open. */
    fun answer(id: String, answer: String, always: Boolean): Boolean

    /** What the user does on the panel, as the desktop's says it: `revoke`, `command_state`… */
    fun panel(message: String)

    /** Runs a command for the user, without questions. The answer comes on another thread. */
    fun run(resource: String, tool: String, arguments: String, done: Consumer<String>)

    /** What this app asks as an agent, with an agent's questions. The answer comes on another thread. */
    fun request(request: String, done: Consumer<String>)

    /**
     * The MCP servers: `{"do": "add_app", "name", "address"}`, `{"do": "add", "name", "url", "token"}`,
     * `{"do": "enable", "id", "on"}`, `retry` or `remove`. The answer, `ok` or an `error`, comes on
     * another thread.
     */
    fun servers(message: String, done: Consumer<String>)

    /** The app the hub asked for with `open`. [socket] is a detached descriptor, the hub's from now on. */
    fun opened(id: String, socket: Int)

    fun refused(id: String, why: String)

    /** Remote access: `{"do": "on", "tunnel", …}` with its settings, `off`, `pair`, or `{"do": "revoke", "id"}`. */
    fun remote(message: String)

    fun version(): String
}

/** The real one, in crates/clak-android. */
object NativeHub : Hub {
    init {
        System.loadLibrary("clak_android")
    }

    external override fun start(home: String, key: ByteArray): Int
    external override fun stop()
    external override fun connect(socket: Int, packageName: String, certificate: String)
    external override fun next(): String?
    external override fun answer(id: String, answer: String, always: Boolean): Boolean
    external override fun panel(message: String)
    external override fun run(resource: String, tool: String, arguments: String, done: Consumer<String>)
    external override fun request(request: String, done: Consumer<String>)
    external override fun servers(message: String, done: Consumer<String>)
    external override fun opened(id: String, socket: Int)
    external override fun refused(id: String, why: String)
    external override fun remote(message: String)
    external override fun version(): String
}

/** The process's hub. The tests put another here, before anything uses it. */
object Clak {
    private var other: Hub? = null

    val hub: Hub get() = other ?: NativeHub

    internal fun use(hub: Hub) {
        other = hub
    }
}
