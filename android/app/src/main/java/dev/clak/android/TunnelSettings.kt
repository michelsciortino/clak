package dev.clak.android

import android.content.Context

/**
 * What the user wrote for each tunnel. The secrets are encrypted by the [Vault].
 */
class TunnelSettings(context: Context) {
    private val file = context.getSharedPreferences("remote", Context.MODE_PRIVATE)

    /** The last one used. */
    var chosen: Tunnel
        get() = Tunnels.find { it.name == file.getString("tunnel", null) } ?: Tunnels.first()
        set(tunnel) = file.edit().putString("tunnel", tunnel.name).apply()

    private fun key(tunnel: Tunnel, setting: Setting) = "${tunnel.name}.${setting.name}"

    fun has(tunnel: Tunnel, setting: Setting) = file.contains(key(tunnel, setting))

    /** Empty if there is none, or the phone no longer has its key. */
    fun read(tunnel: Tunnel, setting: Setting): String {
        val written = file.getString(key(tunnel, setting), null) ?: return ""
        return if (setting.secret) runCatching { Vault.decrypt(written).decodeToString() }.getOrDefault("") else written
    }

    /** Without the Keystore a secret isn't kept: the user writes it again the next time. */
    fun write(tunnel: Tunnel, setting: Setting, text: String) {
        val kept = if (setting.secret) runCatching { Vault.encrypt(text.encodeToByteArray()) }.getOrNull() else text
        file.edit().putString(key(tunnel, setting), kept).apply()
    }

    fun forget(tunnel: Tunnel) {
        val editor = file.edit()
        tunnel.settings.forEach { editor.remove(key(tunnel, it)) }
        editor.apply()
    }
}
