package id.sentrixgroup.srsendd

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.util.Log
import android.content.pm.ApplicationInfo
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import org.json.JSONObject

/**
 * The self update of the GitHub build.
 *
 * Asked once, off until the person says yes, and it can be turned off in
 * Settings. Once a day, on an unmetered network (Wi-Fi), it reads the latest
 * release of the project (the nightly build reads the release tagged "nightly"
 * and takes the versionCode from its nightly.json). A check only looks: when
 * there is a newer version it says so, once for each, and downloads nothing.
 * "Update" opens the APK of that version in the browser: the person downloads
 * and installs it there.
 */
object Updater : SelfUpdate {
    private const val FILE = "updates"
    private const val ENABLED = "enabled"
    private const val ASKED = "asked"
    private const val WORK = "updates"

    /** The key of a worker's input: this check was asked for by the person. */
    const val ASKED_NOW = "asked_now"

    private const val FOUND = "found"
    private const val FOUND_CODE = "found_code"
    private const val TOLD = "told"
    private const val OUT = 5
    private const val CHANNEL = "updates"
    private const val LAST_CHECK = "last_check"

    override var enabled by mutableStateOf(false)
        private set
    override var asked by mutableStateOf(false)
        private set
    override var state by mutableStateOf(UpdateState.Idle)
        private set
    override var version by mutableStateOf<String?>(null)
        private set
    override var failure by mutableStateOf<UpdateFailure?>(null)
        private set
    override var notesUrl by mutableStateOf<String?>(null)
        private set
    override var apkUrl by mutableStateOf<String?>(null)
        private set

    private fun prefs(context: Context) = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    override fun start(context: Context) {
        load(context)
        val app = context.applicationContext
        // What an earlier check found is still out when the app is opened again.
        val sp = prefs(context)
        val found = sp.getString(FOUND, null)
        val newer = found != null && try {
            sp.getLong(FOUND_CODE, 0) > context.packageManager.getPackageInfo(context.packageName, 0).longVersionCode
        } catch (_: Exception) {
            false
        }
        if (newer && state == UpdateState.Idle) out(context, found!!)
        // What an older version of the app downloaded.
        Thread { File(app.cacheDir, "updates").deleteRecursively() }.start()
        // A phone that restricts background work may never run the daily job.
        // The app then checks when it is opened, under the same rules (Wi-Fi,
        // battery not low), once the last check is older than a day and a half.
        if (enabled && UpdatePolicy.overdue(prefs(context).getLong(LAST_CHECK, 0), System.currentTimeMillis())) {
            Log.i("srsendd-update", "the last check is old: checking now")
            WorkManager.getInstance(context).enqueueUniqueWork(
                "$WORK-open",
                ExistingWorkPolicy.KEEP,
                OneTimeWorkRequestBuilder<UpdateWorker>().setConstraints(rules()).build(),
            )
        }
    }

    /** Reads the choice and keeps the daily check scheduled. From the worker too, which must not queue more work. */
    internal fun load(context: Context) {
        val sp = prefs(context)
        enabled = sp.getBoolean(ENABLED, false)
        asked = sp.getBoolean(ASKED, false)
        schedule(context)
    }

    // Wi-Fi only (an unmetered network), and not on a low battery.
    private fun rules() = Constraints.Builder()
        .setRequiredNetworkType(NetworkType.UNMETERED)
        .setRequiresBatteryNotLow(true)
        .build()

    override fun choose(context: Context, on: Boolean) {
        prefs(context).edit().putBoolean(ENABLED, on).putBoolean(ASKED, true).apply()
        enabled = on
        asked = true
        if (!on) {
            state = UpdateState.Idle
            failure = null
            version = null
            notesUrl = null
            apkUrl = null
            prefs(context).edit().remove(FOUND).remove(FOUND_CODE).apply()
        }
        schedule(context)
    }

    private fun schedule(context: Context) {
        val work = WorkManager.getInstance(context)
        if (!enabled) {
            work.cancelUniqueWork(WORK)
            return
        }
        work.enqueueUniquePeriodicWork(
            WORK,
            ExistingPeriodicWorkPolicy.KEEP,
            PeriodicWorkRequestBuilder<UpdateWorker>(1, TimeUnit.DAYS).setConstraints(rules()).build(),
        )
    }

