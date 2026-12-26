package id.sentrixgroup.srsendd

import android.content.Context
import android.net.Uri
import androidx.core.content.FileProvider
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

/**
 * Photos and videos taken for a transfer. The phone's camera app writes each
 * one into a folder of its own under cacheDir/shots, which holds nothing else
 * and is the only folder the provider in the manifest gives out. Nothing goes
 * to the gallery, and a shot is deleted with the pick it belongs to.
 */
object Shots {
    const val FOLDER = "shots"

    /** Stands in for the camera app in tests: writes to the address and says whether a shot was taken. */
    internal var camera: ((context: Context, uri: Uri, video: Boolean) -> Boolean)? = null

    fun root(context: Context): File = File(context.cacheDir, FOLDER)

    private fun authority(context: Context) = "${context.packageName}.shots"

    /** "IMG_20261226_101502.jpg", the way a camera names it. */
    fun name(video: Boolean, now: Long): String {
        val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date(now))
        return if (video) "VID_$stamp.mp4" else "IMG_$stamp.jpg"
    }

    /** A new folder with the name of the file the camera will write. The file itself is not made. */
    fun newFile(context: Context, video: Boolean, now: Long = System.currentTimeMillis()): File {
        val dir = File(root(context), UUID.randomUUID().toString()).apply { mkdirs() }
        return File(dir, name(video, now))
    }

    /** The address the camera app writes to. Only a file under [root] has one. */
    fun uriOf(context: Context, file: File): Uri = FileProvider.getUriForFile(context, authority(context), file)

    /** The file behind one of our own addresses, for its small picture. */
    fun fileOf(context: Context, uri: Uri): File? {
        if (uri.scheme != "content" || uri.authority != authority(context)) return null
        val parts = uri.pathSegments
        if (parts.size != 3 || parts[0] != FOLDER) return null
        val root = root(context).canonicalFile
        val file = File(File(root, parts[1]), parts[2]).canonicalFile
        return file.takeIf { it.parentFile?.parentFile == root && it.isFile }
    }
}
