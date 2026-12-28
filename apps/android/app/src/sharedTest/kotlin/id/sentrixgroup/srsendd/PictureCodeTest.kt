package id.sentrixgroup.srsendd

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

/** A QR code read from a picture the person chose. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class PictureCodeTest {
    // Made up: it has the form of a ticket and is nobody's.
    private val link = "https://srsendd.com/r/#srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)

    /** A picture [width] by [height], dark like the app, with the code [cell] px a module in a light box, or without one. */
    private fun picture(width: Int, height: Int, cell: Int?): ByteArray {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(Color.rgb(11, 11, 11))
        if (cell != null) {
            val modules = QrCode.modules(link)
            val side = modules.size * cell
            val left = (width - side) / 2f
            val top = height / 3f
            val paint = Paint()
            paint.color = Color.rgb(245, 245, 245)
            canvas.drawRect(left - 4 * cell, top - 4 * cell, left + side + 4 * cell, top + side + 4 * cell, paint)
            paint.color = Color.rgb(11, 11, 11)
            for (y in modules.indices) for (x in modules.indices) {
                if (modules[y][x]) canvas.drawRect(left + x * cell, top + y * cell, left + (x + 1) * cell, top + (y + 1) * cell, paint)
            }
        }
        val out = ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
        return out.toByteArray()
    }

    private fun read(bytes: ByteArray) = PictureCode.read { ByteArrayInputStream(bytes) }

    @Test
    fun aScreenshotOfAWholePhoneScreenIsRead() {
        // A phone screen, and one so large that it is read at a quarter of its size.
        assertEquals(link, read(picture(1080, 2340, 10)))
        assertEquals(link, read(picture(1440, 3120, 14)))
        assertEquals(link, read(picture(600, 600, 6)))
    }

    @Test
    fun aPictureWithoutACodeGivesNothing() {
        assertNull(read(picture(1080, 2340, null)))
    }

    @Test
    fun aBrokenFileGivesNothing() {
        assertNull(read(ByteArray(2000) { 7 }))
        assertNull(read(picture(600, 600, 6).copyOf(300)))
        assertNull(read(ByteArray(0)))
        assertNull(PictureCode.read { null })
        assertNull(PictureCode.read { throw java.io.FileNotFoundException("gone") })
    }

    @Test
    fun aLargePictureIsReadSmaller() {
        assertEquals(1, PictureCode.sample(2000, 1500))
        assertEquals(2, PictureCode.sample(1080, 2340))
        assertEquals(2, PictureCode.sample(4000, 3000))
        assertEquals(4, PictureCode.sample(8000, 6000))
    }
}
