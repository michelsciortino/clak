package dev.clak.android

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/**
 * Whether a newer Clak is out: the latest GitHub release, read every hour while the hub runs or
 * Clak is open, and when the user asks. It installs on request, or by itself when the user opted
 * in and nobody is using Clak, as on the desktop (`clak-app`'s `updates.rs`). Android only
 * accepts an update signed with the installed app's key. Read and changed on the main thread.
 */
object Updates {
    data class Release(val version: String, val apk: String, val size: Long)

    /** What GitHub said: [body] is null if nothing has changed since [etag]. */
    class Answer(val body: String?, val etag: String?)

    var newer: Release? = null
        private set

    /** When GitHub last answered, in seconds. */
    var checked: Double? = null
        private set
    var checking = false
        private set
    var error: String? = null
        private set

    /** How much of the update has arrived, in hundredths; null if none is being installed. */
    var progress: Int? = null
        private set

    private var tried: Long? = null
    private var etag: String? = null
    private var notified: String? = null

    /** The version that didn't install by itself: only the user tries it again. */
    private var failed: String? = null

    private val main = Handler(Looper.getMainLooper())
    private val network = Executors.newSingleThreadExecutor()

    // The tests put others here.
    internal var ask: (String?) -> Answer = ::askGitHub
    internal var download: (String) -> InputStream = { connect(it).inputStream }
    internal var released: Boolean? = null

    /** A build of a developer's has another key, and no update can replace it. */
    fun possible(context: Context) =
        released ?: (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0)

    // --- the user's choices ------------------------------------------------------------------

    private fun file(context: Context) = context.getSharedPreferences("updates", Context.MODE_PRIVATE)

    fun looks(context: Context) = file(context).getBoolean(LOOKS, true)

    fun looks(context: Context, on: Boolean) = file(context).edit().putBoolean(LOOKS, on).apply()

    fun automatic(context: Context) = file(context).getBoolean(AUTOMATIC, false)

    fun automatic(context: Context, on: Boolean) = file(context).edit().putBoolean(AUTOMATIC, on).apply()

    /** Android wants the user to let Clak install apps, itself included. */
    fun allowed(context: Context) = context.packageManager.canRequestPackageInstalls()

    // --- looking ------------------------------------------------------------------------------

    /** Now and then: looks if it is time to, and installs what waited for a quiet moment. */
    fun tick(context: Context) {
        if (!possible(context) || !looks(context)) return
        val now = System.currentTimeMillis()
        // Also when the clock went back.
        if (tried.let { it == null || now - it !in 0 until EVERY }) check(context, asked = false)
        val release = newer ?: return
        if (automatic(context) && allowed(context) && release.version != failed && !busy()) install(context, automatic = true)
    }

    /**
     * Whether an update would interrupt someone. Remote access doesn't come back by itself: the
     * user may be away, and count on it.
     */
    private fun busy() = MainActivity.onScreen || HubState.questions.isNotEmpty() || HubState.list("sessions").isNotEmpty() ||
        HubState.remote.optBoolean("on") || HubState.remote.optBoolean("starting")

    fun check(context: Context, asked: Boolean) {
        if (checking) return
        checking = true
        tried = System.currentTimeMillis()
        HubState.redraw()
        val app = context.applicationContext
        val since = etag
        network.execute {
            val answer = runCatching {
                val answer = ask(since)
                answer to answer.body?.let(::releaseOf)
            }
            main.post {
                checking = false
                answer.onSuccess { (answer, release) ->
                    error = null
                    checked = System.currentTimeMillis() / 1000.0
                    if (answer.body != null) {
                        etag = answer.etag
                        newer = release?.takeIf { isNewer(it.version, version(app)) }
                    }
                }.onFailure { error = it.message ?: it.toString() }
                newer?.takeIf { !asked && it.version != notified }?.let {
                    notified = it.version
                    Notices(app).available(it.version, automatic(app) && allowed(app))
                }
                HubState.redraw()
            }
        }
    }

    fun version(context: Context): String =
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()

    /** A release to offer: with a version, and an APK of Clak's own. */
    internal fun releaseOf(body: String): Release? {
        val release = JSONObject(body)
        if (release.optBoolean("draft") || release.optBoolean("prerelease")) return null
        val version = release.optString("tag_name").removePrefix("v")
        if (parse(version) == null) return null
        val apk = release.optJSONArray("assets")?.objects()?.find { it.optString("name") == "Clak_${version}_android.apk" } ?: return null
        val address = apk.optString("browser_download_url")
        val size = apk.optLong("size")
        return if (address.startsWith(DOWNLOADS) && size > 0) Release(version, address, size) else null
    }

    private fun parse(version: String): List<Int>? =
        version.split('.').map { it.toIntOrNull() ?: return null }.takeIf { it.size == 3 }

    internal fun isNewer(latest: String, current: String): Boolean {
        val pairs = (parse(latest) ?: return false).zip(parse(current) ?: return false)
        return pairs.firstOrNull { (a, b) -> a != b }?.let { (a, b) -> a > b } ?: false
    }

    private fun connect(address: String) = (URL(address).openConnection() as HttpURLConnection).apply {
        connectTimeout = TIMEOUT
        readTimeout = TIMEOUT
        setRequestProperty("User-Agent", "Clak")
    }

    private fun askGitHub(etag: String?): Answer {
        val connection = connect(LATEST)
        try {
            connection.setRequestProperty("Accept", "application/vnd.github+json")
            etag?.let { connection.setRequestProperty("If-None-Match", it) }
            return when (val code = connection.responseCode) {
                HttpURLConnection.HTTP_OK ->
                    Answer(connection.inputStream.bufferedReader().readText(), connection.getHeaderField("ETag"))
                HttpURLConnection.HTTP_NOT_MODIFIED -> Answer(null, etag)
                else -> throw IOException("GitHub answered $code")
            }
        } finally {
            connection.disconnect()
        }
    }

