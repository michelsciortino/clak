package dev.clak.sample

import android.content.Context
import android.content.SharedPreferences

/** The note, which the app and the agents both write. */
class Note(context: Context) {
    // Android keeps the listeners weakly: whoever listens holds on to its own.
    private val file: SharedPreferences = context.getSharedPreferences("note", Context.MODE_PRIVATE)

    var text: String
        get() = file.getString(TEXT, null).orEmpty()
        set(value) = file.edit().putString(TEXT, value).apply()

    fun listen(listener: SharedPreferences.OnSharedPreferenceChangeListener) =
        file.registerOnSharedPreferenceChangeListener(listener)

    fun forget(listener: SharedPreferences.OnSharedPreferenceChangeListener) =
        file.unregisterOnSharedPreferenceChangeListener(listener)

    private companion object {
        const val TEXT = "text"
    }
}
