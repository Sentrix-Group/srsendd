package id.sentrixgroup.srsendd

import android.graphics.BitmapFactory
import java.io.InputStream

/** Reads a QR code from a picture the person chose, such as a screenshot. */
object PictureCode {
    /** The longest side a picture is read at. A code in a screenshot of a phone is still clear at that size. */
    private const val LONGEST = 2000

    /** How much smaller the picture is read: 1, 2, 4... until its longest side fits. */
    fun sample(width: Int, height: Int): Int {
        var sample = 1
        while (maxOf(width, height) / sample > LONGEST) sample *= 2
        return sample
    }

    /**
     * The text of the code in a picture, or null: no code, or not a picture that
     * can be read. [open] is called twice, for the size and for the picture. Not for the main thread.
     */
    fun read(open: () -> InputStream?): String? = try {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open()?.use { BitmapFactory.decodeStream(it, null, size) }
        if (size.outWidth <= 0 || size.outHeight <= 0) {
            null
        } else {
            val options = BitmapFactory.Options().apply { inSampleSize = sample(size.outWidth, size.outHeight) }
            open()?.use { BitmapFactory.decodeStream(it, null, options) }?.let { bitmap ->
                val w = bitmap.width
                val h = bitmap.height
                val pixels = IntArray(w * h)
                bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
                bitmap.recycle()
                val luminance = ByteArray(w * h)
                for (i in pixels.indices) {
                    val p = pixels[i]
                    luminance[i] = ((((p shr 16) and 0xFF) * 299 + ((p shr 8) and 0xFF) * 587 + (p and 0xFF) * 114) / 1000).toByte()
                }
                QrCode.decode(luminance, w, h)
            }
        }
    } catch (_: Exception) {
        null
    } catch (_: OutOfMemoryError) {
        null
    }
}
