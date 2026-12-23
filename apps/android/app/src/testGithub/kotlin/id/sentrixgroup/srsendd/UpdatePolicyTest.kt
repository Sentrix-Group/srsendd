package id.sentrixgroup.srsendd

import id.sentrixgroup.srsendd.UpdatePolicy.Refusal
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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
}
