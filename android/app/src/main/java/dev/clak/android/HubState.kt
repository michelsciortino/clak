package dev.clak.android

import org.json.JSONObject

/** What the screen shows of the hub. Read and changed on the main thread. */
object HubState {
    /** The running hub's port. The bound service reads it from its own threads. */
    @Volatile
    var port: Int? = null
        private set
    var error: String? = null
        private set

    /** The hub's snapshot, the one the desktop's panel draws: agents, programs, permissions. */
    var snapshot = JSONObject()
        private set

    /** Remote access, as the hub says it: `on`, `starting`, `error`, `address`, `agents`… */
    var remote = JSONObject()
        private set

    /** The programs' commands by the program's key, asked with `commands`. */
    val commands = HashMap<String, List<JSONObject>>()

    /** The newest last. */
    val log = ArrayDeque<JSONObject>()

    /** The open questions, the oldest first. */
    val questions = LinkedHashMap<String, JSONObject>()

    private val listeners = LinkedHashSet<() -> Unit>()

    fun list(name: String): List<JSONObject> = snapshot.optJSONArray(name)?.objects().orEmpty()

    fun listen(listener: () -> Unit) {
        listeners += listener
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
        snapshot = JSONObject()
        remote = JSONObject()
        commands.clear()
        questions.clear()
    }

    fun asked(question: JSONObject) = change { questions[question.getString("id")] = question }

    fun closed(id: String) = change { questions.remove(id) }

    /** A message of the hub for the panel. */
    fun told(message: JSONObject) = change {
        when (message.getString("type")) {
            "state" -> snapshot = message
            "remote" -> remote = message
            "commands" -> commands[message.getString("key")] = message.getJSONArray("commands").objects()
            "log" -> {
                log += message.getJSONArray("items").objects()
                while (log.size > MOST) log.removeFirst()
            }
        }
    }

    /** Something else that the pages show has changed. */
    fun redraw() = change {}

    private fun change(what: () -> Unit) {
        what()
        listeners.toList().forEach { it() }
    }

    private const val MOST = 500
}
