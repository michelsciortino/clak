package mcp.android

import android.content.Context

/**
 * The apps the user lets use this one's commands: the package, and the certificate it is signed
 * with, so that another app with the same name isn't let in.
 */
class Clients(private val context: Context) {
    private val file = context.getSharedPreferences("mcp_clients", Context.MODE_PRIVATE)

    val packages: Set<String> get() = file.all.keys

    fun allow(name: String) {
        Contract.certificate(context, name)?.let { file.edit().putString(name, it).apply() }
    }

    fun forget(name: String) = file.edit().remove(name).apply()

    fun allowed(name: String): Boolean {
        val known = file.getString(name, null) ?: return false
        return known == Contract.certificate(context, name)
    }

    /** Apps can share a user id, and then the system can't tell which one is calling. */
    internal fun allowed(uid: Int): Boolean =
        context.packageManager.getPackagesForUid(uid)?.singleOrNull()?.let(::allowed) == true
}
