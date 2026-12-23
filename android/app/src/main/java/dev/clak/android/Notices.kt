package dev.clak.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import org.json.JSONObject

/** Clak's notifications: that the hub is running, and one for each question. */
class Notices(private val context: Context) {
    private val manager = context.getSystemService(NotificationManager::class.java)

    init {
        manager.createNotificationChannels(
            listOf(
                NotificationChannel(HUB, context.getString(R.string.channel_hub), NotificationManager.IMPORTANCE_LOW),
                NotificationChannel(QUESTIONS, context.getString(R.string.channel_questions), NotificationManager.IMPORTANCE_HIGH),
            ),
        )
    }

    private fun notice(channel: String) = Notification.Builder(context, channel)
        .setSmallIcon(R.drawable.ic_notice)
        .setColor(context.getColor(R.color.accent))

    fun running(): Notification {
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            context, 0, HubService.stopping(context), PendingIntent.FLAG_IMMUTABLE,
        )
        return notice(HUB)
            .setContentTitle(context.getString(R.string.hub_running))
            .setContentText(context.getString(if (HubState.remote.optBoolean("on")) R.string.hub_reachable else R.string.hub_running_detail))
            .setContentIntent(open)
            .setOngoing(true)
            .setShowWhen(false)
            .addAction(Notification.Action.Builder(null, context.getString(R.string.stop_short), stop).build())
            .build()
    }

    /** While it runs, it says whether it can be reached from outside. */
    fun update() = manager.notify(RUNNING, running())

    /** Android ended the hub, and only the user can start it again: a tap opens Clak. */
    fun stopped() {
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        manager.notify(
            STOPPED,
            notice(QUESTIONS)
                .setContentTitle(context.getString(R.string.hub_stopped))
                .setContentText(context.getString(R.string.stopped_by_android))
                .setContentIntent(open)
                .setAutoCancel(true)
                .build(),
        )
    }

    fun clearStopped() = manager.cancel(STOPPED)

    /**
     * Allowing is only on the question's page, where all of it can be read and the phone
     * is unlocked; denying is also here.
     */
    fun ask(question: JSONObject) {
        val id = question.getString("id")
        val code = id.hashCode()
        val open = PendingIntent.getActivity(
            context, code, MainActivity.question(context, id), PendingIntent.FLAG_IMMUTABLE,
        )
        val deny = PendingIntent.getService(
            context, code, HubService.denying(context, id), PendingIntent.FLAG_IMMUTABLE,
        )
        val onLockScreen = notice(QUESTIONS).setContentTitle(context.getString(R.string.question_waiting)).build()
        val notice = notice(QUESTIONS)
            .setContentTitle(question.getString("title"))
            .setContentText(question.getString("question"))
            .setStyle(Notification.BigTextStyle().bigText(question.getString("question")))
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(onLockScreen)
            .addAction(Notification.Action.Builder(null, context.getString(R.string.review), open).build())
            .addAction(Notification.Action.Builder(null, context.getString(R.string.deny), deny).build())
            .build()
        manager.notify(id, QUESTION, notice)
    }

    fun withdraw(id: String) = manager.cancel(id, QUESTION)

    companion object {
        const val RUNNING = 1
        const val QUESTION = 2
        private const val STOPPED = 3
        private const val HUB = "hub"
        private const val QUESTIONS = "questions"
    }
}
