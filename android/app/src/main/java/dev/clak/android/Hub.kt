package dev.clak.android

/** The hub, in crates/clak-android: one for the whole process. Its calls block. */
object Hub {
    init {
        System.loadLibrary("clak_android")
    }

    /** Starts the hub on a folder of the app's, if it isn't running, and returns its port. */
    external fun start(home: String): Int

    external fun stop()

    external fun version(): String
}
