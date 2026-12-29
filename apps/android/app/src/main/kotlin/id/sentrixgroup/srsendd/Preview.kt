package id.sentrixgroup.srsendd

import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * One large picture of a photo or a video, read with this app's own access to
 * the file. One at a time, off the main thread, and never larger than asked:
 * a photo of many megapixels is decoded small, not read whole.
 */
object Previews {
    private val pool = Executors.newSingleThreadExecutor { Thread(it, "srsendd-preview") }

    private val main = Handler(Looper.getMainLooper())

    /**
     * The picture of [uri] that fits [width] by [height], or null when none can
     * be made. The answer is given on the main thread. A picture that is ready
     * after the wait was cancelled is thrown away.
     */
    suspend fun load(context: Context, uri: Uri, video: Boolean, width: Int, height: Int): Bitmap? = suspendCancellableCoroutine { waiting ->
        val cancelled = AtomicBoolean(false)
        waiting.invokeOnCancellation { cancelled.set(true) }
        pool.execute {
            val picture = if (cancelled.get()) null else make(context, uri, video, width, height)
            main.post { if (waiting.isActive) waiting.resume(picture) else picture?.recycle() }
        }
    }

    private fun make(context: Context, uri: Uri, video: Boolean, width: Int, height: Int): Bitmap? {
        val large = try {
            if (video) frame(context, uri, width, height) else photo(context, uri, width, height)
        } catch (_: Throwable) {
            // Not readable, not a picture, or too big even at this size.
            null
        }
        if (large != null) return large
        // What the row shows, as large as the system gives it.
        return try {
            Thumbs.make(context, uri, minOf(width, height), null)
        } catch (_: Throwable) {
            null
        }
    }

    /** The largest size of the same shape that fits and is not larger than the picture itself. */
    internal fun fit(width: Int, height: Int, maxWidth: Int, maxHeight: Int): Pair<Int, Int> {
        val scale = minOf(1f, maxWidth.toFloat() / width, maxHeight.toFloat() / height)
        return maxOf(1, Math.round(width * scale)) to maxOf(1, Math.round(height * scale))
    }

    /** The decoder turns the picture the right way up by itself, and gives the size it then has. */
    private fun photo(context: Context, uri: Uri, width: Int, height: Int): Bitmap {
        val shot = Shots.fileOf(context, uri)
        val source = if (shot != null) ImageDecoder.createSource(shot) else ImageDecoder.createSource(context.contentResolver, uri)
        return ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
            val (w, h) = fit(info.size.width, info.size.height, width, height)
            decoder.setTargetSize(w, h)
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.memorySizePolicy = ImageDecoder.MEMORY_POLICY_LOW_RAM
        }
    }

    private fun frame(context: Context, uri: Uri, width: Int, height: Int): Bitmap? {
        val retriever = MediaMetadataRetriever()
        try {
            val shot = Shots.fileOf(context, uri)
            if (shot != null) retriever.setDataSource(shot.path) else retriever.setDataSource(context, uri)
            return retriever.getScaledFrameAtTime(-1, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, width, height)
        } finally {
            retriever.release()
        }
    }
}

/** True for a pick that opens as a preview in the app: one photo or one video with an address. */
fun previewable(pick: Pick): Boolean {
    val item = if (pick.folder) null else pick.items.singleOrNull()
    if (item?.uri == null) return false
    val kind = kindOf(item.mime, item.path)
    return kind == Kind.Photo || kind == Kind.Video
}

/** The address a preview is remembered by, so that it survives a turn of the phone. */
fun previewKey(pick: Pick): String? = if (previewable(pick)) pick.items.single().uri.toString() else null

/**
 * The check screen, or the preview of the pick whose address is [previewOf].
 * A tap on a photo or a video row sets it through [onPreview]; every other
 * file goes to [onOpen]. "Remove from the list" does what the row's button does.
 */
