package id.sentrixgroup.srsendd

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.util.Log
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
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
 * Only "Update" downloads the APK, checks its hash against the
 * release's SHA256SUMS, checks that it is this app, signed by this app's key
 * and newer ([UpdatePolicy]), and hands it to the system when no transfer is running.
 * A download that was cut short continues from where it was; the hash of the
 * whole file is checked all the same.
 * The system always asks the person before it installs.
 */
object Updater : SelfUpdate {
    private const val FILE = "updates"
    private const val ENABLED = "enabled"
    private const val ASKED = "asked"
    private const val WORK = "updates"

    /** The key of a worker's input: this check was asked for by the person. */
    const val ASKED_NOW = "asked_now"

    /** The key of a worker's input: the person tapped Update, so this one downloads. */
    const val DOWNLOAD = "download"
    private const val FOUND = "found"
    private const val FOUND_CODE = "found_code"
    private const val TOLD = "told"
    private const val OUT = 5
    private const val CHANNEL = "updates"
    private const val NOTIFICATION = 3
    private const val DOWNLOADING = 4
    private const val LAST_CHECK = "last_check"

    /** Kept free beyond the size of the download. */
    private const val SPARE_BYTES = 16L * 1024 * 1024
    private const val MAX_APK_BYTES = 200L * 1024 * 1024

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

    /** The checked APK waiting for a moment without a transfer. */
    @Volatile private var ready: File? = null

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
        Thread { tidy(app) }.start()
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

    // The download is large: Wi-Fi only (an unmetered network), and not on a low battery.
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
            ready = null
            prefs(context).edit().remove(FOUND).remove(FOUND_CODE).apply()
            File(context.cacheDir, "updates").deleteRecursively()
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

    /** The person asked: this check runs with the daily check off too. It only looks. */
    override fun checkNow(context: Context) = now(context, UpdateState.Checking, download = false)

    /** The person tapped Update: download, check, and hand it to the system. */
    override fun update(context: Context) = now(context, UpdateState.Downloading, download = true)

    private fun now(context: Context, shown: UpdateState, download: Boolean) {
        failure = null
        state = shown
        // Also on mobile data: the person asked, so the Wi-Fi rule does not apply.
        WorkManager.getInstance(context).enqueueUniqueWork(
            "$WORK-now",
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<UpdateWorker>()
                .setInputData(Data.Builder().putBoolean(ASKED_NOW, true).putBoolean(DOWNLOAD, download).build()).build(),
        )
    }

    /** A newer version is out: shown in the app until it is installed. */
    private fun out(context: Context, found: String) {
        version = found
        notesUrl = UpdatePolicy.notesOf(UpdatePolicy.channelOf(context.packageName), found)
        state = UpdateState.Available
    }

