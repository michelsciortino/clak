package dev.clak.android

import org.json.JSONObject

/** What the screens show of the hub. Read and changed on the main thread. */
object HubState {
    /** The running hub's port. The bound service reads it from its own threads. */
    @Volatile
    var port: Int? = null
        private set
    var error: String? = null
        private set

    /** The open questions, the oldest first. */
    val questions = LinkedHashMap<String, JSONObject>()

    private val listeners = LinkedHashSet<() -> Unit>()

    fun listen(listener: () -> Unit) {
        listeners += listener
        listener()
    }

    fun forget(listener: () -> Unit) {
        listeners -= listener
    }

    fun running(port: Int) = change {
        this.port = port
        error = null
    }

    fun stopped(error: String? = null) = change {
        port = null
        this.error = error
        questions.clear()
    }

    fun asked(question: JSONObject) = change { questions[question.getString("id")] = question }

    fun closed(id: String) = change { questions.remove(id) }

    private fun change(what: () -> Unit) {
        what()
        listeners.toList().forEach { it() }
    }
}
