package dev.clak.android

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.TextView
import java.io.File
import java.util.concurrent.Executors

/** Starts and stops the hub, to see that it runs on the phone (docs/android.md). */
class MainActivity : Activity() {
    private lateinit var state: TextView
    private lateinit var detail: TextView
    private lateinit var toggle: Button

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.main)
        state = findViewById(R.id.state)
        detail = findViewById(R.id.detail)
        toggle = findViewById(R.id.toggle)
        findViewById<TextView>(R.id.note).text = getString(R.string.prototype, Hub.version())
        keepClearOfTheBars(findViewById(R.id.page))
        toggle.setOnClickListener { if (port == null) start() else stop() }
        show()
    }

    private fun start() = work {
        port = Hub.start(File(filesDir, "hub").path)
    }

    private fun stop() = work {
        Hub.stop()
        port = null
    }

    /** One call to the hub at a time, away from the thread that draws. */
    private fun work(call: () -> Unit) {
        toggle.isEnabled = false
        hubThread.execute {
            val error = runCatching(call).exceptionOrNull()
            runOnUiThread { show(error) }
        }
    }

    private fun show(error: Throwable? = null) {
        val port = port
        toggle.isEnabled = true
        toggle.setText(if (port == null) R.string.start else R.string.stop)
        state.setText(
            when {
                error != null -> R.string.hub_failed
                port == null -> R.string.hub_stopped
                else -> R.string.hub_running
            },
        )
        state.setTextColor(
            getColor(if (error != null) R.color.danger else if (port == null) R.color.text else R.color.ok),
        )
        detail.text = error?.message ?: port?.let { getString(R.string.on_this_phone, it) }.orEmpty()
        detail.visibility = if (detail.text.isEmpty()) View.GONE else View.VISIBLE
    }

    /** Since Android 15 the page is drawn behind the system's bars. */
    private fun keepClearOfTheBars(page: View) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
        page.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }
    }

    private companion object {
        val hubThread = Executors.newSingleThreadExecutor()

        /** The running hub's port. It outlives the activity, as the hub does. */
        @Volatile
        var port: Int? = null
    }
}