    // --- installing ---------------------------------------------------------------------------

    /** Downloads and installs. Android then ends Clak, and [UpdateReceiver] starts the hub again. */
    fun install(context: Context, automatic: Boolean = false) {
        val release = newer ?: return
        if (progress != null) return
        progress = 0
        error = null
        HubState.redraw()
        val app = context.applicationContext
        network.execute {
            val installer = app.packageManager.packageInstaller
            var session: Int? = null
            val written = runCatching {
                // What an install that was interrupted left behind.
                installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
                val id = installer.createSession(parameters(app, release)).also { session = it }
                installer.openSession(id).use { write(it, release) }
                id
            }
            main.post {
                written.onSuccess { id ->
                    // Someone may have come during the download: then it waits again.
                    if (automatic && busy()) {
                        installer.abandonSession(id)
                        ended()
                    } else {
                        runCatching { commit(app, installer, id, release) }.onFailure { failed(app, release.version, it.message ?: it.toString()) }
                    }
                }.onFailure {
                    session?.let { id -> runCatching { installer.abandonSession(id) } }
                    failed(app, release.version, it.message ?: it.toString())
                }
            }
        }
    }

    private fun parameters(context: Context, release: Release) =
        PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            // Nothing but another Clak.
            setAppPackageName(context.packageName)
            setSize(release.size)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
        }

    private fun write(session: PackageInstaller.Session, release: Release) {
        var written = 0L
        download(release.apk).use { from ->
            session.openWrite("clak.apk", 0, release.size).use { to ->
                val bytes = ByteArray(1 shl 16)
                while (true) {
                    val count = from.read(bytes)
                    if (count < 0) break
                    to.write(bytes, 0, count)
                    written += count
                    if (written > release.size) break
                    val percent = (written * 100 / release.size).toInt()
                    main.post { arrived(percent) }
                }
                session.fsync(to)
            }
        }
        if (written != release.size) throw IOException("The download is incomplete")
    }

    private fun arrived(percent: Int) {
        if (progress == null || progress == percent) return
        progress = percent
        HubState.redraw()
    }

    @SuppressLint("ApplySharedPref")
    private fun commit(context: Context, installer: PackageInstaller, id: Int, release: Release) {
        // Written at once: Android can end Clak at any moment from here.
        file(context).edit().putBoolean(RESUME, HubState.port != null).commit()
        val said = Intent(context, UpdateReceiver::class.java).setAction(UpdateReceiver.SAID).putExtra(UpdateReceiver.VERSION, release.version)
        // Android writes the outcome in it.
        val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val back = PendingIntent.getBroadcast(context, 0, said, PendingIntent.FLAG_UPDATE_CURRENT or mutable)
        installer.openSession(id).use { it.commit(back.intentSender) }
    }

    /** Android wants the user's yes: at once if they are here, otherwise from a notification. */
    internal fun confirm(context: Context, version: String, question: Intent) {
        // Asked once: it doesn't insist by itself.
        failed = version
        ended()
        question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (MainActivity.onScreen) context.startActivity(question) else Notices(context).confirm(version, question)
    }

    /** It wasn't installed; without a [why], because the user said no. */
    internal fun failed(context: Context, version: String, why: String?) {
        failed = version
        error = why
        resumes(context)
        ended()
    }

    private fun ended() {
        progress = null
        HubState.redraw()
    }

    /** Whether the hub was running when the update began. Once. */
    internal fun resumes(context: Context): Boolean {
        val file = file(context)
        return file.getBoolean(RESUME, false).also { file.edit().remove(RESUME).apply() }
    }

    internal fun reset() {
        newer = null
        checked = null
        checking = false
        error = null
        progress = null
        tried = null
        etag = null
        notified = null
        failed = null
    }

    private const val LATEST = "https://api.github.com/repos/clakproject/clak/releases/latest"
    private const val DOWNLOADS = "https://github.com/clakproject/clak/releases/download/"
    private const val EVERY = 60 * 60 * 1000L
    private const val TIMEOUT = 20_000
    private const val LOOKS = "look"
    private const val AUTOMATIC = "automatic"
    private const val RESUME = "resume"
}

/** What Android says of an update: how it went, and that this is the new Clak. */
class UpdateReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            SAID -> said(context.applicationContext, intent)
            Intent.ACTION_MY_PACKAGE_REPLACED -> {
                val notices = Notices(context)
                notices.clearUpdate()
                if (!Updates.resumes(context)) return
                // Android allows it just after an update; if it doesn't, the user is told.
                try {
                    HubService.start(context)
                } catch (_: IllegalStateException) {
                    notices.stopped()
                }
            }
        }
    }

    private fun said(context: Context, intent: Intent) {
        val version = intent.getStringExtra(VERSION) ?: return
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            // Clak is ended before it hears of it, but not always.
            PackageInstaller.STATUS_SUCCESS -> Unit
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val question = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                if (question != null) Updates.confirm(context, version, question)
            }
            PackageInstaller.STATUS_FAILURE_ABORTED -> Updates.failed(context, version, null)
            else -> {
                val why = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
                Updates.failed(context, version, why ?: context.getString(R.string.update_refused))
            }
        }
    }

    companion object {
        const val SAID = "dev.clak.android.UPDATE_SAID"
        const val VERSION = "version"
    }
}
