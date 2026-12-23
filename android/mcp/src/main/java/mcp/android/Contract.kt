package mcp.android

import android.content.Context
import android.content.pm.PackageManager
import java.security.MessageDigest

/** What a server and a client agree on (docs/android-mcp.md). */
object Contract {
    /** The service a server declares, and a client binds to. */
    const val SERVER = "mcp.android.SERVER"

    /** The activity that asks the server's user to let a client in: `RESULT_OK` is a yes. */
    const val AUTHORIZE = "mcp.android.AUTHORIZE"

    /** To the service: [STREAM] is the server's end of a socket pair. */
    const val CONNECT = 1
    const val CONNECTED = 2

    /** The client has to ask the user first, with [AUTHORIZE]. */
    const val NOT_ALLOWED = 3
    const val STREAM = "stream"

    /**
     * Who signed an app: the SHA-256 of its certificate, or of all of them if there is more than
     * one. Another app can take its name, never this. Null if it isn't installed.
     */
    fun certificate(context: Context, packageName: String): String? = runCatching {
        val signing = context.packageManager.getPackageInfo(packageName, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo
        signing!!.apkContentsSigners.map { signer ->
            MessageDigest.getInstance("SHA-256").digest(signer.toByteArray()).joinToString("") { "%02x".format(it) }
        }.sorted().joinToString("+").ifEmpty { null }
    }.getOrNull()
}
