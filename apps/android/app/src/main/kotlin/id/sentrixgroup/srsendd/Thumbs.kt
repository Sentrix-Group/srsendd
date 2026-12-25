package id.sentrixgroup.srsendd

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.CancellationSignal
import android.util.Size
import java.util.concurrent.Executors
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * Small pictures of photos and videos. The system makes them at the size asked
 * for, so no file is read into memory whole; two at a time, off the main thread.
 */
object Thumbs {
    private val pool = Executors.newFixedThreadPool(2) { Thread(it, "srsendd-thumbs") }

    /** The picture of [uri] about [px] wide, or null when it has none. Cancelling ends the read. */
    suspend fun load(context: Context, uri: Uri, px: Int): Bitmap? = suspendCancellableCoroutine { waiting ->
        val signal = CancellationSignal()
        waiting.invokeOnCancellation { signal.cancel() }
        pool.execute {
            val picture = if (signal.isCanceled) {
                null
            } else {
                try {
                    context.contentResolver.loadThumbnail(uri, Size(px, px), signal)
                } catch (_: Throwable) {
                    // Not a picture, no longer readable, cancelled, or too big to decode: the row keeps its icon.
                    null
                }
            }
            if (waiting.isActive) waiting.resume(picture)
        }
    }
}
