package id.sentrixgroup.srsendd

/**
 * What an update must be before it is installed. Android itself refuses a
 * package signed by another key; this refuses it earlier and also refuses a
 * lower version and another package, with a reason that can be tested.
 */
object UpdatePolicy {
    enum class Refusal {
        /** It is not this app. */
        OtherPackage,

        /** It is signed by a key that is not the one this app has, or by none. */
        OtherSigner,

        /** It is not a higher versionCode than the one installed. */
        NotNewer,

        /** It is not the version the release says it is. */
        WrongVersion,
    }

    /**
     * The versionCode of a plain MAJOR.MINOR.PATCH version: the number
     * build.gradle.kts and apps/android/scripts/version.py make. Null for
     * anything else (a pre-release tag, a typo).
     */
    fun codeOf(version: String): Long? {
        val m = Regex("""(\d+)\.(\d+)\.(\d+)""").matchEntire(version) ?: return null
        val (major, minor, patch) = m.destructured.toList().map { it.toLongOrNull() ?: return null }
        if (minor > 99 || patch > 99 || major > 2000) return null
        return major * 1_000_000 + minor * 10_000 + patch * 100
    }

    /**
     * Which releases an app follows. The normal app follows the latest release.
     * The nightly build is another application (its id ends in ".nightly") and
     * follows the one release that the nightly workflow keeps replacing.
     */
    enum class Channel { Release, Nightly }

    const val NIGHTLY_SUFFIX = ".nightly"
    const val NIGHTLY_TAG = "nightly"
    const val NIGHTLY_APK = "srsendd-nightly-android.apk"
    const val NIGHTLY_INFO = "nightly.json"
    private const val RELEASES = "https://api.github.com/repos/Sentrix-Group/srsendd/releases"

    /** The channel of the app with this application id. */
    fun channelOf(ownPackage: String): Channel =
        if (ownPackage.endsWith(NIGHTLY_SUFFIX)) Channel.Nightly else Channel.Release

    /** The page that says what a release brought. */
    fun notesOf(channel: Channel, version: String): String = "https://github.com/Sentrix-Group/srsendd/releases/tag/" +
        if (channel == Channel.Release) "v$version" else NIGHTLY_TAG

    /** Whether to send a notification about [version]: one for each. */
    fun tells(told: String?, version: String): Boolean = told != version

    /** Where a channel reads what the newest build is. */
    fun endpointOf(channel: Channel): String = when (channel) {
        Channel.Release -> "$RELEASES/latest"
        Channel.Nightly -> "$RELEASES/tags/$NIGHTLY_TAG"
    }

    /**
     * Whether a release is one this channel takes. The normal app takes a
     * published release with a plain version tag, never a draft or a
     * pre-release. The nightly build takes only the release tagged "nightly",
     * and only while it is marked as a pre-release.
     */
    fun takes(channel: Channel, tag: String, draft: Boolean, prerelease: Boolean): Boolean = when (channel) {
        Channel.Release -> !draft && !prerelease && versionOfTag(tag) != null
        Channel.Nightly -> !draft && prerelease && tag == NIGHTLY_TAG
    }

    /** The name of the APK in a release of this channel; [version] is the plain version of a normal release. */
    fun apkNameOf(channel: Channel, version: String?): String? = when (channel) {
        Channel.Release -> version?.let { "srsendd-$it-android.apk" }
        Channel.Nightly -> NIGHTLY_APK
    }

    /**
     * The versionCode that nightly.json gives: a whole number above zero that
     * fits an Android versionCode. Null for anything else.
     */
    fun nightlyCode(info: String): Long? {
        val m = Regex(""""versionCode"\s*:\s*(\d{1,10})\s*[,}]""").find(info) ?: return null
        val code = m.groupValues[1].toLongOrNull() ?: return null
        return code.takeIf { it in 1..2_100_000_000L }
    }

