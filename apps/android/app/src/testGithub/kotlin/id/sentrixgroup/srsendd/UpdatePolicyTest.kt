package id.sentrixgroup.srsendd

import id.sentrixgroup.srsendd.UpdatePolicy.Channel
import id.sentrixgroup.srsendd.UpdatePolicy.Refusal
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdatePolicyTest {
    private val me = "id.sentrixgroup.srsendd"
    private val key = setOf("aa".repeat(32))

    private fun judge(
        pkg: String? = me,
        code: Long = 10_100,
        signers: Set<String> = key,
        own: Long = 10_000,
        ownSigners: Set<String> = key,
        expected: Long = 10_100,
    ) = UpdatePolicy.judge(me, own, ownSigners, pkg, code, signers, expected)

    @Test
    fun aNewerBuildOfThisAppSignedByTheSameKeyIsAccepted() {
        assertNull(judge())
    }

    @Test
    fun anotherPackageIsRefused() {
        assertEquals(Refusal.OtherPackage, judge(pkg = "com.example.other"))
        assertEquals(Refusal.OtherPackage, judge(pkg = null))
        // The debug build is another package than the release build.
        assertEquals(Refusal.OtherPackage, judge(pkg = "$me.debug"))
    }

    @Test
    fun anotherSignerIsRefusedAndSoIsNoSigner() {
        assertEquals(Refusal.OtherSigner, judge(signers = setOf("bb".repeat(32))))
        assertEquals(Refusal.OtherSigner, judge(signers = emptySet()))
        assertEquals(Refusal.OtherSigner, judge(signers = key + "bb".repeat(32)))
        assertEquals(Refusal.OtherSigner, judge(ownSigners = emptySet()))
    }

    @Test
    fun aLowerOrEqualVersionCodeIsRefused() {
        assertEquals(Refusal.NotNewer, judge(code = 10_000, expected = 10_000))
        assertEquals(Refusal.NotNewer, judge(code = 9_900, expected = 9_900))
    }

    @Test
    fun anApkThatIsNotTheVersionOfTheReleaseIsRefused() {
        assertEquals(Refusal.WrongVersion, judge(code = 10_200, expected = 10_100))
    }

    @Test
    fun theReasonsAreInOrderPackageFirstThenSignerThenVersion() {
        assertEquals(Refusal.OtherPackage, judge(pkg = "x", signers = emptySet(), code = 1))
        assertEquals(Refusal.OtherSigner, judge(signers = emptySet(), code = 1))
    }

    @Test
    fun theVersionCodeIsTheOneGradleAndTheScriptMake() {
        assertEquals(10_000L, UpdatePolicy.codeOf("0.1.0"))
        assertEquals(10_100L, UpdatePolicy.codeOf("0.1.1"))
        assertEquals(1_020_300L, UpdatePolicy.codeOf("1.2.3"))
        assertEquals(100_000L, UpdatePolicy.codeOf("0.10.0"))
        for (bad in listOf("0.1", "0.1.0-rc1", "v0.1.0", "0.100.0", "a.b.c", "")) assertNull(bad, UpdatePolicy.codeOf(bad))
        assertEquals(true, UpdatePolicy.codeOf("0.9.9")!! < UpdatePolicy.codeOf("0.10.0")!!)
    }

    @Test
    fun aTagIsAVersionOnlyWhenItIsAPlainOne() {
        assertEquals("0.1.0", UpdatePolicy.versionOfTag("v0.1.0"))
        assertEquals("0.1.0", UpdatePolicy.versionOfTag("0.1.0"))
        assertNull(UpdatePolicy.versionOfTag("v0.1.0-rc1"))
        assertNull(UpdatePolicy.versionOfTag("nightly"))
    }

    private val nightly = "$me.nightly"

    @Test
    fun theApplicationIdSaysWhichReleasesAnAppFollows() {
        assertEquals(Channel.Release, UpdatePolicy.channelOf(me))
        assertEquals(Channel.Nightly, UpdatePolicy.channelOf(nightly))
        // Only the end of the id counts, and the debug build is not nightly.
        assertEquals(Channel.Release, UpdatePolicy.channelOf("$me.debug"))
        assertEquals(Channel.Release, UpdatePolicy.channelOf("id.nightly.srsendd"))
        assertEquals(
            "https://api.github.com/repos/Sentrix-Group/srsendd/releases/latest",
            UpdatePolicy.endpointOf(Channel.Release),
        )
        assertEquals(
            "https://api.github.com/repos/Sentrix-Group/srsendd/releases/tags/nightly",
            UpdatePolicy.endpointOf(Channel.Nightly),
        )
    }

    @Test
    fun theNormalAppTakesOnlyAPublishedReleaseWithAPlainVersion() {
        assertTrue(UpdatePolicy.takes(Channel.Release, "v0.1.1", draft = false, prerelease = false))
        assertFalse(UpdatePolicy.takes(Channel.Release, "v0.1.1", draft = false, prerelease = true))
        assertFalse(UpdatePolicy.takes(Channel.Release, "v0.1.1", draft = true, prerelease = false))
        // The nightly release is refused twice over: its tag and its pre-release mark.
        assertFalse(UpdatePolicy.takes(Channel.Release, "nightly", draft = false, prerelease = true))
        assertFalse(UpdatePolicy.takes(Channel.Release, "nightly", draft = false, prerelease = false))
    }

    @Test
    fun theNightlyBuildTakesOnlyTheNightlyPreRelease() {
        assertTrue(UpdatePolicy.takes(Channel.Nightly, "nightly", draft = false, prerelease = true))
        // Not marked as a pre-release: refused.
        assertFalse(UpdatePolicy.takes(Channel.Nightly, "nightly", draft = false, prerelease = false))
        assertFalse(UpdatePolicy.takes(Channel.Nightly, "nightly", draft = true, prerelease = true))
        // A normal release, also a pre-release of one, is not for the nightly build.
        assertFalse(UpdatePolicy.takes(Channel.Nightly, "v0.1.1", draft = false, prerelease = false))
        assertFalse(UpdatePolicy.takes(Channel.Nightly, "v0.2.0-rc1", draft = false, prerelease = true))
        assertFalse(UpdatePolicy.takes(Channel.Nightly, "Nightly", draft = false, prerelease = true))
    }

    @Test
    fun eachChannelLooksForItsOwnApkName() {
        assertEquals("srsendd-0.1.1-android.apk", UpdatePolicy.apkNameOf(Channel.Release, "0.1.1"))
        assertNull(UpdatePolicy.apkNameOf(Channel.Release, null))
        assertEquals("srsendd-nightly-android.apk", UpdatePolicy.apkNameOf(Channel.Nightly, null))
        assertEquals("srsendd-nightly-android.apk", UpdatePolicy.apkNameOf(Channel.Nightly, "0.1.1"))
    }

    @Test
    fun theNightlyVersionCodeComesFromNightlyJson() {
        val info = """{"versionCode": 42, "versionName": "0.1.0-nightly.42+abc1234", "commit": "abc1234"}"""
        assertEquals(42L, UpdatePolicy.nightlyCode(info))
        assertEquals("0.1.0-nightly.42+abc1234", UpdatePolicy.nightlyName(info))
        assertEquals(7L, UpdatePolicy.nightlyCode("""{"versionCode":7}"""))
        for (bad in listOf(
            "",
            "{}",
            """{"versionCode": 0}""",
            """{"versionCode": -3}""",
            """{"versionCode": "42"}""",
            """{"versionCode": 4.2}""",
            """{"versionCode": 99999999999}""",
            """{"versionCode": 3000000000}""",
            """{"code": 42}""",
        )) assertNull(bad, UpdatePolicy.nightlyCode(bad))
        assertNull(UpdatePolicy.nightlyName("""{"versionCode": 42}"""))
        assertNull(UpdatePolicy.nightlyName("""{"versionName": "<b>x</b>"}"""))
    }

    @Test
    fun aNightlyBuildUpdatesOnlyToANewerNightlyOfTheSameKey() {
        val nightlyKey = setOf("cc".repeat(32))
        fun judgeNightly(pkg: String? = nightly, code: Long = 43, signers: Set<String> = nightlyKey, expected: Long = 43) =
            UpdatePolicy.judge(nightly, 42, nightlyKey, pkg, code, signers, expected)
        assertNull(judgeNightly())
        // The normal app is another package, whatever its version and key.
        assertEquals(Refusal.OtherPackage, judgeNightly(pkg = me, code = 10_100, signers = key, expected = 10_100))
        assertEquals(Refusal.OtherPackage, judgeNightly(pkg = me, signers = nightlyKey))
        assertEquals(Refusal.OtherSigner, judgeNightly(signers = key))
        assertEquals(Refusal.NotNewer, judgeNightly(code = 42, expected = 42))
        assertEquals(Refusal.NotNewer, judgeNightly(code = 41, expected = 41))
        // Not the build nightly.json names.
        assertEquals(Refusal.WrongVersion, judgeNightly(code = 44, expected = 43))
    }

    @Test
    fun theNormalAppRefusesANightlyBuild() {
        assertEquals(Refusal.OtherPackage, judge(pkg = nightly))
        assertEquals(Refusal.OtherPackage, judge(pkg = nightly, signers = setOf("cc".repeat(32)), code = 43, expected = 43))
    }

    @Test
    fun theHashComesFromTheLineOfTheRightFile() {
        val a = "a".repeat(64)
        val b = "B".repeat(64)
        val sums = "$a  srsendd-0.1.0-android.apk\n$b *srsendd-x86_64-pc-windows-msvc.zip\n\nnot a line\n"
        assertEquals(a, UpdatePolicy.hashFor(sums, "srsendd-0.1.0-android.apk"))
        assertEquals("b".repeat(64), UpdatePolicy.hashFor(sums, "srsendd-x86_64-pc-windows-msvc.zip"))
        assertNull(UpdatePolicy.hashFor(sums, "srsendd-0.1.0-android"))
        assertNull(UpdatePolicy.hashFor("", "x"))
    }

    private fun stale(vararg files: Pair<String, Long?>, waiting: String? = null, nothingNewer: Boolean = false) =
        UpdatePolicy.stale(files.map { UpdatePolicy.Kept(it.first, it.second) }, 10_100, waiting, nothingNewer)

    @Test
    fun theInstalledAndOlderDownloadsAreDeleted() {
        assertEquals(
            listOf("srsendd-0.1.1-android.apk", "srsendd-0.1.0-android.apk"),
            stale("srsendd-0.1.1-android.apk" to 10_100L, "srsendd-0.1.0-android.apk" to 10_000L, "srsendd-0.1.2-android.apk" to 10_200L),
        )
    }

    @Test
    fun aDownloadThatCannotBeReadIsDeleted() {
        assertEquals(listOf("srsendd-nightly-android.apk"), stale("srsendd-nightly-android.apk" to null))
    }

    @Test
    fun theDownloadThatWaitsForATransferStays() {
        assertEquals(emptyList<String>(), stale("srsendd-0.1.2-android.apk" to 10_200L, waiting = "srsendd-0.1.2-android.apk"))
        // Also when it could not be read just now.
        assertEquals(emptyList<String>(), stale("srsendd-0.1.2-android.apk" to null, waiting = "srsendd-0.1.2-android.apk"))
    }

    @Test
    fun whatWasKeptOfADownloadStaysWhileItCanContinue() {
        val part = "srsendd-0.1.2-android.apk.0123456789abcdef.part" to null
        assertEquals(emptyList<String>(), stale(part))
        assertEquals(listOf(part.first), stale(part, nothingNewer = true))
    }

    @Test
    fun aVersionIsToldOnceAndTheNextOneAgain() {
        assertTrue(UpdatePolicy.tells(null, "0.2.1"))
        assertFalse(UpdatePolicy.tells("0.2.1", "0.2.1"))
        assertTrue(UpdatePolicy.tells("0.2.1", "0.2.2"))
    }

    @Test
    fun whatIsNewIsOnThePageOfTheRelease() {
        assertEquals("https://github.com/Sentrix-Group/srsendd/releases/tag/v0.2.1", UpdatePolicy.notesOf(UpdatePolicy.Channel.Release, "0.2.1"))
        assertEquals("https://github.com/Sentrix-Group/srsendd/releases/tag/nightly", UpdatePolicy.notesOf(UpdatePolicy.Channel.Nightly, "0.2.0-nightly.7+abc1234"))
    }

    @Test
    fun otherFilesAreLeftAlone() {
        assertEquals(emptyList<String>(), stale("notes.txt" to null, nothingNewer = true))
    }
}
