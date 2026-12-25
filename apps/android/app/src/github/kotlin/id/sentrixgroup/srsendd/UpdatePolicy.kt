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
}
