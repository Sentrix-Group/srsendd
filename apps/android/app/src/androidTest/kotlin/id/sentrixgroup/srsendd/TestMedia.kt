package id.sentrixgroup.srsendd

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import android.net.Uri
import android.provider.MediaStore
import java.io.File

/** Real files in the phone's media collections, as a picker would hand them over. */
object TestMedia {
    private const val FOLDER = "srsendd-test"
    private val made = ArrayList<Uri>()

    private fun insert(context: Context, collection: Uri, name: String, mime: String, folder: String, write: (java.io.OutputStream) -> Unit): Uri {
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH, "$folder/$FOLDER")
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val resolver = context.contentResolver
        val uri = requireNotNull(resolver.insert(collection, values)) { "no row for $name" }
        resolver.openOutputStream(uri)!!.use(write)
        resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        synchronized(made) { made += uri }
        return uri
    }

    /** A picture of [width] by [height]: two colours, so that a small copy of it is not one flat colour. */
    fun picture(context: Context, name: String = "small.png", width: Int = 320, height: Int = 240): Uri {
        // Half the memory of the usual format: the big picture of the list test must fit a small heap.
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.RGB_565)
        Canvas(bitmap).apply {
            drawColor(Color.rgb(210, 180, 130))
            drawRect(0f, 0f, width / 2f, height / 2f, Paint().apply { color = Color.rgb(30, 90, 200) })
        }
        val jpeg = name.endsWith(".jpg")
        val uri = insert(context, MediaStore.Images.Media.EXTERNAL_CONTENT_URI, name, if (jpeg) "image/jpeg" else "image/png", "Pictures") {
            bitmap.compress(if (jpeg) Bitmap.CompressFormat.JPEG else Bitmap.CompressFormat.PNG, 90, it)
        }
        bitmap.recycle()
        return uri
    }

    /** A file with the name and the type of a picture whose bytes are no picture. */
    fun broken(context: Context, name: String = "broken.jpg"): Uri =
        insert(context, MediaStore.Downloads.EXTERNAL_CONTENT_URI, name, "application/octet-stream", "Download") { it.write("not a picture".toByteArray()) }

    /** One second of one colour, encoded on the device. */
    fun video(context: Context, name: String = "small.mp4"): Uri {
        val file = File(context.cacheDir, "test-video.mp4")
        encode(file)
        val uri = insert(context, MediaStore.Video.Media.EXTERNAL_CONTENT_URI, name, "video/mp4", "Movies") { out ->
            file.inputStream().use { it.copyTo(out) }
        }
        file.delete()
        return uri
    }

    /** The smallest PDF a reader accepts: one empty page. */
    fun pdf(context: Context, name: String = "small.pdf"): Uri {
        val body = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n" +
            "2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n" +
            "3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\n" +
            "trailer<</Root 1 0 R>>\n%%EOF\n"
        return insert(context, MediaStore.Downloads.EXTERNAL_CONTENT_URI, name, "application/pdf", "Download") { it.write(body.toByteArray()) }
    }

    fun deleteAll(context: Context) {
        val all = synchronized(made) { ArrayList(made).also { made.clear() } }
        for (uri in all) {
            try {
                context.contentResolver.delete(uri, null, null)
            } catch (_: Exception) {
                // Already gone.
            }
        }
    }

    /** One second of one colour as an MP4 in [file], encoded on the device. */
    fun encode(file: File) {
        val width = 320
        val height = 240
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
            setInteger(MediaFormat.KEY_BIT_RATE, 400_000)
            setInteger(MediaFormat.KEY_FRAME_RATE, 15)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
        }
        val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        codec.start()
        val muxer = MediaMuxer(file.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        // Bright luma, then chroma that makes it a colour and not grey, whatever the layout of the planes.
        val frame = ByteArray(width * height * 3 / 2)
        java.util.Arrays.fill(frame, 0, width * height, 190.toByte())
        java.util.Arrays.fill(frame, width * height, frame.size, 80.toByte())
        val info = MediaCodec.BufferInfo()
        var track = -1
        var sent = 0
        var ended = false
        var done = false
        val deadline = System.currentTimeMillis() + 30_000
        try {
            while (!done) {
                check(System.currentTimeMillis() < deadline) { "the encoder did not finish" }
                if (!ended) {
                    val i = codec.dequeueInputBuffer(10_000)
                    if (i >= 0) {
                        val time = sent * 66_666L
                        if (sent < 15) {
                            val buffer = codec.getInputBuffer(i)!!
                            buffer.clear()
                            val n = minOf(frame.size, buffer.capacity())
                            buffer.put(frame, 0, n)
                            codec.queueInputBuffer(i, 0, n, time, 0)
                            sent++
                        } else {
                            codec.queueInputBuffer(i, 0, 0, time, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            ended = true
                        }
                    }
                }
                val o = codec.dequeueOutputBuffer(info, 10_000)
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    track = muxer.addTrack(codec.outputFormat)
                    muxer.start()
                } else if (o >= 0) {
                    val out = codec.getOutputBuffer(o)!!
                    val config = info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0
                    if (!config && info.size > 0 && track >= 0) muxer.writeSampleData(track, out, info)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) done = true
                    codec.releaseOutputBuffer(o, false)
                }
            }
        } finally {
            codec.stop()
            codec.release()
            if (track >= 0) muxer.stop()
            muxer.release()
        }
    }
}