    /** The versionName that nightly.json gives, for showing only. */
    fun nightlyName(info: String): String? =
        Regex(""""versionName"\s*:\s*"([0-9A-Za-z.+-]{1,80})"""").find(info)?.groupValues?.get(1)

    /** The version of a release tag such as "v0.1.0", or null when it is not a plain one. */
    fun versionOfTag(tag: String): String? = tag.removePrefix("v").takeIf { codeOf(it) != null }

    /** The hash a SHA256SUMS file gives for [name], in lower case. */
    fun hashFor(sums: String, name: String): String? = sums.lineSequence().firstNotNullOfOrNull { line ->
        val m = Regex("""([0-9a-fA-F]{64})\s+\*?(.+)""").matchEntire(line.trim()) ?: return@firstNotNullOfOrNull null
        if (m.groupValues[2] == name) m.groupValues[1].lowercase() else null
    }

    /** A check that ended, with the reason the person is told. */
    class Failed(val failure: UpdateFailure, message: String) : Exception(message)

    /** What an HTTP status other than 200 means. */
    fun failureOfStatus(code: Int): UpdateFailure = when (code) {
        403, 429 -> UpdateFailure.TooMany
        in 500..599 -> UpdateFailure.NoAnswer
        else -> UpdateFailure.Other
    }

    /** The reason behind what went wrong. A network error of any kind is "no connection". */
    fun failureOf(e: Throwable): UpdateFailure = when (e) {
        is Failed -> e.failure
        is java.io.IOException -> UpdateFailure.NoConnection
        else -> UpdateFailure.Other
    }

    /** Whether writing ended because the storage is full: the system says ENOSPC, "No space left on device". */
    fun isNoSpace(e: Throwable): Boolean = generateSequence(e) { it.cause }.take(8).any {
        val said = it.message.orEmpty()
        said.contains("ENOSPC") || said.contains("No space left", ignoreCase = true)
    }

    /** What a download does with the answer to its request, given the bytes it kept from an earlier try. */
    enum class Resume {
        /** The answer is the rest (or, with nothing kept, the whole file): write it after what is kept. */
        Append,

        /** The server sent the whole file again: what was kept is dropped, and the answer is written. */
        Restart,

        /** What was kept does not fit this file: it is dropped and the request is made again, from zero. */
        Again,

        /** The answer is an error. */
        Fail,
    }

    /**
     * [have] bytes are kept and the request asked for the rest ("Range: bytes=have-"),
     * or [have] is 0 and it asked for everything. [contentRange] is the answer's
     * Content-Range header.
     */
    fun resumeOf(have: Long, status: Int, contentRange: String?): Resume = when {
        have <= 0 -> if (status == 200) Resume.Append else Resume.Fail
        status == 200 -> Resume.Restart
        status == 206 -> if (contentRange?.trim()?.startsWith("bytes $have-") == true) Resume.Append else Resume.Again
        status == 416 -> Resume.Again
        else -> Resume.Fail
    }

    /** How long after the last check the app checks by itself when it is opened: the daily job did not run. */
    const val OVERDUE_MS = 36L * 60 * 60 * 1000

    /** Whether a check is overdue. [last] is 0 when there was none yet; a clock that went back counts as overdue. */
    fun overdue(last: Long, now: Long): Boolean = last <= 0 || now < last || now - last >= OVERDUE_MS

    /** How often a request is made again after a connection error or an HTTP 5xx. */
    const val RETRIES = 3

    /** The wait before the first, second and third new try: 2, 4 and 8 seconds. */
    fun waitBefore(retry: Int): Long = 2_000L shl (retry - 1)

    /**
     * Runs [block], and again up to [RETRIES] times when it ends with a connection
     * error or an HTTP 5xx, with a short wait before each. Any other end is final.
     */
    fun <T> retrying(sleep: (Long) -> Unit, onRetry: (Int, Exception) -> Unit = { _, _ -> }, block: () -> T): T {
        var retry = 0
        while (true) {
            try {
                return block()
            } catch (e: Exception) {
                val why = failureOf(e)
                if (retry >= RETRIES || (why != UpdateFailure.NoConnection && why != UpdateFailure.NoAnswer)) throw e
                retry++
                onRetry(retry, e)
                sleep(waitBefore(retry))
            }
        }
    }

    /** Null when the APK may be installed over this app, else the first reason it may not. */
    fun judge(
        ownPackage: String,
        ownCode: Long,
        ownSigners: Set<String>,
        apkPackage: String?,
        apkCode: Long,
        apkSigners: Set<String>,
        expectedCode: Long,
    ): Refusal? = when {
        apkPackage != ownPackage -> Refusal.OtherPackage
        apkSigners.isEmpty() || ownSigners.isEmpty() || apkSigners != ownSigners -> Refusal.OtherSigner
        apkCode <= ownCode -> Refusal.NotNewer
        apkCode != expectedCode -> Refusal.WrongVersion
        else -> null
    }

    /** A file in the folder of downloads: its name, and the versionCode of the APK in it (null: it cannot be read). */
    class Kept(val name: String, val code: Long?)

    /**
     * The downloads that are of no use any more: an APK that is not newer than
     * this app or cannot be read. The one that waits for a transfer to end
     * ([waiting]) stays. What was kept of a download that was cut short stays as
     * long as it can still continue: with [nothingNewer] it cannot.
     */
    fun stale(files: List<Kept>, ownCode: Long, waiting: String?, nothingNewer: Boolean): List<String> =
        files.filter { f ->
            when {
                f.name == waiting -> false
                f.name.endsWith(".part") -> nothingNewer
                f.name.endsWith(".apk") -> f.code == null || f.code <= ownCode
                else -> false
            }
        }.map { it.name }
}
