package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class ApkSetTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun file(name: String, size: Int) = File(tmp.newFolder(), name).apply { writeBytes(ByteArray(size) { (it * 31).toByte() }) }

    @Test
    fun theBaseGetsItsFixedNameAndThePartsKeepTheirs() {
        val out = File(tmp.root, "out.apks")
        ApkSet.write(out, file("anything.apk", 200_000), listOf(file("split_config.arm64_v8a.apk", 5), file("split_config.id.apk", 0)))
        java.util.zip.ZipFile(out).use { zip ->
            assertEquals(listOf("base.apk" to 200_000L, "split_config.arm64_v8a.apk" to 5L, "split_config.id.apk" to 0L), zip.entries().toList().map { it.name to it.size })
        }
    }

    @Test
    fun twoPartsWithOneNameAndAStopAreRefused() {
        val out = File(tmp.root, "out.apks")
        assertThrows(IllegalArgumentException::class.java) { ApkSet.write(out, file("a.apk", 1), listOf(file("base.apk", 1))) }
        assertThrows(java.io.IOException::class.java) { ApkSet.write(out, file("a.apk", 100), emptyList()) { true } }
    }
}
