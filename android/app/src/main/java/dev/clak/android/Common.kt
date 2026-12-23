package dev.clak.android

import android.os.Build
import android.view.View
import android.view.WindowInsets
import org.json.JSONArray
import org.json.JSONObject

fun JSONArray.objects(): List<JSONObject> = List(length(), ::getJSONObject)

/** A string, or null where the JSON has null or nothing. */
fun JSONObject.text(name: String): String? = if (isNull(name)) null else getString(name)

/** Since Android 15 a page is drawn behind the system's bars. */
fun keepClearOfTheBars(page: View) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
    page.setOnApplyWindowInsetsListener { view, insets ->
        val bars = insets.getInsets(
            WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime(),
        )
        view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
        insets
    }
    page.requestApplyInsets()
}
