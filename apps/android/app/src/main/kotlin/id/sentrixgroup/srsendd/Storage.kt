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
 * of the app's own storage (the staging folder), because the core needs a path
 * it can rename in. Finished files then go to Download/srsendd. (The folder
 * under Android/data cannot be renamed into Download: the emulator answers
 * "Cross-device link", so the staging folder is Android/media on API 30+.)
 *
 * - On Android 11 and later, and when Download is on the same volume, they are
 *   moved there with a rename: no second copy, so the room needed is the size
 *   once. The probe in [DirectWriteTest] found that the File API may create and
 *   rename files in Download on API 30 and 36, and refuses on API 29.
 * - Otherwise (API 29, or a move that fails) they are copied in through
 *   MediaStore, which needs no storage permission on any version. The room
 *   needed is then twice the size, for the moment both copies exist.
 *
 * Neither path replaces a file that is already there. The files stay in
 * Download after the app is removed.
 */
object Storage {
    /** Suffix of a partial file in the core. */
    const val PART_SUFFIX = ".srsendd.part"

    /** What the person reads as the folder. */
    const val SHOWN_FOLDER = "Download/srsendd"

    /**
     * Where the core writes. On Android 11 and later this is the app's media
     * folder (Android/media/<app>): unlike Android/data it is on the same
     * mount as Download, so a finished file can be renamed into Download
     * instead of copied. Elsewhere it is the app's own external folder.
     */
    fun staging(context: Context): File {
        val base = if (Build.VERSION.SDK_INT >= 30) context.externalMediaDirs.firstOrNull() else null
        return File(base ?: context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, "srsendd")
            .apply { mkdirs() }
    }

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
    fun neededFor(bytes: Long, move: Boolean): Long = if (move) bytes else needed(bytes)

    /** A name that does not exist yet: "a.txt" becomes "a (1).txt" when taken. */
    fun uniqueName(name: String, exists: (String) -> Boolean): String {
        if (!exists(name)) return name
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        var n = 1
        while (true) {
            val candidate = "$stem ($n)$ext"
            if (!exists(candidate)) return candidate
            n++
        }
    }

    /** Moves [file] into [dir] without copying and without replacing anything. Returns the new file. */
    fun moveInto(file: File, dir: File): File {
        dir.mkdirs()
        var name = uniqueName(file.name) { File(dir, it).exists() }
        while (true) {
            val target = File(dir, name)
            // Created first, exclusively, so a name taken a moment ago is never replaced.
            if (target.createNewFile()) {
                try {
                    java.nio.file.Files.move(
                        file.toPath(),
                        target.toPath(),
                        java.nio.file.StandardCopyOption.ATOMIC_MOVE,
                    )
                } catch (e: Exception) {
                    target.delete()
                    throw e
                }
                return target
            }
            name = uniqueName(file.name) { File(dir, it).exists() || it == name }
        }
    }

