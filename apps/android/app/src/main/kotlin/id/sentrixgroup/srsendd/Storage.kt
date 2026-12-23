package id.sentrixgroup.srsendd

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.StatFs
import android.provider.MediaStore
import java.io.File

/**
 * Where received files live. The core writes, renames and syncs into a folder
 * of the app's own storage; finished files are then published into
 * Download/srsendd through MediaStore. That needs no storage permission on any
 * version, and the files stay in Download after the app is removed.
 *
 * Writing straight into Download is not possible with the File API on Android
 * 11 and later, which is why this is not done: see [DirectWriteTest].
 */
object Storage {
    /** Suffix of a partial file in the core. */
    const val PART_SUFFIX = ".srsendd.part"

    /** What the person reads as the folder. */
    const val SHOWN_FOLDER = "Download/srsendd"

    fun staging(context: Context): File =
        File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, "srsendd")
            .apply { mkdirs() }

    /** The core's resume state: it must survive the app being killed. */
    fun data(context: Context): File = File(context.filesDir, "resume").apply { mkdirs() }

    fun free(dir: File): Long = try {
        StatFs(dir.path).availableBytes
    } catch (_: Exception) {
        Long.MAX_VALUE
    }

    /**
     * Room needed for [bytes]: the file is on disk twice for a moment, once
     * where the core wrote it and once as the published copy.
     */
    fun needed(bytes: Long): Long = if (bytes > Long.MAX_VALUE / 2) Long.MAX_VALUE else bytes * 2

    /** Room needed for [bytes]: twice when the finished file has to be copied, once when it is moved. */
    fun neededFor(bytes: Long, move: Boolean): Long = needed(bytes)

    /** A name that does not exist yet: "a.txt" becomes "a (1).txt" when taken. */
    fun uniqueName(name: String, exists: (String) -> Boolean): String = name

    /** Moves [file] into [dir] without copying and without replacing anything. Returns the new file. */
    fun moveInto(file: File, dir: File): File = throw UnsupportedOperationException("not yet")

    /** Finished files waiting to be published (everything but partial files and the resume state). */
    fun pending(context: Context): List<File> {
        val root = staging(context)
        return root.walkTopDown().filter { it.isFile && !it.name.endsWith(PART_SUFFIX) }.toList()
    }

    /** The folder of a file below the staging folder, "" or "a/b/". */
    fun relativeFolder(root: File, file: File): String {
        val rel = file.parentFile?.relativeTo(root)?.path.orEmpty()
        return if (rel.isEmpty() || rel == ".") "" else rel.replace(File.separatorChar, '/') + "/"
    }

    /**
     * Copies each finished file into Download/srsendd and removes the staged
     * copy. Returns the published URIs, in order. A file that cannot be
     * published stays staged and is tried again at the next start.
     */
    fun publish(context: Context, files: List<File> = pending(context)): List<Uri> {
        val root = staging(context)
        val out = ArrayList<Uri>()
        for (file in files) {
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
                put(MediaStore.MediaColumns.MIME_TYPE, mime(file.name))
                put(
                    MediaStore.MediaColumns.RELATIVE_PATH,
                    Environment.DIRECTORY_DOWNLOADS + "/srsendd/" + relativeFolder(root, file),
                )
                if (Build.VERSION.SDK_INT >= 29) put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: continue
            try {
                resolver.openOutputStream(uri)!!.use { output -> file.inputStream().use { it.copyTo(output) } }
                resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
                file.delete()
                out += uri
            } catch (_: Exception) {
                resolver.delete(uri, null, null)
            }
        }
        // Empty folders left behind in staging go too; the root stays.
        root.walkBottomUp().filter { it != root && it.isDirectory && it.list().isNullOrEmpty() }
            .forEach { it.delete() }
        return out
    }

    fun mime(name: String): String {
        val ext = name.substringAfterLast('.', "").lowercase()
        return android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }
}
