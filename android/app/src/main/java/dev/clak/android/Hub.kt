package dev.clak.android

import java.util.function.Consumer

/** The hub, in crates/clak-android: one for the whole process. Objects travel as JSON. */
object Hub {
    init {
        System.loadLibrary("clak_android")
    }

    /** Starts the hub on a folder of the app's, if it isn't running, and returns its port. Blocks. */
    external fun start(home: String): Int

    /** Blocks. */
    external fun stop()

    /** An app's connection. [socket] is a detached descriptor, the hub's from now on. */
    external fun connect(socket: Int, packageName: String, certificate: String)

    /** The next question, withdrawal or message for the panel, or null once it has stopped. Blocks. */
    external fun next(): String?

    /** `deny`, `block`, `once`, `session` or `approve`. False if the question is no longer open. */
    external fun answer(id: String, answer: String, always: Boolean): Boolean

    /** What the user does on the panel, as the desktop's says it: `revoke`, `command_state`… */
    external fun panel(message: String)

    /** Runs a command for the user, without questions. The answer comes on another thread. */
    external fun run(resource: String, tool: String, arguments: String, done: Consumer<String>)

    /** What this app asks as an agent, with an agent's questions. The answer comes on another thread. */
    external fun request(request: String, done: Consumer<String>)

    /** Remote access: `{"do": "on", "tunnel", …}` with its settings, `off`, `pair`, or `{"do": "revoke", "id"}`. */
    external fun remote(message: String)

    external fun version(): String
}
