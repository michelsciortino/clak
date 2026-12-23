package dev.clak.kit

import android.app.Service
import android.content.Intent
import android.os.Binder
import android.os.IBinder

/**
 * Android freezes an app that isn't in front, and a frozen app doesn't answer a command. Clak,
 * which has a foreground service, binds to this one for as long as the app is connected: so
 * the app stays awake, and only then.
 */
class AwakeService : Service() {
    override fun onBind(intent: Intent?): IBinder = Binder()
}
