package id.sentrixgroup.srsendd

import android.content.pm.PackageInstaller
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class ApkSetTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun file(name: String, size: Int) = File(tmp.newFolder(), name).apply { writeBytes(ByteArray(size) { (it * 31).toByte() }) }

    /** A zip with these entries, compressed as most tools write it. */
    private fun zip(vararg names: String): ByteArray {
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { zip ->
            for (name in names) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(name.toByteArray())
                zip.closeEntry()
            }
        }
        return out.toByteArray()
    }

    /** What the reader takes from [bytes], as the installer calls it. */
    private fun read(bytes: ByteArray): List<Pair<String, Int>> {
        val expected = ApkSet.entries(bytes.takeLast(ApkSet.TAIL).toByteArray()) ?: throw ApkSet.NotAnApp()
        val taken = ArrayList<Pair<String, Int>>()
        ApkSet.read(bytes.inputStream(), expected) { name, input -> taken += name to input.readBytes().size }
        return taken
    }

    private fun refused(bytes: ByteArray) {
        assertThrows(ApkSet.NotAnApp::class.java) { read(bytes) }
    }

    @Test
    fun theBaseGetsItsFixedNameAndThePartsKeepTheirs() {
        val out = File(tmp.root, "out.apks")
        ApkSet.write(out, file("anything.apk", 200_000), listOf(file("split_config.arm64_v8a.apk", 5), file("split_config.id.apk", 0)))
        java.util.zip.ZipFile(out).use { zip ->
            assertEquals(listOf("base.apk" to 200_000L, "split_config.arm64_v8a.apk" to 5L, "split_config.id.apk" to 0L), zip.entries().toList().map { it.name to it.size })
        }
        // What was written is read back whole.
        assertEquals(listOf("base.apk" to 200_000, "split_config.arm64_v8a.apk" to 5, "split_config.id.apk" to 0), read(out.readBytes()))
    }

    @Test
    fun twoPartsWithOneNameAndAStopAreRefused() {
        val out = File(tmp.root, "out.apks")
        assertThrows(IllegalArgumentException::class.java) { ApkSet.write(out, file("a.apk", 1), listOf(file("base.apk", 1))) }
        assertThrows(java.io.IOException::class.java) { ApkSet.write(out, file("a.apk", 100), emptyList()) { true } }
    }

    @Test
    fun onlyTheApksOfTheTopLevelAreTaken() {
        assertEquals(listOf("base.apk" to 8, "split_a.apk" to 11), read(zip("icon.png", "base.apk", "meta.json", "split_a.apk")))
    }

    @Test
    fun aFileThatIsNotAnAppIsRefused() {
        refused(ByteArray(0))
        refused("not a zip at all, only some text".toByteArray())
        refused(zip("split_a.apk", "split_b.apk"))
        refused(zip("base.apk", "lib/split_a.apk"))
        refused(zip("base.apk", "..\\split_a.apk"))
        refused(zip(*(listOf("base.apk") + List(ApkSet.LIMIT) { "split_$it.apk" }).toTypedArray()))
        // A name twice: the tools do not write one, so the second name is changed in the bytes.
        val twice = String(zip("base.apk", "bas2.apk"), Charsets.ISO_8859_1).replace("bas2.apk", "base.apk").toByteArray(Charsets.ISO_8859_1)
        refused(twice)
    }

    @Test
    fun aFileCutShortIsRefusedWhereverItWasCut() {
        val out = File(tmp.root, "out.apks")
        ApkSet.write(out, file("a.apk", 5000), listOf(file("split_a.apk", 3000)))
        val whole = out.readBytes()
        assertEquals(2, read(whole).size)
        // Also right after the first entry, where a reader of the stream alone would see a whole file.
        for (cut in listOf(1, 100, 5000, 5038, 5039, 5040, whole.size - 22, whole.size - 1)) {
            assertThrows("cut at $cut of ${whole.size}", ApkSet.NotAnApp::class.java) { read(whole.copyOf(cut)) }
        }
        // The end says two entries and the file has one more.
        assertThrows(ApkSet.NotAnApp::class.java) { ApkSet.read(zip("base.apk", "a.apk", "b.apk").inputStream(), 2) { _, _ -> } }
    }

    @Test
    fun theEndOfAZipIsFoundAlsoBehindAComment() {
        assertEquals(3, ApkSet.entries(zip("a", "b", "c")))
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use {
            it.setComment("PK\u0005\u0006 a comment")
            it.putNextEntry(ZipEntry("a"))
        }
        assertEquals(1, ApkSet.entries(out.toByteArray()))
        assertNull(ApkSet.entries(ByteArray(21)))
        assertNull(ApkSet.entries(ByteArray(500)))
    }

    @Test
    fun theAnswersOfTheSystemHaveTheirText() {
        assertEquals(InstallState.Installed, InstallState.of(PackageInstaller.STATUS_SUCCESS))
        assertNull("the person said no", InstallState.of(PackageInstaller.STATUS_FAILURE_ABORTED))
        assertEquals(InstallState.NoFit, InstallState.of(PackageInstaller.STATUS_FAILURE_INCOMPATIBLE))
        assertEquals(InstallState.NotAnApp, InstallState.of(PackageInstaller.STATUS_FAILURE_INVALID))
        assertEquals(InstallState.NoRoom, InstallState.of(PackageInstaller.STATUS_FAILURE_STORAGE))
        assertEquals(InstallState.Conflict, InstallState.of(PackageInstaller.STATUS_FAILURE_CONFLICT))
        assertEquals(InstallState.Failed, InstallState.of(PackageInstaller.STATUS_FAILURE))
        assertEquals(InstallState.Failed, InstallState.of(PackageInstaller.STATUS_FAILURE_BLOCKED))
        assertTrue(InstallState.entries.map { it.text }.toSet().size == InstallState.entries.size)
    }
}
