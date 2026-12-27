package id.sentrixgroup.srsendd

import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/** Whether the camera is on for a scan. The tests read it. */
object Scanning {
    @Volatile var on = false

    /** A test's answer to the camera question, in place of the system's. */
    var answer: Boolean? = null

    fun allowed(context: android.content.Context): Boolean =
        answer ?: (ContextCompat.checkSelfPermission(context, android.Manifest.permission.CAMERA) == android.content.pm.PackageManager.PERMISSION_GRANTED)
}

/** The camera preview, looking for a QR code. Calls [onText] once, with its text. */
@Composable
fun CameraScanner(modifier: Modifier, onText: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val description = stringResource(R.string.camera_view)
    val view = remember {
        PreviewView(context).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
            // A view in the tree, not a surface of its own: only that is cut at the edge of its box.
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            importantForAccessibility = android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
    }
    DisposableEffect(owner) {
        val executor = Executors.newSingleThreadExecutor()
        val found = AtomicBoolean(false)
        val future = ProcessCameraProvider.getInstance(context)
        // The page was left before the camera was ready: it must not come on.
        var left = false
        future.addListener(
            {
                if (left) return@addListener
                val provider = future.get()
                val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(executor) { image ->
                    try {
                        if (!found.get()) {
                            val plane = image.planes[0]
                            val width = image.width
                            val height = image.height
                            val rowStride = plane.rowStride
                            val buffer = plane.buffer
                            val luminance = ByteArray(width * height)
                            for (row in 0 until height) {
                                buffer.position(row * rowStride)
                                buffer.get(luminance, row * width, width)
                            }
                            val text = QrCode.decode(luminance, width, height)
                            if (text != null && Transfers.ticketIn(text) != null && found.compareAndSet(false, true)) {
                                ContextCompat.getMainExecutor(context).execute { onText(text) }
                            }
                        }
                    } finally {
                        image.close()
                    }
                }
                provider.unbindAll()
                try {
                    provider.bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                    Scanning.on = true
                } catch (_: IllegalArgumentException) {
                    // No camera on the back: the box stays dark, and a link can still be pasted.
                }
            },
            ContextCompat.getMainExecutor(context),
        )
        onDispose {
            left = true
            try {
                future.get().unbindAll()
            } catch (_: Exception) {
            }
            Scanning.on = false
            executor.shutdown()
        }
    }
    AndroidView({ view }, modifier.semantics { contentDescription = description })
}
