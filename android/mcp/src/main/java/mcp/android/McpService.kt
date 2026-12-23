package mcp.android

import android.app.Service
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.ParcelFileDescriptor
import android.system.Os
import android.system.OsConstants

/**
 * An MCP server that the other apps of the phone can reach, if the user lets them
 * (docs/android-mcp.md). Extend it, and declare it in the manifest as exported, with the action
 * `mcp.android.SERVER`.
 *
 * A client binds to it and sends one end of a socket pair. While it stays bound the app is
 * awake, even if the user never opened it.
 */
abstract class McpService : Service() {
    protected abstract val server: McpServer

    private val streams = HashSet<ParcelFileDescriptor>()

    private val messenger = Messenger(
        object : Handler(Looper.getMainLooper()) {
            override fun handleMessage(message: Message) {
                if (message.what != Contract.CONNECT) return
                val stream = stream(message) ?: return
                // Who is calling is what the system says, not the message.
                val allowed = Clients(this@McpService).allowed(message.sendingUid)
                val answer = Message.obtain(null, if (allowed) Contract.CONNECTED else Contract.NOT_ALLOWED)
                runCatching { message.replyTo?.send(answer) }
                if (allowed) serve(stream) else stream.close()
            }
        },
    )

    override fun onBind(intent: Intent?): IBinder = messenger.binder

    private fun stream(message: Message): ParcelFileDescriptor? {
        val data = message.data.apply { classLoader = javaClass.classLoader }
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            data.getParcelable(Contract.STREAM, ParcelFileDescriptor::class.java)
        } else {
            @Suppress("DEPRECATION")
            data.getParcelable(Contract.STREAM)
        }
    }

    private fun serve(stream: ParcelFileDescriptor) {
        synchronized(streams) { streams += stream }
        Thread({
            runCatching {
                server.serve(
                    ParcelFileDescriptor.AutoCloseInputStream(stream.dup()),
                    ParcelFileDescriptor.AutoCloseOutputStream(stream.dup()),
                )
            }
            synchronized(streams) { streams -= stream }
            end(stream)
        }, "mcp").start()
    }

    /** It also wakes the thread that reads. */
    private fun end(stream: ParcelFileDescriptor) {
        runCatching { Os.shutdown(stream.fileDescriptor, OsConstants.SHUT_RDWR) }
        runCatching { stream.close() }
    }

    override fun onDestroy() {
        synchronized(streams) { streams.toList() }.forEach(::end)
        super.onDestroy()
    }
}
