package dev.clak.android

import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Binder
import android.os.IBinder
import android.os.ParcelFileDescriptor
import dev.clak.kit.IClak
import mcp.android.Contract

/**
 * Where the apps with an extension for Clak connect. The system says who is calling: the package and the
 * certificate it is signed with, never what the app says of itself.
 */
class ConnectService : Service() {
    override fun onBind(intent: Intent?): IBinder = binder

    private val binder = object : IClak.Stub() {
        override fun connect(app: IBinder): ParcelFileDescriptor {
            val caller = onlyPackage(Binder.getCallingUid())
            val certificate = Contract.certificate(this@ConnectService, caller) ?: throw SecurityException("The app isn't signed")
            check(HubState.port != null) { "Clak's hub isn't running" }
            val (hub, theirs) = ParcelFileDescriptor.createSocketPair()
            Clak.hub.connect(hub.detachFd(), caller, certificate)
            keepAwake(app, caller)
            return theirs
        }

        override fun release(app: IBinder) = letGo(this@ConnectService, app)
    }

    /** Apps can share a user id, and then the system can't tell which one is calling. */
    private fun onlyPackage(uid: Int): String =
        packageManager.getPackagesForUid(uid)?.singleOrNull()
            ?: throw SecurityException("Clak can't tell which app this is")

    /** See [dev.clak.kit.AwakeService]: without it a command to an app in the background waits. */
    private fun keepAwake(app: IBinder, name: String) {
        val hold = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName, service: IBinder) = Unit
            override fun onServiceDisconnected(name: ComponentName) = Unit
        }
        val service = Intent().setComponent(ComponentName(name, "dev.clak.kit.AwakeService"))
        val context = applicationContext
        context.bindService(service, hold, Context.BIND_AUTO_CREATE)
        synchronized(awake) { awake[app] = hold }
        // Already dead: it won't say so again.
        runCatching { app.linkToDeath({ letGo(context, app) }, 0) }.onFailure { letGo(context, app) }
    }

    companion object {
        private val awake = HashMap<IBinder, ServiceConnection>()

        private fun letGo(context: Context, app: IBinder) {
            val hold = synchronized(awake) { awake.remove(app) } ?: return
            context.applicationContext.unbindService(hold)
        }

        /** The hub has stopped: every app is on its own again. */
        fun letGo(context: Context) {
            synchronized(awake) { awake.keys.toList() }.forEach { letGo(context, it) }
        }
    }
}
