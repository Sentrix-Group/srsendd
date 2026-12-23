package id.sentrixgroup.srsendd

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.CompositionLocalProvider
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * Pixel art must have no seams: at the densities of real phones every pixel on
 * the screen is one of the colours of the art or the background, never a blend
 * of the two (which is what a thin line between blocks is).
 */
class PixelsTest {
    @get:Rule val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val density = androidx.compose.runtime.mutableFloatStateOf(2f)
    private val art = androidx.compose.runtime.mutableStateOf<@androidx.compose.runtime.Composable () -> Unit>({})

    @org.junit.Before
    fun show() {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(density.floatValue, 1f)) {
                Box(Modifier.size(100.dp).background(Color.Black)) { art.value() }
            }
        }
    }

    private val densities = listOf(2.0f, 2.25f, 2.625f, 2.75f, 2.8125f, 3.0f, 3.5f)

    private fun colours(bitmap: android.graphics.Bitmap): Set<Int> {
        val out = HashSet<Int>()
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        for (p in pixels) out += p or (0xFF shl 24)
        return out
    }

    @Test
    fun iconsHaveNoSeamsAtAnyDensity() {
        val white = Color.White
        for (density in densities) {
            for ((name, rows) in listOf("photo" to Icons.photo, "folder" to Icons.folder, "clock" to Icons.clock, "disk" to Icons.disk, "wifi" to Icons.wifi, "hand" to Icons.hand, "camera" to Icons.camera)) {
                this.density.floatValue = density
                art.value = { PixelIcon(rows, white, 96.dp) }
                compose.waitForIdle()
                val seen = colours(compose.onRoot().captureToImage().asAndroidBitmap())
                val bad = seen - setOf(0xFF000000.toInt(), 0xFFFFFFFF.toInt())
                assertTrue("icon $name at density $density has blended pixels: ${bad.take(3).map { Integer.toHexString(it) }}", bad.isEmpty())
            }
        }
    }

    @Test
    fun spritesHaveNoSeamsAtAnyDensity() {
        val sprites = listOf(
            R.drawable.sprite_logo to (11 to 8),
            R.drawable.sprite_phone to (7 to 13),
            R.drawable.sprite_parcel to (14 to 10),
            R.drawable.sprite_check to (9 to 7),
            R.drawable.sprite_box_open to (20 to 12),
            R.drawable.sprite_x_white to (8 to 8),
        )
        for ((id, size) in sprites) {
            val exact = crisp(context, id, size.first, size.second, false)!!
            val allowed = colours(exact) + 0xFF000000.toInt()
            for (density in densities) {
                this.density.floatValue = density
                art.value = { Sprite(id, (size.first * 4).dp, (size.second * 4).dp) }
                compose.waitForIdle()
                val seen = colours(compose.onRoot().captureToImage().asAndroidBitmap())
                val bad = seen - allowed
                assertTrue("sprite $id at density $density has blended pixels: ${bad.take(3).map { Integer.toHexString(it) }}", bad.isEmpty())
            }
        }
    }
}
