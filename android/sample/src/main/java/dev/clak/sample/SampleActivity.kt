package dev.clak.sample

import android.app.Activity
import android.content.SharedPreferences
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import mcp.android.Clients

/** The smallest app that offers MCP: a note. It doesn't know who uses its commands. */
class SampleActivity : Activity() {
    private lateinit var note: Note
    private lateinit var field: EditText

    /** An agent wrote in it. */
    private val written = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> show() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.sample)
        note = Note(this)
        field = findViewById(R.id.note)
        show()
        field.addTextChangedListener(
            object : TextWatcher {
                override fun beforeTextChanged(text: CharSequence?, start: Int, count: Int, after: Int) = Unit
                override fun onTextChanged(text: CharSequence?, start: Int, before: Int, count: Int) = Unit
                override fun afterTextChanged(text: Editable) {
                    note.text = text.toString()
                }
            },
        )
        findViewById<Button>(R.id.forget).setOnClickListener {
            val clients = Clients(this)
            clients.packages.forEach(clients::forget)
            showClients()
        }
    }

    override fun onStart() {
        super.onStart()
        note.listen(written)
        show()
        showClients()
    }

    override fun onStop() {
        note.forget(written)
        super.onStop()
    }

    private fun show() {
        if (field.text.toString() != note.text) field.setText(note.text)
    }

    private fun showClients() {
        val clients = Clients(this).packages
        findViewById<TextView>(R.id.clients).text =
            if (clients.isEmpty()) getString(R.string.no_clients) else getString(R.string.clients, clients.joinToString())
        findViewById<Button>(R.id.forget).visibility = if (clients.isEmpty()) View.GONE else View.VISIBLE
    }
}