    /** One notification for each version, and none when the person is looking at the answer. */
    private fun tell(context: Context, found: String, askedNow: Boolean) {
        val sp = prefs(context)
        if (!UpdatePolicy.tells(sp.getString(TOLD, null), found)) return
        sp.edit().putString(TOLD, found).apply()
        if (askedNow) return
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, context.getString(R.string.updates_channel), NotificationManager.IMPORTANCE_DEFAULT),
        )
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        val tap = PendingIntent.getActivity(context, OUT, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentTitle(context.getString(R.string.updates_out, found))
            .setContentText(context.getString(R.string.updates_out_text))
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build()
        manager.notify(OUT, note)
    }

    override fun onIdle(context: Context) {
        val file = ready ?: return
        // Something is ready only after the person tapped Update.
        if (!busy()) install(context, file)
    }

    override fun allowInstalls(context: Context) {
        context.startActivity(
            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    private fun busy(): Boolean {
        val s = Transfers.current ?: return false
        return s.phase != Phase.Done && s.phase != Phase.Failed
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
     * One check, from the worker. It only looks, and says when a newer version is
     * out; with [download] (the person tapped Update) it also downloads, verifies,
     * and hands the file to the system when idle.
     * With the daily check off only a check the person asked for ([askedNow]) runs.
     * [beforeDownload] is called when there is something to download.
     * One check at a time: two would write the same download.
     */
    fun run(context: Context, askedNow: Boolean = false, download: Boolean = false, beforeDownload: () -> Unit = {}): Boolean {
        if (!enabled && !askedNow) {
            Log.i("srsendd-update", "check skipped: updates are off")
            return true
        }
        if (!running.compareAndSet(false, true)) {
            Log.i("srsendd-update", "check skipped: one is running")
            return true
        }
        try {
            // Old downloads are not deleted from now on.
            synchronized(sweeping) {}
            return check(context, askedNow, download, beforeDownload)
        } finally {
            running.set(false)
        }
    }

    private val running = java.util.concurrent.atomic.AtomicBoolean(false)

    /** Held while old downloads are deleted. A check waits for it, so the two never meet. */
    private val sweeping = Any()

    /** Deletes old downloads, unless a check, a download or an install is running. Not for the main thread. */
    private fun tidy(context: Context) = synchronized(sweeping) {
        if (running.get() || state == UpdateState.Installing) return@synchronized
        try {
            sweep(context, nothingNewer = false)
        } catch (e: Exception) {
            Log.w("srsendd-update", "old downloads were not deleted: ${e.javaClass.simpleName}")
        }
    }

    private fun sweep(context: Context, nothingNewer: Boolean) {
        val files = File(context.cacheDir, "updates").listFiles()?.filter { it.isFile } ?: return
        val kept = files.map { f ->
            val code = if (f.name.endsWith(".apk")) context.packageManager.getPackageArchiveInfo(f.path, 0)?.longVersionCode else null
            UpdatePolicy.Kept(f.name, code)
        }
        val gone = UpdatePolicy.stale(kept, ownInfo(context).first, ready?.name, nothingNewer)
        for (name in gone) File(context.cacheDir, "updates/$name").delete()
        if (gone.isNotEmpty()) Log.i("srsendd-update", "deleted ${gone.size} old download(s)")
    }

    private fun check(context: Context, askedNow: Boolean, download: Boolean, beforeDownload: () -> Unit): Boolean {
        Log.i("srsendd-update", "check started")
        prefs(context).edit().putLong(LAST_CHECK, System.currentTimeMillis()).apply()
        failure = null
        state = UpdateState.Checking
        return try {
            val release = fetchRelease(UpdatePolicy.channelOf(context.packageName), endpoint(context))
            val expected = release.code
            val own = ownInfo(context)
            if (expected == null || expected <= own.first) {
                Log.i("srsendd-update", "nothing newer: this build is ${own.first}, the release says ${expected ?: "nothing I understand"}")
                state = UpdateState.UpToDate
                version = null
                notesUrl = null
                ready = null
                prefs(context).edit().remove(FOUND).remove(FOUND_CODE).apply()
                sweep(context, nothingNewer = true)
                return true
            }
            prefs(context).edit().putString(FOUND, release.version).putLong(FOUND_CODE, expected).apply()
            out(context, release.version)
            if (!download) {
                Log.i("srsendd-update", "a newer version is out: told, nothing downloaded")
                tell(context, release.version, askedNow)
                return true
            }
            state = UpdateState.Downloading
            val dir = File(context.cacheDir, "updates").apply { mkdirs() }
            val apk = File(dir, release.apkName)
            val sums = release.sums ?: String(download(release.sumsUrl, 1 shl 20), Charsets.UTF_8)
            val want = UpdatePolicy.hashFor(sums, release.apkName) ?: throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "no hash for ${release.apkName}")
            // Only this download is kept.
            dir.listFiles()?.forEach { if (it.name.endsWith(".apk") && it != apk) it.delete() }
            if (!apk.isFile || sha256(apk) != want) {
                beforeDownload()
                downloadTo(release.apkUrl, apk, want, MAX_APK_BYTES)
            }
            if (sha256(apk) != want) {
                apk.delete()
                throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "the hash of the download does not match")
            }
            val archive = context.packageManager.getPackageArchiveInfo(apk.path, PackageManager.GET_SIGNING_CERTIFICATES)
            val refusal = UpdatePolicy.judge(
                ownPackage = context.packageName,
                ownCode = own.first,
                ownSigners = own.second,
                apkPackage = archive?.packageName,
                apkCode = archive?.longVersionCode ?: 0,
                apkSigners = signers(archive),
                expectedCode = expected,
            )
            if (refusal != null) {
                apk.delete()
                Log.w("srsendd-update", "refused: $refusal")
                throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "refused: $refusal")
            }
            ready = apk
            if (busy()) {
                Log.i("srsendd-update", "ready, waiting for the transfer to end")
                state = UpdateState.Waiting
            } else {
                install(context, apk)
            }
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

    /** The end of a check or an install that did not work: the reason is shown in Settings. */
    private fun failed(why: UpdateFailure, detail: String) {
        Log.w("srsendd-update", "failed: $why: $detail")
        failure = why
        state = UpdateState.Failed
    }

    /**
     * What a release offers: the version to show, the versionCode it must have,
     * the APK and the checksum list ([sums] when it was already read).
     */
    private class Release(
        val version: String,
        val code: Long?,
        val apkName: String,
        val apkUrl: String,
        val sumsUrl: String,
        val sums: String?,
    )

    private fun fetchRelease(channel: UpdatePolicy.Channel, url: String): Release {
        val json = JSONObject(String(download(url, 4L shl 20), Charsets.UTF_8))
        val tag = json.getString("tag_name")
        if (!UpdatePolicy.takes(channel, tag, json.optBoolean("draft"), json.optBoolean("prerelease"))) {
            error("not a release for this app")
        }
        val plain = UpdatePolicy.versionOfTag(tag)
        val name = UpdatePolicy.apkNameOf(channel, plain) ?: error("not a plain version")
        var apk: String? = null
        var sumsUrl: String? = null
        var infoUrl: String? = null
        val assets = json.getJSONArray("assets")
        for (i in 0 until assets.length()) {
            val a = assets.getJSONObject(i)
            when (a.getString("name")) {
                name -> apk = a.getString("browser_download_url")
                "SHA256SUMS" -> sumsUrl = a.getString("browser_download_url")
                UpdatePolicy.NIGHTLY_INFO -> infoUrl = a.getString("browser_download_url")
            }
        }
        val apkUrl = apk ?: error("no APK in the release")
        val sumsAt = sumsUrl ?: error("no SHA256SUMS in the release")
        if (channel == UpdatePolicy.Channel.Release) {
            val version = plain ?: error("not a plain version")
            return Release(version, UpdatePolicy.codeOf(version), name, apkUrl, sumsAt, null)
        }
        val sums = String(download(sumsAt, 1 shl 20), Charsets.UTF_8)
        // Nightly: the tag never changes, so the version comes from nightly.json,
        // which has to be the file the checksum list names.
        val bytes = download(infoUrl ?: error("no nightly.json in the release"), 64L shl 10)
        val want = UpdatePolicy.hashFor(sums, UpdatePolicy.NIGHTLY_INFO) ?: throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "no hash for nightly.json")
        if (hex(MessageDigest.getInstance("SHA-256").digest(bytes)) != want) throw UpdatePolicy.Failed(UpdateFailure.NoMatch, "the hash of nightly.json does not match")
        val info = String(bytes, Charsets.UTF_8)
        val code = UpdatePolicy.nightlyCode(info) ?: error("no versionCode in nightly.json")
        return Release(UpdatePolicy.nightlyName(info) ?: "nightly $code", code, name, apkUrl, sumsAt, sums)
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

    /**
     * A large file goes to disk as it arrives: never the whole APK in memory (a
     * phone's heap is small). What arrived is kept when the download is cut
     * short, under a name that holds the hash the whole file must have ([want]),
     * and the next try asks only for the rest. The caller checks the hash of
     * the whole file, however it came together.
     */
    private fun downloadTo(url: String, target: File, want: String, limit: Long) = patiently {
        val part = File(target.path + "." + want.take(16) + ".part")
        // What was kept of any other file is of no use.
        target.parentFile?.listFiles()?.forEach { if (it.name.endsWith(".part") && it != part) it.delete() }
        var have = if (part.isFile) part.length() else 0L
        val connection = connect(url)
        try {
            if (have > 0) {
                connection.setRequestProperty("Range", "bytes=$have-")
                // The bytes as they are in the file, so that the count is right.
                connection.setRequestProperty("Accept-Encoding", "identity")
            }
            val code = connection.responseCode
            when (UpdatePolicy.resumeOf(have, code, connection.getHeaderField("Content-Range"))) {
                UpdatePolicy.Resume.Append -> if (have > 0) Log.i("srsendd-update", "the download continues at $have bytes")
                UpdatePolicy.Resume.Restart -> {
                    Log.i("srsendd-update", "the server sent the whole file again")
                    have = 0
                }
                UpdatePolicy.Resume.Again -> {
                    part.delete()
                    throw java.io.IOException("what was kept of the download does not fit (HTTP $code)")
                }
                UpdatePolicy.Resume.Fail -> throw UpdatePolicy.Failed(UpdatePolicy.failureOfStatus(code), "HTTP $code")
            }
            val coming = connection.contentLengthLong
            val free = target.parentFile?.usableSpace ?: Long.MAX_VALUE
            if (coming > 0 && free < coming + SPARE_BYTES) {
                throw UpdatePolicy.Failed(UpdateFailure.NoSpace, "$coming bytes to come, $free free")
            }
            var total = have
            connection.inputStream.use { input ->
                java.io.FileOutputStream(part, have > 0).use { out ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        total += n
                        if (total > limit) {
                            part.delete()
                            error("too large")
                        }
                        try {
                            out.write(buffer, 0, n)
                        } catch (e: java.io.IOException) {
                            // Not the network: the storage. It is not "no connection" and is not tried again.
                            if (UpdatePolicy.isNoSpace(e)) throw UpdatePolicy.Failed(UpdateFailure.NoSpace, "the storage is full")
                            throw IllegalStateException("cannot write the download: ${e.message}")
                        }
                    }
                }
            }
            if (!part.renameTo(target)) error("cannot keep the download")
        } finally {
            connection.disconnect()
        }
    }

    /** What the system shows while a download the person asked for runs, so that it goes on when the app is left. */
    internal fun downloading(context: Context): ForegroundInfo {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, context.getString(R.string.updates_channel), NotificationManager.IMPORTANCE_DEFAULT),
        )
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentTitle(context.getString(R.string.updates_downloading, version ?: ""))
            .setProgress(0, 0, true)
            .setOngoing(true)
            .setSilent(true)
            .build()
        return ForegroundInfo(DOWNLOADING, note, android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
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

    private fun sha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
            }
        }
        return hex(digest.digest())
    }

    private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }

    private fun signers(info: android.content.pm.PackageInfo?): Set<String> {
        val list = info?.signingInfo?.apkContentsSigners ?: return emptySet()
        return list.map { hex(MessageDigest.getInstance("SHA-256").digest(it.toByteArray())) }.toSet()
    }

    /** The versionCode and signers of this app. */
    private fun ownInfo(context: Context): Pair<Long, Set<String>> {
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
        return info.longVersionCode to signers(info)
    }

    /** Hands the checked APK to the system installer. */
    private fun install(context: Context, apk: File) {
        if (!context.packageManager.canRequestPackageInstalls()) {
            Log.i("srsendd-update", "not allowed to install packages yet")
            state = UpdateState.NeedsPermission
            return
        }
        state = UpdateState.Installing
        Log.i("srsendd-update", "handing ${apk.name} to the installer")
        try {
            val installer = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
            params.setAppPackageName(context.packageName)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                // The system asks the person every time, also when this app was the installer before.
                params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED)
            }
            val id = installer.createSession(params)
            installer.openSession(id).use { session ->
                apk.inputStream().use { input ->
                    session.openWrite("srsendd.apk", 0, apk.length()).use { out ->
                        input.copyTo(out)
                        session.fsync(out)
                    }
                }
                val intent = Intent(context, InstallStatusReceiver::class.java).setPackage(context.packageName)
                val pending = PendingIntent.getBroadcast(
                    context,
                    id,
                    intent,
                    // The system adds the confirmation intent to it: it has to be mutable.
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
                )
                session.commit(pending.intentSender)
            }
        } catch (e: Exception) {
            failed(UpdateFailure.NotInstalled, "${e.javaClass.simpleName}: ${e.message}")
        }
    }

    /** From the receiver: the system wants the person's yes. */
    internal fun confirm(context: Context, intent: Intent) {
        val channel = NotificationChannel(CHANNEL, context.getString(R.string.updates_channel), NotificationManager.IMPORTANCE_DEFAULT)
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(channel)
        val tap = PendingIntent.getActivity(
            context,
            NOTIFICATION,
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentTitle(context.getString(R.string.updates_ready_title))
            .setContentText(context.getString(R.string.updates_ready_text, version ?: ""))
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build()
        manager.notify(NOTIFICATION, note)
        try {
            // In the foreground the system may open it at once.
            context.startActivity(intent)
        } catch (_: Exception) {
        }
    }

    internal fun installFailed() {
        failed(UpdateFailure.NotInstalled, "the installer did not install it")
    }
}