@Composable
fun CheckOrPreview(
    picks: List<Pick>,
    reading: Boolean,
    previewOf: String?,
    onPreview: (String?) -> Unit,
    onBack: () -> Unit,
    onRemove: (Int) -> Unit,
    onAdd: () -> Unit,
    onGo: () -> Unit,
    onOpen: (Pick) -> Unit,
    onCamera: () -> Unit,
    onApp: (() -> Unit)? = null,
    preparing: Boolean = false,
    pickedMost: Int = 0,
) {
    val index = if (previewOf == null) -1 else picks.indexOfFirst { previewKey(it) == previewOf }
    // The pick is gone, removed here or elsewhere: nothing is left to show.
    LaunchedEffect(previewOf, index) { if (previewOf != null && index < 0) onPreview(null) }
    if (index >= 0) {
        PreviewScreen(
            pick = picks[index],
            onClose = { onPreview(null) },
            onRemove = {
                onPreview(null)
                onRemove(index)
            },
        )
    } else {
        CheckScreen(
            picks = picks,
            reading = reading,
            onBack = onBack,
            onRemove = onRemove,
            onAdd = onAdd,
            onGo = onGo,
            onOpen = { pick -> previewKey(pick)?.let(onPreview) ?: onOpen(pick) },
            onCamera = onCamera,
            onApp = onApp,
            preparing = preparing,
            pickedMost = pickedMost,
        )
    }
}

/**
 * What will be sent, large: the photo, or one still picture of the video with
 * a play mark. As large as it fits and not cropped, with the name and the size
 * under it. When no picture can be made, the icon of its kind stands there.
 */
@Composable
fun PreviewScreen(pick: Pick, onClose: () -> Unit, onRemove: () -> Unit) {
    val item = pick.items.singleOrNull()
    val kind = item?.let { kindOf(it.mime, it.path) }
    val uri = item?.uri
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).testTag("preview")) {
            BoxWithConstraints(
                Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp),
                contentAlignment = Alignment.Center,
            ) {
                val width = constraints.maxWidth
                val height = constraints.maxHeight
                var picture by remember(uri) { mutableStateOf<ImageBitmap?>(null) }
                var tried by remember(uri) { mutableStateOf(uri == null) }
                if (uri != null && width > 0 && height > 0) {
                    val context = LocalContext.current
                    // Closing the preview, or a turn of the phone, cancels the read.
                    LaunchedEffect(uri, width, height) {
                        picture = Previews.load(context, uri, kind == Kind.Video, width, height)?.asImageBitmap()
                        tried = true
                    }
                }
                val shown = picture
                if (shown != null) {
                    Image(shown, null, Modifier.fillMaxSize().testTag("preview-picture"), contentScale = ContentScale.Fit)
                    if (kind == Kind.Video) {
                        Box(Modifier.size(56.dp).background(Colors.Bg.copy(alpha = 0.75f)).testTag("preview-play"), contentAlignment = Alignment.Center) {
                            PixelIcon(Icons.play, Colors.Text, 32.dp)
                        }
                    }
                } else if (tried) {
                    PixelIcon(iconOf(kind), Colors.Gold, 72.dp, Modifier.testTag("preview-icon"))
                }
            }
            // With large text on a small screen this part scrolls, so both buttons can be reached.
            Column(
                Modifier.weight(1f, fill = false).fillMaxWidth().verticalScroll(rememberScrollState())
                    .padding(start = 20.dp, end = 20.dp, bottom = 16.dp),
            ) {
                T(Format.safe(pick.label), Modifier.testTag("preview-name"), size = 15.sp, weight = FontWeight.Medium)
                T(Format.bytes(pick.bytes), Modifier.padding(top = 2.dp, bottom = 14.dp).testTag("preview-size"), size = 13.sp, color = Colors.Body)
                PrimaryButton(stringResource(R.string.close), onClose, Modifier.testTag("preview-close"))
                OutlineButton(stringResource(R.string.preview_remove), onRemove, Modifier.padding(top = 10.dp).testTag("preview-remove"))
            }
        }
    }
}
