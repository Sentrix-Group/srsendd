package id.sentrixgroup.srsendd

import android.content.Intent
import android.os.Build
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Writes down what this Android says to "Open folder" with and without the
 * grant flag, and which app is in front after it. It checks nothing: the
 * files app is not ours. device-tests.sh prints the lines.
 */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class OpenFolderTest {
    @Test
    fun whatAndroidSaysWithAndWithoutTheGrantFlag() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val device = UiDevice.getInstance(instrumentation)
        val tries = listOf(
            "with the grant flag" to folderIntent("").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
            "without it" to folderIntent(""),
        )
        val lines = tries.map { (name, intent) ->
            device.pressHome()
            val said = try {
                context.startActivity(intent)
                Thread.sleep(3000)
                "started, in front: ${device.currentPackageName}"
            } catch (e: Exception) {
                "${e.javaClass.simpleName}: ${e.message}"
            }
            "open folder, API ${Build.VERSION.SDK_INT}, $name: $said"
        }
        device.pressHome()
        File(File(context.filesDir, "out").apply { mkdirs() }, "openfolder.txt").writeText(lines.joinToString("\n") + "\n")
    }
}