    /** The public folder the person reads as Download/srsendd. */
    fun downloads(): File = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "srsendd")

    /** Why the last move failed, for the tests and the CI log; never shown to anyone. */
    @Volatile
    internal var lastMoveError: String? = null

    /**
     * Whether finished files can be moved into [downloads]: Android 11 or later,
     * and a real move of a small probe file works. The probe does what the
     * publish does, so the room we ask for is the room that is needed.
     */
    fun canMove(context: Context): Boolean {
        if (Build.VERSION.SDK_INT < 30) return false
        val probe = File(staging(context), ".move-probe-${System.nanoTime()}")
        return try {
            probe.writeText("probe")
            val target = downloads()
            val moved = moveInto(probe, File(target, ".probe"))
            moved.delete()
            moved.parentFile?.delete()
            true
        } catch (e: Exception) {
            lastMoveError = e.javaClass.simpleName + ": " + e.message
            probe.delete()
            false
        }
    }

    /**
     * Whether Android is looking through the storage, as after a restart. When
     * it ends it forgets every file that was not where it looked, so a file
     * moved meanwhile loses its owner and this app cannot open it any more. A
     * file added meanwhile is safe. A test says its own.
     */
    internal var scanning: (Context) -> Boolean = ::scanRuns

    internal fun scanRuns(context: Context): Boolean = try {
        context.contentResolver.query(MediaStore.getMediaScannerUri(), null, null, null, null)
            ?.use { it.moveToFirst() && !it.isNull(0) } ?: false
    } catch (_: Exception) {
        false
    }

    /** Finished files waiting to be published (everything but partial files and the resume state). */
    fun pending(context: Context): List<File> {
        val root = staging(context)
        return root.walkTopDown().filter { it.isFile && !it.name.endsWith(PART_SUFFIX) }.toList()
    }

    private fun below(root: File, file: File) = file.relativeTo(root).path.replace(File.separatorChar, '/')

    /**
     * The finished files of one transfer below [root]: those under the names
     * of its offer, [top], and those the engine said it finished, [received],
     * which have another name when theirs was taken. Without an offer, all.
     */
    fun ours(root: File, top: List<TopEntry>?, received: List<String>): List<File> {
        val finished = { f: File -> f.isFile && !f.name.endsWith(PART_SUFFIX) }
        if (top == null) return root.walkTopDown().filter(finished).toList()
        val out = LinkedHashSet<File>()
        for (entry in top) File(root, entry.name).walkTopDown().filter(finished).forEach { out += it }
        received.map { File(root, it) }.filter(finished).forEach { out += it }
        return out.toList()
    }

    /** The folders of the offer [top] below [root] with no file in them, as paths below [root]. */
    fun emptyFolders(root: File, top: List<TopEntry>?): List<String> =
        top.orEmpty().filter { it.folder }.flatMap { entry ->
            File(root, entry.name).walkTopDown().filter { dir -> dir.isDirectory && dir.walkTopDown().none { it.isFile } }.map { below(root, it) }.toList()
        }.sorted()

    /** Every file below [root] now, as paths below it. */
    fun stagedNow(root: File): Set<String> = root.walkTopDown().filter { it.isFile }.map { below(root, it) }.toSet()

    /**
     * The bytes below [root] in files that were not there [before]: what a
     * transfer wrote so far. The engine cuts a partial file to what it keeps
     * before it writes on, so its length is room that is not needed again.
     */
    fun heldSince(root: File, before: Set<String>): Long =
        root.walkTopDown().filter { it.isFile && !it.name.startsWith(".move-probe-") && below(root, it) !in before }.sumOf { it.length() }

    /** The folder of a file below the staging folder, "" or "a/b/". */
    fun relativeFolder(root: File, file: File): String {
        val rel = file.parentFile?.relativeTo(root)?.path.orEmpty()
        return if (rel.isEmpty() || rel == ".") "" else rel.replace(File.separatorChar, '/') + "/"
    }

    /** srsendd 0.2.1 put received files into a folder for the day, such as "2026-12-30". They stay there. */
    private val DAY = Regex("""\d{4}-\d{2}-\d{2}""")

    /** [name] without the folder of the day it is in. */
    fun withoutDay(name: String): String = if (DAY.matches(name.substringBefore('/', ""))) name.substringAfter('/') else name

    /** What the person reads as the place of [names]: with the day when they are all in the folder of one. */
    fun shownFolder(names: List<String>): String {
        val top = names.map { it.substringBefore('/') }.distinct().singleOrNull()
        return if (top != null && DAY.matches(top)) "$SHOWN_FOLDER/$top" else SHOWN_FOLDER
    }

    /** The one folder below Download/srsendd that holds all of [names], or "" for Download/srsendd itself. */
    fun folderOf(names: List<String>): String =
        names.map { it.substringBefore('/') }.distinct().singleOrNull()?.takeIf { File(downloads(), it).isDirectory }.orEmpty()

    /** A finished file now in Download: its name below Download/srsendd and, when known, its URI. */
    class Published(val name: String, val uri: Uri?, val bytes: Long = 0)

    /**
     * Puts each finished file into Download/srsendd and removes it from
     * staging: a move where [canMove], a copy through MediaStore otherwise,
     * when a move fails, or while [scanning] if there is room for a copy. A file
     * that cannot be published stays staged: "Try again" on the Done screen
     * takes it, nothing else does. [folders] are empty folders to make there too.
     */
    fun publish(context: Context, files: List<File> = pending(context), folders: List<String> = emptyList()): List<Published> {
        val root = staging(context)
        val out = ArrayList<Published>()
        val moved = ArrayList<Pair<String, File>>()
        val direct = canMove(context)
        for (file in files) {
            val folder = relativeFolder(root, file)
            if (direct && !(scanning(context) && free(root) > file.length())) {
                try {
                    val target = moveInto(file, File(downloads(), folder))
                    moved += (folder + target.name) to target
                    continue
                } catch (e: Exception) {
                    // Falls back to a copy below.
                    lastMoveError = e.javaClass.simpleName + ": " + e.message
                }
            }
            copyIn(context, file, folder)?.let { out += it }
        }
        out += scan(context, moved)
        // An empty folder was offered too. Where folders cannot be made directly it is left out.
        if (direct) folders.forEach { runCatching { File(downloads(), it).mkdirs() } }
        // Empty folders left behind in staging go too; the root stays.
        root.walkBottomUp().filter { it != root && it.isDirectory && it.list().isNullOrEmpty() }
            .forEach { it.delete() }
        return out
    }

    /** Tells MediaStore about moved files so other apps see them, and learns their URIs. */
    private fun scan(context: Context, moved: List<Pair<String, File>>): List<Published> {
        if (moved.isEmpty()) return emptyList()
        val uris = java.util.concurrent.ConcurrentHashMap<String, Uri>()
        val latch = java.util.concurrent.CountDownLatch(moved.size)
        android.media.MediaScannerConnection.scanFile(context, moved.map { it.second.path }.toTypedArray(), null) { path, uri ->
            if (uri != null) uris[path] = uri
            latch.countDown()
        }
        latch.await(15, java.util.concurrent.TimeUnit.SECONDS)
        return moved.map { (name, file) -> Published(name, uris[file.path], file.length()) }
    }

    private fun copyIn(context: Context, file: File, folder: String): Published? {
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime(file.name))
            put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/srsendd/" + folder)
            if (Build.VERSION.SDK_INT >= 29) put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return null
        val bytes = file.length()
        return try {
            resolver.openOutputStream(uri)!!.use { output -> file.inputStream().use { it.copyTo(output) } }
            resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
            file.delete()
            // MediaStore renames a name that is taken ("a (1).txt"): report the name it kept.
            val kept = resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)
                ?.use { c -> if (c.moveToFirst()) c.getString(0) else null } ?: file.name
            Published(folder + kept, uri, bytes)
        } catch (_: Exception) {
            resolver.delete(uri, null, null)
            null
        }
    }

    /** The URI of a file below Download/srsendd, if MediaStore knows it. */
    fun uriOf(context: Context, name: String): Uri? {
        val folder = name.substringBeforeLast('/', "")
        val file = name.substringAfterLast('/')
        val path = Environment.DIRECTORY_DOWNLOADS + "/srsendd/" + (if (folder.isEmpty()) "" else "$folder/")
        return try {
            context.contentResolver.query(
                MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                arrayOf(MediaStore.MediaColumns._ID),
                "${MediaStore.MediaColumns.RELATIVE_PATH} = ? AND ${MediaStore.MediaColumns.DISPLAY_NAME} = ?",
                arrayOf(path, file),
                null,
            )?.use { c ->
                if (c.moveToFirst()) android.content.ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, c.getLong(0)) else null
            }
        } catch (_: Exception) {
            null
        }
    }

    /**
     * [uri] as galleries and players expect it: a picture among the pictures, a
     * video among the videos. MediaStore uses one number for a file everywhere.
     * An app that reads only the number of a Download address may show another file.
     */
    fun mediaUri(uri: Uri, mime: String?): Uri {
        val id = uri.lastPathSegment?.toLongOrNull()
        if (id == null || uri.authority != MediaStore.AUTHORITY) return uri
        val collection = when (mime?.substringBefore('/')) {
            "image" -> MediaStore.Images.Media.EXTERNAL_CONTENT_URI
            "video" -> MediaStore.Video.Media.EXTERNAL_CONTENT_URI
            "audio" -> MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
            else -> return uri
        }
        return android.content.ContentUris.withAppendedId(collection, id)
    }

    /** Whether [name] (a file or a folder below Download/srsendd) is still there. */
    fun exists(context: Context, name: String): Boolean =
        File(downloads(), name).exists() || uriOf(context, name) != null

    fun mime(name: String): String {
        val ext = name.substringAfterLast('.', "").lowercase()
        return android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }
}