    /** The person asked: this check runs with the daily check off too. */
    override fun checkNow(context: Context) {
        failure = null
        state = UpdateState.Checking
        // Also on mobile data: the person asked, so the Wi-Fi rule does not apply.
        WorkManager.getInstance(context).enqueueUniqueWork(
            "$WORK-now",
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<UpdateWorker>().setInputData(Data.Builder().putBoolean(ASKED_NOW, true).build()).build(),
        )
    }

    /** A newer version is out: shown in the app until it is installed. */
    private fun out(context: Context, found: String) {
        version = found
        val channel = UpdatePolicy.channelOf(context.packageName)
        notesUrl = UpdatePolicy.notesOf(channel, found)
        apkUrl = UpdatePolicy.apkOf(channel, found)
        state = UpdateState.Available
    }

    /** One notification for each version, and none when the person is looking at the answer. */
    private fun tell(context: Context, found: String, askedNow: Boolean) {
        val sp = prefs(context)
        if (!UpdatePolicy.tells(sp.getString(TOLD, null), found)) return
        sp.edit().putString(TOLD, found).apply()
        if (askedNow) return
        val manager = context.getSystemService(NotificationManager::class.java)
        // In the language chosen in the app, like the other notifications.
        val ctx = localized(context)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, ctx.getString(R.string.updates_channel), NotificationManager.IMPORTANCE_DEFAULT),
        )
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        val tap = PendingIntent.getActivity(context, OUT, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentTitle(ctx.getString(R.string.updates_out, found))
            .setContentText(ctx.getString(R.string.updates_out_text))
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build()
        manager.notify(OUT, note)
    }

    /** Where the release information comes from. A debuggable build may read another one (tests). */
    private fun endpoint(context: Context): String {
        if (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
            val override = File(context.filesDir, "update-endpoint.txt")
            if (override.isFile) return override.readText().trim()
        }
        return UpdatePolicy.endpointOf(UpdatePolicy.channelOf(context.packageName))
    }

    /**
     * One check, from the worker. It only looks, and says when a newer version is out.
     * With the daily check off only a check the person asked for ([askedNow]) runs.
     * One check at a time.
     */
    fun run(context: Context, askedNow: Boolean = false): Boolean {
        if (!enabled && !askedNow) {
            Log.i("srsendd-update", "check skipped: updates are off")
            return true
        }
        if (!running.compareAndSet(false, true)) {
            Log.i("srsendd-update", "check skipped: one is running")
            return true
        }
        try {
            return check(context, askedNow)
        } finally {
            running.set(false)
        }
    }

    private val running = java.util.concurrent.atomic.AtomicBoolean(false)

    private fun check(context: Context, askedNow: Boolean): Boolean {
        Log.i("srsendd-update", "check started")
        prefs(context).edit().putLong(LAST_CHECK, System.currentTimeMillis()).apply()
        failure = null
        state = UpdateState.Checking
        return try {
            val release = fetchRelease(UpdatePolicy.channelOf(context.packageName), endpoint(context))
            val expected = release.code
            val own = context.packageManager.getPackageInfo(context.packageName, 0).longVersionCode
            if (expected == null || expected <= own) {
                Log.i("srsendd-update", "nothing newer: this build is $own, the release says ${expected ?: "nothing I understand"}")
                state = UpdateState.UpToDate
                version = null
                notesUrl = null
                apkUrl = null
                prefs(context).edit().remove(FOUND).remove(FOUND_CODE).apply()
                return true
            }
            prefs(context).edit().putString(FOUND, release.version).putLong(FOUND_CODE, expected).apply()
            out(context, release.version)
            Log.i("srsendd-update", "a newer version is out")
            tell(context, release.version, askedNow)
            true
        } catch (e: Exception) {
            failed(UpdatePolicy.failureOf(e), "${e.javaClass.simpleName}: ${e.message}")
            false
        } catch (e: OutOfMemoryError) {
            // An Error, not an Exception: without this the check would end with no word at all.
            failed(UpdateFailure.Other, "out of memory")
            false
        }
    }

    /** The end of a check that did not work: the reason is shown in Settings. */
    private fun failed(why: UpdateFailure, detail: String) {
        Log.w("srsendd-update", "failed: $why: $detail")
        failure = why
        state = UpdateState.Failed
    }

    /** What a release offers: the version to show and the versionCode it has. */
    private class Release(val version: String, val code: Long?)

    private fun fetchRelease(channel: UpdatePolicy.Channel, url: String): Release {
        val json = JSONObject(String(download(url, 4L shl 20), Charsets.UTF_8))
        val tag = json.getString("tag_name")
        if (!UpdatePolicy.takes(channel, tag, json.optBoolean("draft"), json.optBoolean("prerelease"))) {
            error("not a release for this app")
        }
        val plain = UpdatePolicy.versionOfTag(tag)
        val name = UpdatePolicy.apkNameOf(channel, plain) ?: error("not a plain version")
        var apk = false
        var sumsUrl: String? = null
        var infoUrl: String? = null
        val assets = json.getJSONArray("assets")
        for (i in 0 until assets.length()) {
            val a = assets.getJSONObject(i)
            when (a.getString("name")) {
                name -> apk = true
                "SHA256SUMS" -> sumsUrl = a.getString("browser_download_url")
                UpdatePolicy.NIGHTLY_INFO -> infoUrl = a.getString("browser_download_url")
            }
        }
        if (!apk) error("no APK in the release")
        val sumsAt = sumsUrl ?: error("no SHA256SUMS in the release")
        if (channel == UpdatePolicy.Channel.Release) {
            val version = plain ?: error("not a plain version")
            return Release(version, UpdatePolicy.codeOf(version))
        }
        val sums = String(download(sumsAt, 1 shl 20), Charsets.UTF_8)
        // Nightly: the tag never changes, so the version comes from nightly.json,
        // which has to be the file the checksum list names.
        val bytes = download(infoUrl ?: error("no nightly.json in the release"), 64L shl 10)
        val want = UpdatePolicy.hashFor(sums, UpdatePolicy.NIGHTLY_INFO) ?: throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "no hash for nightly.json")
        if (hex(MessageDigest.getInstance("SHA-256").digest(bytes)) != want) throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "the hash of nightly.json does not match")
        val info = String(bytes, Charsets.UTF_8)
        val code = UpdatePolicy.nightlyCode(info) ?: error("no versionCode in nightly.json")
        return Release(UpdatePolicy.nightlyName(info) ?: "nightly $code", code)
    }

    /** A connection to an https address (plain http only to the emulator's host, for the update test). */
    private fun connect(url: String): HttpURLConnection {
        val link = URL(url)
        val local = link.host == "10.0.2.2" || link.host == "localhost"
        if (link.protocol != "https" && !(local && link.protocol == "http")) error("not https")
        val connection = link.openConnection() as HttpURLConnection
        connection.connectTimeout = 20_000
        connection.readTimeout = 60_000
        connection.setRequestProperty("User-Agent", "srsendd-android")
        connection.setRequestProperty("Accept", "application/vnd.github+json, application/octet-stream")
        return connection
    }

    /** A request that ended with a connection error or an HTTP 5xx is made again, a few times, after a short wait. */
    private fun <T> patiently(block: () -> T): T = UpdatePolicy.retrying(
        sleep = { Thread.sleep(it) },
        onRetry = { n, e -> Log.i("srsendd-update", "trying again ($n of ${UpdatePolicy.RETRIES}): ${e.javaClass.simpleName}: ${e.message}") },
        block = block,
    )

    private fun answered(connection: HttpURLConnection) {
        val code = connection.responseCode
        if (code != 200) throw UpdatePolicy.Failed(UpdatePolicy.failureOfStatus(code), "HTTP $code")
    }

    /** A small answer (release information, the checksum list), in memory. */
    private fun download(url: String, limit: Long): ByteArray = patiently {
        val connection = connect(url)
        try {
            answered(connection)
            val out = java.io.ByteArrayOutputStream()
            connection.inputStream.use { input ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    out.write(buffer, 0, n)
                    if (out.size() > limit) error("too large")
                }
            }
            out.toByteArray()
        } finally {
            connection.disconnect()
        }
    }

    private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }
}
