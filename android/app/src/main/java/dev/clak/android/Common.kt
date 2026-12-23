package dev.clak.android

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

fun JSONArray.objects(): List<JSONObject> = List(length(), ::getJSONObject)

/** A string, or null where the JSON has null or nothing. */
fun JSONObject.text(name: String): String? = if (isNull(name)) null else getString(name)

/** How long ago, in the desktop's words. [epoch] is in seconds. */
fun Context.ago(epoch: Double): String {
    val minutes = ((System.currentTimeMillis() / 1000.0 - epoch) / 60).toInt()
    fun count(plural: Int, count: Int) = resources.getQuantityString(plural, count, count)
    return when {
        minutes < 1 -> getString(R.string.just_now)
        minutes < 60 -> count(R.plurals.minutes_ago, minutes)
        minutes < 24 * 60 -> count(R.plurals.hours_ago, minutes / 60)
        else -> count(R.plurals.days_ago, minutes / (24 * 60))
    }
}
