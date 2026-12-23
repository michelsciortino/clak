package dev.clak.notes

import android.app.Activity
import android.os.Bundle
import android.widget.Button
import android.widget.TextView
import dev.clak.kit.ClakProgram.State

/** Shows the note and the connection. Connecting is up to the user. */
class NotesActivity : Activity() {
    private val notes get() = application as Notes
    private val on get() = notes.state == State.CONNECTED || notes.state == State.WAITING

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.notes)
        findViewById<Button>(R.id.toggle).setOnClickListener {
            if (on) notes.clak.disconnect() else notes.clak.connect()
        }
    }

    override fun onStart() {
        super.onStart()
        notes.onChange = ::show
        show()
    }

    override fun onStop() {
        notes.onChange = null
        super.onStop()
    }

    private fun show() {
        findViewById<TextView>(R.id.note).text = notes.text
        findViewById<Button>(R.id.toggle).setText(if (on) R.string.disconnect else R.string.connect)
        findViewById<TextView>(R.id.state).setText(
            when (notes.state) {
                State.DISCONNECTED -> R.string.disconnected
                State.WAITING -> R.string.waiting
                State.CONNECTED -> R.string.connected
                State.DENIED -> R.string.denied
                State.UNAVAILABLE -> R.string.unavailable
            },
        )
    }
}
