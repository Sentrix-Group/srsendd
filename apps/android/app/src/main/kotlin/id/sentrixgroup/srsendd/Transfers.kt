package id.sentrixgroup.srsendd

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.util.UUID

/** What the user chose to send. */
private class Item(val path: String, val size: Long, val mtime: Long, val open: () -> Int)

/** The one transfer the app shows; the engine itself can run several. */
object Transfers {
    var current by mutableStateOf<Session?>(null)
        private set

    /** The link shown to the person: opens the web page for the same ticket. */
    fun link(ticket: String) = "https://srsendd.sentrixgroup.id/r/#$ticket"

    /** A ticket, from a bare ticket or from a link that carries one. */
    fun ticketIn(input: String): String? {
        val trimmed = input.trim()
        val raw = if (trimmed.contains('#')) trimmed.substringAfterLast('#') else trimmed
        val ticket = raw.trim()
        return if (ticket.startsWith("srs") && ticket.none { it.isWhitespace() }) ticket else null
    }

    fun sendText(text: String): Session? {
        if (text.isEmpty()) return null
        val session = Session(sending = true)
        start(session, emptyList(), text)
        return session
    }

    /** Files from a picker or a share. Only content:// is accepted. */
    fun sendUris(context: Context, uris: List<Uri>): Session? {
        val items = ArrayList<Item>()
        for (uri in uris) {
            if (uri.scheme != "content" || uri.authority == "${context.packageName}.files") continue
            items += fileItem(context, uri, null) ?: continue
        }
        if (items.isEmpty()) return null
        val session = Session(sending = true)
        start(session, items, null)
        return session
    }

    /** A folder picked with the tree picker. */
    fun sendTree(context: Context, tree: Uri): Session? {
        if (tree.scheme != "content" || tree.authority == "${context.packageName}.files") return null
        val root = DocumentFile.fromTreeUri(context, tree) ?: return null
        val items = ArrayList<Item>()
        walk(context, root, root.name ?: "folder", items)
        if (items.isEmpty()) return null
        val session = Session(sending = true)
        start(session, items, null)
        return session
    }

    private fun walk(context: Context, dir: DocumentFile, path: String, out: MutableList<Item>) {
        val children = dir.listFiles()
        if (children.isEmpty()) {
            out += Item(path, -1, 0) { -1 }
            return
        }
        for (child in children) {
            val name = child.name ?: continue
            if (child.isDirectory) {
                walk(context, child, "$path/$name", out)
            } else {
                out += fileItem(context, child.uri, "$path/$name") ?: continue
            }
        }
    }

    /** One file. A file of unknown size is copied to the cache first. */
    private fun fileItem(context: Context, uri: Uri, path: String?): Item? {
        var name: String? = null
        var size = -1L
        var mtime = 0L
        context.contentResolver.query(uri, null, null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                c.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { name = c.getString(it) }
                c.getColumnIndex(OpenableColumns.SIZE).takeIf { it >= 0 && !c.isNull(it) }?.let { size = c.getLong(it) }
                c.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)
                    .takeIf { it >= 0 && !c.isNull(it) }
                    ?.let { mtime = c.getLong(it) / 1000 }
            }
        }
        val shown = path ?: name ?: uri.lastPathSegment ?: "file"
        if (size < 0) {
            // A pipe or a provider that does not say: the sender must know the
            // size before it offers, so copy it here.
            val dir = File(context.cacheDir, "send/${UUID.randomUUID()}").apply { mkdirs() }
            val copy = File(dir, "f")
            try {
                context.contentResolver.openInputStream(uri)?.use { input ->
                    copy.outputStream().use { input.copyTo(it) }
                } ?: return null
            } catch (_: Exception) {
                return null
            }
            return Item(shown, copy.length(), mtime) {
                try {
                    ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
                } catch (_: Exception) {
                    -1
                }
            }
        }
        return Item(shown, size, mtime) {
            try {
                context.contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: -1
            } catch (_: Exception) {
                -1
            }
        }
    }

    private fun start(session: Session, items: List<Item>, text: String?) {
        val opener = object : Native.Opener {
            override fun open(index: Int): Int = items.getOrNull(index)?.open?.invoke() ?: -1
        }
        current = session
        session.handle = Native.startSend(
            session,
            opener,
            Array(items.size) { items[it].path },
            LongArray(items.size) { items[it].size },
            LongArray(items.size) { items[it].mtime },
            text,
        )
        if (session.handle == 0L) {
            session.message = "could not start"
            session.phase = Phase.Failed
        }
    }

    fun receive(context: Context, input: String): Session? {
        val ticket = ticketIn(input) ?: return null
        val session = Session(sending = false)
        current = session
        val out = File(context.getExternalFilesDir(android.os.Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, "srsendd")
        val data = File(context.filesDir, "resume")
        out.mkdirs()
        data.mkdirs()
        session.handle = Native.startReceive(session, ticket, out.path, data.path)
        if (session.handle == 0L) {
            session.message = "could not start"
            session.phase = Phase.Failed
        }
        return session
    }

    fun answer(accept: Boolean) {
        current?.let { Native.answer(it.handle, accept) }
    }

    fun stop() {
        current?.let { Native.stop(it.handle) }
    }

    fun clear() {
        current = null
    }
}
