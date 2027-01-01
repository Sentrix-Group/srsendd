package id.sentrixgroup.srsendd.trial

import android.content.Context
import java.io.File

/**
 * For the test with two emulators, which cannot scan each other: the code, the
 * step and the result as files that only this app and adb can read. Shut in the
 * APK for people: see EMULATOR_TEST in build.gradle.kts.
 */
object TestDoor {
    const val OPEN = BuildConfig.EMULATOR_TEST

    fun write(context: Context, name: String, text: String) {
        if (OPEN) File(context.filesDir, name).writeText(text)
    }

    /** When each step began, to lay beside the log of the system. */
    fun step(context: Context, text: String) {
        if (OPEN) File(context.filesDir, "steps.txt").appendText("${java.time.LocalTime.now()} $text\n")
    }

    /** Once: the next group of ours looks as if its network card had no address. */
    fun blind(context: Context): Boolean = OPEN && File(context.filesDir, "blind.txt").delete()

    /** How much test data: less for the many rounds of the emulators. */
    fun bytes(context: Context): Long =
        if (OPEN) runCatching { File(context.filesDir, "bytes.txt").readText().trim().toLong() }.getOrDefault(Wire.BYTES) else Wire.BYTES

    /** The code of the other emulator, once. */
    fun ticket(context: Context): String? {
        if (!OPEN) return null
        val file = File(context.filesDir, "scan.txt")
        return runCatching { file.readText().trim() }.getOrNull()?.also { file.delete() }
    }
}
