package dev.clak.android

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * What the user wrote for each tunnel. The secrets are encrypted with a key that never leaves
 * the phone's Keystore: a copy of the app's files is no use elsewhere.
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
        return if (setting.secret) runCatching { decrypt(written) }.getOrDefault("") else written
    }

    /** Without the Keystore a secret isn't kept: the user writes it again the next time. */
    fun write(tunnel: Tunnel, setting: Setting, text: String) {
        val kept = if (setting.secret) runCatching { encrypt(text) }.getOrNull() else text
        file.edit().putString(key(tunnel, setting), kept).apply()
    }

    fun forget(tunnel: Tunnel) {
        val editor = file.edit()
        tunnel.settings.forEach { editor.remove(key(tunnel, it)) }
        editor.apply()
    }

    private fun encrypt(text: String): String {
        val cipher = Cipher.getInstance(WAY)
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        val parts = listOf(cipher.iv, cipher.doFinal(text.encodeToByteArray()))
        return parts.joinToString(" ") { Base64.encodeToString(it, Base64.NO_WRAP) }
    }

    private fun decrypt(text: String): String {
        val (iv, bytes) = text.split(' ').map { Base64.decode(it, Base64.NO_WRAP) }
        val cipher = Cipher.getInstance(WAY)
        cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, iv))
        return cipher.doFinal(bytes).decodeToString()
    }

    private fun secretKey(): SecretKey {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        (store.getKey(KEY, null) as? SecretKey)?.let { return it }
        val use = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val spec = KeyGenParameterSpec.Builder(KEY, use)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(spec) }.generateKey()
    }

    private companion object {
        const val STORE = "AndroidKeyStore"
        const val WAY = "AES/GCM/NoPadding"
        const val KEY = "tunnels"
    }
}
