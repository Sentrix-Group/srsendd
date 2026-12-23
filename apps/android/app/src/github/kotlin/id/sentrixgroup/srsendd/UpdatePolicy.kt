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
