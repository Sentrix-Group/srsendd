package id.sentrixgroup.srsendd

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.CompositionLocalProvider
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * Pixel art must have no seams: at the densities of real phones every pixel on
 * the screen is one of the colours of the art or the background, never a blend
 * of the two (which is what a thin line between blocks is).
 */
@org.junit.runner.RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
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
            for ((name, rows) in listOf("photo" to Icons.photo, "folder" to Icons.folder, "apps" to Icons.apps, "clock" to Icons.clock, "disk" to Icons.disk, "wifi" to Icons.wifi, "hand" to Icons.hand, "camera" to Icons.camera)) {
                this.density.floatValue = density
                art.value = { PixelIcon(rows, white, 96.dp) }
                compose.waitForIdle()
                val seen = colours(compose.onRoot().captureToImage().asAndroidBitmap())
                val bad = seen - setOf(0xFF000000.toInt(), 0xFFFFFFFF.toInt())
                assertTrue("icon $name at density $density has blended pixels: ${bad.take(3).map { Integer.toHexString(it) }}", bad.isEmpty())
            }
        }
    }

    /** Every pixel of the code is light or dark: a module that starts at half a pixel would give a third colour. */
    @Test
    fun theQrCodeHasNoSoftEdgesAtAnyDensity() {
        val link = "https://srsendd.com/r/#srs1endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)
        val allowed = setOf(Colors.Text, Colors.Bg, Colors.GoldShadow, Color.Black).map { it.toArgb() }.toSet()
        for (density in densities) {
            this.density.floatValue = density
            art.value = { QrBox(link) }
            compose.waitForIdle()
            val seen = colours(compose.onRoot().captureToImage().asAndroidBitmap())
            val bad = seen - allowed
            assertTrue("the code at density $density has blended pixels: ${bad.take(3).map { Integer.toHexString(it) }}", bad.isEmpty())
        }
    }

    @Test
    fun spritesHaveNoSeamsAtAnyDensity() {
        val sprites = listOf(
            R.drawable.sprite_logo to (5 to 5),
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

    @Test
    fun theLauncherIconSitsInTheSafeZoneAndKeepsWholeCells() {
        val size = 108 * 4
        for (id in listOf(R.drawable.ic_launcher_foreground, R.drawable.ic_launcher_monochrome)) {
            val d = androidx.core.content.ContextCompat.getDrawable(context, id)!!
            val bitmap = android.graphics.Bitmap.createBitmap(size, size, android.graphics.Bitmap.Config.ARGB_8888)
            d.setBounds(0, 0, size, size)
            d.draw(android.graphics.Canvas(bitmap))
            var left = size; var top = size; var right = -1; var bottom = -1
            for (y in 0 until size) for (x in 0 until size) {
                if (android.graphics.Color.alpha(bitmap.getPixel(x, y)) != 0) {
                    left = minOf(left, x); right = maxOf(right, x); top = minOf(top, y); bottom = maxOf(bottom, y)
                }
            }
            // Safe zone: the middle 66 of 108 dp. The logo is 50 by 50 and centred.
            val safe = 21 * 4..87 * 4
            assertTrue("$id inside the safe zone", left in safe && right in safe && top in safe && bottom in safe)
            assertEquals("$id is 50 wide", 50 * 4, right - left + 1)
            assertEquals("$id is 50 high", 50 * 4, bottom - top + 1)
            assertEquals("$id is centred", 29 * 4, left)
        }
    }

    /** Pictures of the launcher icon under a round and a square mask, for the CI artifacts. */
    @Test
    fun launcherIconPictures() {
        val dir = java.io.File(context.filesDir, "out/screens/icon").apply { mkdirs() }
        val size = 432
        val icon = androidx.core.content.ContextCompat.getDrawable(context, R.mipmap.ic_launcher) as android.graphics.drawable.AdaptiveIconDrawable
        for ((name, radius) in listOf("round" to size / 2f, "square" to size * 0.16f)) {
            val bitmap = android.graphics.Bitmap.createBitmap(size, size, android.graphics.Bitmap.Config.ARGB_8888)
            val canvas = android.graphics.Canvas(bitmap)
            canvas.drawColor(0xFF444444.toInt())
            val path = android.graphics.Path().apply { addRoundRect(0f, 0f, size.toFloat(), size.toFloat(), radius, radius, android.graphics.Path.Direction.CW) }
            canvas.save()
            canvas.clipPath(path)
            // An adaptive icon is drawn into the visible 72 dp; its layers reach 18 dp beyond that on each side.
            icon.setBounds(0, 0, size, size)
            icon.draw(canvas)
            canvas.restore()
            java.io.FileOutputStream(java.io.File(dir, "launcher-$name.png")).use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        }
        assertTrue(java.io.File(dir, "launcher-round.png").length() > 0)
    }
}
