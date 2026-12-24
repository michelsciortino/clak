package dev.clak.android

import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

/**
 * Keeps the hub running until the user stops it, here or from its notification. If Android
 * ends the process to make room, it starts the service again, and the hub with it.
 */
class HubService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val notices by lazy { Notices(this) }
    private val apps by lazy { AppServers(this) }
    private var stopping = false

    private val tick = object : Runnable {
        override fun run() {
            Updates.tick(this@HubService)
            main.postDelayed(this, 60_000)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            STOP -> stop()
            ALLOW, DENY -> {
                val answer = if (intent.action == ALLOW) "once" else "deny"
                intent.getStringExtra(QUESTION)?.let { answer(this, it, answer) }
                // A notification left over by a hub that has gone must not start another.
                if (HubState.port == null) stop()
            }
            // Without an intent, it is Android starting it again.
            else -> start()
        }
        return if (stopping) START_NOT_STICKY else START_STICKY
    }

    private fun start() {
        if (!stayInFront()) {
            stop()
            return
        }
        if (HubState.port != null) return
        notices.clearStopped()
        val home = File(filesDir, "hub").path
        hubThread.execute {
            val started = runCatching { Clak.hub.start(home, Vault.hubKey(this)) }
            main.post {
                started.onSuccess {
                    // Two taps are one hub, and one thread that listens to it.
                    if (HubState.port == null) {
                        HubState.running(it)
                        Thread(::listen, "hub").start()
                        main.postDelayed(tick, 30_000)
                    }
                }.onFailure {
                    HubState.stopped(it.message ?: it.toString())
                    stop()
                }
            }
        }
    }

    /**
     * Since Android 12 the system can refuse it when it is the one starting the service again:
     * then the hub can't go on, and the user is told instead of finding out.
     */
    private fun stayInFront(): Boolean = try {
        val notice = notices.running()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(Notices.RUNNING, notice, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(Notices.RUNNING, notice)
        }
        true
    } catch (_: IllegalStateException) {
        notices.stopped()
        false
    }

    private fun stop() {
        stopping = true
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        main.removeCallbacks(tick)
        HubState.questions.keys.forEach { notices.withdraw(it) }
        val failed = HubState.error
        HubState.stopped(failed)
        ConnectService.letGo(this)
        apps.closeAll()
        hubThread.execute { Clak.hub.stop() }
        super.onDestroy()
    }

    /** What the hub says, until it stops. */
    private fun listen() {
        while (true) {
            val news = JSONObject(Clak.hub.next() ?: return)
            val question = news.optJSONObject("ask")
            val message = news.optJSONObject("panel")
            val app = news.optJSONObject("open")
            main.post {
                if (question != null) {
                    // On screen, the question itself; otherwise its notification.
                    if (!MainActivity.onScreen) notices.ask(question)
                    HubState.asked(question)
                } else if (message != null) {
                    HubState.told(message)
                    if (message.getString("type") == "remote" && !stopping) notices.update()
                } else if (app != null) {
                    apps.open(app.getString("id"), app.getString("address"))
                } else if (news.has("close")) {
                    apps.close(news.getString("close"))
                } else {
                    val id = news.getString("withdrawn")
                    notices.withdraw(id)
                    HubState.closed(id)
                }
            }
        }
    }

    companion object {
        private const val STOP = "dev.clak.android.STOP"
        private const val ALLOW = "dev.clak.android.ALLOW"
        private const val DENY = "dev.clak.android.DENY"
        private const val QUESTION = "question"

        /** Starting and stopping, one after the other. */
        private val hubThread = Executors.newSingleThreadExecutor()

        fun start(context: Context) {
            context.startForegroundService(Intent(context, HubService::class.java))
        }

        fun stopping(context: Context): Intent = Intent(context, HubService::class.java).setAction(STOP)

        /** The narrowest yes the question offers. */
        fun allowing(context: Context, id: String): Intent =
            Intent(context, HubService::class.java).setAction(ALLOW).putExtra(QUESTION, id)

        fun denying(context: Context, id: String): Intent =
            Intent(context, HubService::class.java).setAction(DENY).putExtra(QUESTION, id)

        /** The user's answer: false if it came too late. On the main thread. */
        fun answer(context: Context, id: String, answer: String, always: Boolean = false): Boolean {
            val taken = Clak.hub.answer(id, answer, always)
            context.getSystemService(NotificationManager::class.java).cancel(id, Notices.QUESTION)
            HubState.closed(id)
            return taken
        }
    }
}
