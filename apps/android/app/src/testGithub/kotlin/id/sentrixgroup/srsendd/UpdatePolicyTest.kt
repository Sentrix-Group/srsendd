package id.sentrixgroup.srsendd

import id.sentrixgroup.srsendd.UpdatePolicy.Channel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdatePolicyTest {
    private val me = "id.sentrixgroup.srsendd"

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
    fun theHashComesFromTheLineOfTheRightFile() {
        val a = "a".repeat(64)
        val b = "B".repeat(64)
        val sums = "$a  srsendd-0.1.0-android.apk\n$b *srsendd-x86_64-pc-windows-msvc.zip\n\nnot a line\n"
        assertEquals(a, UpdatePolicy.hashFor(sums, "srsendd-0.1.0-android.apk"))
        assertEquals("b".repeat(64), UpdatePolicy.hashFor(sums, "srsendd-x86_64-pc-windows-msvc.zip"))
        assertNull(UpdatePolicy.hashFor(sums, "srsendd-0.1.0-android"))
        assertNull(UpdatePolicy.hashFor("", "x"))
    }

    @Test
    fun aVersionIsToldOnceAndTheNextOneAgain() {
        assertTrue(UpdatePolicy.tells(null, "0.2.1"))
        assertFalse(UpdatePolicy.tells("0.2.1", "0.2.1"))
        assertTrue(UpdatePolicy.tells("0.2.1", "0.2.2"))
    }

    @Test
    fun updateOpensTheApkOfTheVersionFound() {
        assertEquals(
            "https://github.com/Sentrix-Group/srsendd/releases/download/v0.2.1/srsendd-0.2.1-android.apk",
            UpdatePolicy.apkOf(UpdatePolicy.Channel.Release, "0.2.1"),
        )
        assertEquals(
            "https://github.com/Sentrix-Group/srsendd/releases/download/nightly/srsendd-nightly-android.apk",
            UpdatePolicy.apkOf(UpdatePolicy.Channel.Nightly, "0.2.0-nightly.7+abc1234"),
        )
    }

    @Test
    fun whatIsNewIsOnThePageOfTheRelease() {
        assertEquals("https://github.com/Sentrix-Group/srsendd/releases/tag/v0.2.1", UpdatePolicy.notesOf(UpdatePolicy.Channel.Release, "0.2.1"))
        assertEquals("https://github.com/Sentrix-Group/srsendd/releases/tag/nightly", UpdatePolicy.notesOf(UpdatePolicy.Channel.Nightly, "0.2.0-nightly.7+abc1234"))
    }
}
