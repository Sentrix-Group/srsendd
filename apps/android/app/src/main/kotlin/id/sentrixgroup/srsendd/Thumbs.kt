package id.sentrixgroup.srsendd

import android.content.Context
import android.graphics.Bitmap
import android.media.ThumbnailUtils
import android.net.Uri
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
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

    private val main = Handler(Looper.getMainLooper())

    /**
     * The picture of [uri] about [px] wide, or null when it has none. Cancelling ends the read.
     * The answer is given on the main thread, so a caller whose dispatcher lets it go on where
     * the wait ended goes on there: what it does next is to change what the screen shows.
     */
    suspend fun load(context: Context, uri: Uri, px: Int): Bitmap? = suspendCancellableCoroutine { waiting ->
        loadInto(context, uri, px, waiting)
    }

    /** The system's picture of [uri] about [px] wide, made on the calling thread. It throws when there is none. */
    internal fun make(context: Context, uri: Uri, px: Int, signal: CancellationSignal?): Bitmap {
        // A shot of our own is a plain file: the system makes the picture from the file, also of a video.
        val shot = Shots.fileOf(context, uri)
        return when {
            shot == null -> context.contentResolver.loadThumbnail(uri, Size(px, px), signal)
            shot.name.endsWith(".mp4") -> ThumbnailUtils.createVideoThumbnail(shot, Size(px, px), signal)
            else -> ThumbnailUtils.createImageThumbnail(shot, Size(px, px), signal)
        }
    }

    private fun loadInto(context: Context, uri: Uri, px: Int, waiting: kotlinx.coroutines.CancellableContinuation<Bitmap?>) {
        val signal = CancellationSignal()
        waiting.invokeOnCancellation { signal.cancel() }
        pool.execute {
            val picture = if (signal.isCanceled) {
                null
            } else {
                try {
                    make(context, uri, px, signal)
                } catch (_: Throwable) {
                    // Not a picture, no longer readable, cancelled, or too big to decode: the row keeps its icon.
                    null
                }
            }
            main.post { if (waiting.isActive) waiting.resume(picture) }
        }
    }
}
