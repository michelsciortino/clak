package dev.clak.android

import android.text.InputType

/** Something the user writes to set a tunnel up. [name] is what the hub calls it. */
class Setting(val name: String, val label: Int, val hint: Int, val type: Int, val secret: Boolean = false, val needed: Boolean = true)

/**
 * A kind of tunnel, as the Remote access page shows it. The hub knows it by [name]
 * (`tunnel::named` in crates/clak-remote): a new one is a line there and one in [Tunnels].
 */
class Tunnel(
    val name: String,
    val title: Int,
    val detail: Int,
    /** Who can read what passes. */
    val reads: Int,
    val settings: List<Setting>,
    /** Where to get what it needs. */
    val help: String,
    val helpTitle: Int,
)

private const val TEXT = InputType.TYPE_CLASS_TEXT
private const val ADDRESS = TEXT or InputType.TYPE_TEXT_VARIATION_URI

/** Neither shown nor learnt by the keyboard. */
private const val HIDDEN = TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD

val Tunnels = listOf(
    Tunnel(
        "ngrok", R.string.ngrok, R.string.ngrok_detail, R.string.ngrok_reads,
        listOf(
            Setting("token", R.string.token, R.string.token_hint, HIDDEN, secret = true),
            Setting("domain", R.string.domain, R.string.domain_hint, ADDRESS, needed = false),
        ),
        "https://dashboard.ngrok.com/get-started/your-authtoken", R.string.ngrok_help,
    ),
    Tunnel(
        "own", R.string.own, R.string.own_detail, R.string.own_reads,
        listOf(
            Setting("address", R.string.own_address, R.string.own_address_hint, ADDRESS),
            Setting("port", R.string.port, R.string.port_hint, InputType.TYPE_CLASS_NUMBER),
        ),
        "https://github.com/michelsciortino/clak/blob/feat/android/docs/android.md#tunnels", R.string.own_help,
    ),
)
