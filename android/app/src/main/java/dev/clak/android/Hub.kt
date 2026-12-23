package dev.clak.android

import java.util.function.Consumer

/** The hub, in crates/clak-android: one for the whole process. */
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

    /** The hub's next question or withdrawal, as JSON, or null once it has stopped. Blocks. */
    external fun next(): String?

    /** `deny`, `block`, `once`, `session` or `approve`. False if the question is no longer open. */
    external fun answer(id: String, answer: String, always: Boolean): Boolean

    /** What this app asks as an agent, in JSON. The answer comes on another thread. */
    external fun request(request: String, done: Consumer<String>)

    external fun version(): String
}
