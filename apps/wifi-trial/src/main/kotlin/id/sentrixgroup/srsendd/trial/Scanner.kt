package id.sentrixgroup.srsendd.trial

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.EncodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.QRCodeWriter
import java.util.concurrent.Executors

object Qr {
    /** One pixel for each module, with the white edge a scanner needs. The view makes it large. */
    fun bitmap(text: String): Bitmap {
        val m = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 4))
        val pixels = IntArray(m.width * m.height) { if (m[it % m.width, it / m.width]) 0xFF000000.toInt() else 0xFFFFFFFF.toInt() }
        return Bitmap.createBitmap(pixels, m.width, m.height, Bitmap.Config.ARGB_8888)
    }

    fun decode(luminance: ByteArray, width: Int, height: Int): String? = try {
        val source = PlanarYUVLuminanceSource(luminance, width, height, 0, 0, width, height, false)
        QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source)), mapOf(DecodeHintType.TRY_HARDER to true)).text
    } catch (_: ReaderException) {
        null
    }
}

/** The camera of the back, looking for a code of the trial. From the scanner of the app. */
class Scanner(private val activity: ComponentActivity, private val onTicket: (Ticket) -> Unit, private val onNoCamera: () -> Unit) {
    val view = PreviewView(activity).apply {
        scaleType = PreviewView.ScaleType.FILL_CENTER
        implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        contentDescription = "Gambar kamera"
    }
    private val executor = Executors.newSingleThreadExecutor()
    private var provider: ProcessCameraProvider? = null
    private var left = false

    init {
        val future = ProcessCameraProvider.getInstance(activity)
        future.addListener({ if (!left) open(future) }, activity.mainExecutor)
    }

    private fun open(future: com.google.common.util.concurrent.ListenableFuture<ProcessCameraProvider>) {
        try {
            val p = future.get()
            provider = p
            val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
            val analysis = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
            analysis.setAnalyzer(executor) { image ->
                image.use {
                    val plane = image.planes[0]
                    val luminance = ByteArray(image.width * image.height)
                    for (row in 0 until image.height) {
                        plane.buffer.position(row * plane.rowStride)
                        plane.buffer.get(luminance, row * image.width, image.width)
                    }
                    val ticket = Qr.decode(luminance, image.width, image.height)?.let(Ticket::parse)
                    if (ticket != null) activity.runOnUiThread { if (!left) onTicket(ticket) }
                }
            }
            p.unbindAll()
            p.bindToLifecycle(activity, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
        } catch (_: Exception) {
            onNoCamera()
        }
    }

    fun close() {
        if (left) return
        left = true
        runCatching { provider?.unbindAll() }
        executor.shutdown()
    }
}
