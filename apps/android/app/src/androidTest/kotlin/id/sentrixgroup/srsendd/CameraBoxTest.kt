package id.sentrixgroup.srsendd

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.compose.setContent
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlin.math.abs
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * The scan screen with the real camera on, at the size of a phone and of a
 * tablet: the picture of the camera stays inside its box. Looks at the screen
 * as a person sees it, since a camera can draw on a surface of its own.
 */
class CameraBoxTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val device = UiDevice.getInstance(instrumentation)

    private fun far(pixel: Int, colour: Int): Boolean =
        abs((pixel shr 16 and 0xFF) - (colour shr 16 and 0xFF)) > 12 ||
            abs((pixel shr 8 and 0xFF) - (colour shr 8 and 0xFF)) > 12 ||
            abs((pixel and 0xFF) - (colour and 0xFF)) > 12

    /** How many pixels of the rectangle are not [colour], and how many there are. */
    private fun others(picture: Bitmap, left: Int, top: Int, right: Int, bottom: Int, colour: Int): Pair<Int, Int> {
        var other = 0
        var all = 0
        for (y in top.coerceAtLeast(0) until bottom.coerceAtMost(picture.height)) {
            for (x in left.coerceAtLeast(0) until right.coerceAtMost(picture.width)) {
                all++
                if (far(picture.getPixel(x, y), colour)) other++
            }
        }
        return other to all
    }

    private fun look(name: String): String {
        val dir = File(context.filesDir, "out/screens/camera").apply { mkdirs() }
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        try {
            scenario.onActivity { it.setContent { ScanScreen("", false, true, {}, {}) { m -> CameraScanner(m) {} } } }
            compose.waitForIdle()
            // The camera needs a moment to open and to send its first pictures.
            Thread.sleep(6000)
            val box = compose.onNodeWithTag("scan-box").fetchSemanticsNode().boundsInWindow
            val file = File(dir, "$name.png")
            device.takeScreenshot(file)
            val picture = BitmapFactory.decodeFile(file.path)
            val density = context.resources.displayMetrics.density
            val gap = (3 * density).toInt()
            val band = (14 * density).toInt()
            val bg = 0x0B0B0B
            val inside = others(picture, box.left.toInt() + gap, box.top.toInt() + gap, box.right.toInt() - gap, box.bottom.toInt() - gap, 0x1B1C1F)
            val below = others(picture, box.left.toInt(), box.bottom.toInt() + gap, box.right.toInt(), box.bottom.toInt() + band, bg)
            val left = others(picture, box.left.toInt() - band, box.top.toInt(), box.left.toInt() - gap, box.bottom.toInt(), bg)
            val right = others(picture, box.right.toInt() + gap, box.top.toInt(), box.right.toInt() + band, box.bottom.toInt(), bg)
            return "$name: screen ${picture.width}x${picture.height}, density $density, box ${box.left.toInt()},${box.top.toInt()} to ${box.right.toInt()},${box.bottom.toInt()}; " +
                "inside ${inside.first} of ${inside.second} pixels are not the empty box; " +
                "outside, not the background: below ${below.first} of ${below.second}, left ${left.first} of ${left.second}, right ${right.first} of ${right.second}"
        } finally {
            scenario.close()
        }
    }

    @Test
    fun theCameraPictureAndItsBox() {
        instrumentation.uiAutomation.grantRuntimePermission(context.packageName, android.Manifest.permission.CAMERA)
        val lines = ArrayList<String>()
        lines += "api ${android.os.Build.VERSION.SDK_INT}"
        lines += look("phone")
        try {
            device.executeShellCommand("wm size 1600x2560")
            device.executeShellCommand("wm density 320")
            Thread.sleep(3000)
            lines += look("tablet")
        } finally {
            device.executeShellCommand("wm size reset")
            device.executeShellCommand("wm density reset")
            Thread.sleep(3000)
        }
        File(File(context.filesDir, "out/screens/camera").apply { mkdirs() }, "report.txt").writeText(lines.joinToString("\n") + "\n")
        for (line in lines) android.util.Log.i("CameraBoxTest", line)
        for (line in lines.drop(1)) {
            val seen = Regex("""inside (\d+) of (\d+)""").find(line)!!.groupValues
            assertTrue("the camera shows no picture, so nothing was tested: $line", seen[1].toLong() * 2 > seen[2].toLong())
            val outside = Regex("""(below|left|right) (\d+) of""").findAll(line).map { it.groupValues[2].toLong() }.toList()
            assertTrue("the camera picture is outside its box: $line", outside.size == 3 && outside.all { it == 0L })
        }
    }
}
