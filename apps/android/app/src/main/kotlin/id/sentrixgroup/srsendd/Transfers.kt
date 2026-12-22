package id.sentrixgroup.srsendd

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors

/** One file the app will offer. [size] below zero marks an empty folder. */
class Item(val path: String, val size: Long, val mtime: Long, val opener: () -> Int)

/** What the person picked: a file, or a whole folder. */
class Pick(val label: String, val folder: Boolean, val items: List<Item>) {
    val bytes: Long get() = items.sumOf { it.size.coerceAtLeast(0) }
    val files: Int get() = items.count { it.size >= 0 }
}

/** The transfer the app shows, and what leads to it. The engine itself can run several. */
object Transfers {
    private val reader = Executors.newSingleThreadExecutor { Thread(it, "srsendd-picks") }
    private val main = Handler(Looper.getMainLooper())

    var current by mutableStateOf<Session?>(null)
        private set

    /** Picked and not yet offered: the "Cek dulu" screen. */
    var picks by mutableStateOf<List<Pick>>(emptyList())
        private set

    /** True while a folder is read. */
    var reading by mutableStateOf(false)
        private set

    /** Pasted or scanned text that was not a ticket, for the screen to say so. */
    var badLink by mutableStateOf(false)

    private var lastTicket: String? = null
    private var app: Context? = null

    /** Remembers the application context: a transfer can outlive the screen. */
    fun init(context: Context) {
        app = context.applicationContext
    }

    /** Dials the last ticket again: the core resumes what is already there. */
    fun retryReceive(context: Context): Boolean {
        val ticket = lastTicket ?: return false
        clear()
        return receive(context, ticket)
    }

    /** Publishes what a finished receive left, off the main thread. */
    private fun publishAsync(session: Session) {
        val context = app ?: return
        session.publishing = true
        reader.execute {
            val uris = try {
                Storage.publish(context)
            } catch (_: Exception) {
                emptyList()
            }
            main.post {
                session.published = uris
                session.publishing = false
            }
        }
    }

    /** What the last send was made of, so "Kirim lagi" can offer it again. */
    private var last: Pair<List<Pick>, String?>? = null

    /** The link shown to the person: opens the web page for the same ticket. */
    fun link(ticket: String) = "https://srsendd.sentrixgroup.id/r/#$ticket"

    /** A ticket, from a bare ticket or from a link that carries one. */
    fun ticketIn(input: String): String? {
        val trimmed = input.trim()
        val raw = if (trimmed.contains('#')) trimmed.substringAfterLast('#') else trimmed
        val ticket = raw.trim()
        return if (ticket.startsWith("srs") && ticket.none { it.isWhitespace() }) ticket else null
    }

    /** Whether this URI may be read for sending: content:// from another app only. */
    fun allowed(context: Context, uri: Uri): Boolean =
        uri.scheme == "content" && uri.authority?.let { !ownAuthority(context, it) } == true

    private fun ownAuthority(context: Context, authority: String): Boolean =
        authority == context.packageName || authority.startsWith("${context.packageName}.")

    // ---- Collecting ------------------------------------------------------

    /** Files from a picker or a share; read off the main thread. [thenSend] offers them at once. */
    fun addUris(context: Context, uris: List<Uri>, thenSend: Boolean = false) {
        val ok = uris.filter { allowed(context, it) }
        if (ok.isEmpty()) return
        reading = true
        reader.execute {
            val added = ok.mapNotNull { uri -> fileItem(context, uri, null)?.let { Pick(it.path, false, listOf(it)) } }
            main.post {
                reading = false
                if (added.isNotEmpty()) picks = picks + added
                if (thenSend && added.isNotEmpty()) sendPicks()
            }
        }
    }

    /** A folder picked with the tree picker; read off the main thread. */
    fun addTree(context: Context, tree: Uri, thenSend: Boolean = false) {
        if (!allowed(context, tree)) return
        reading = true
        reader.execute {
            val root = DocumentFile.fromTreeUri(context, tree)
            val items = ArrayList<Item>()
            if (root != null) walk(context, root, root.name ?: "folder", items)
            val pick = if (items.isEmpty()) null else Pick(root?.name ?: "folder", true, items)
            main.post {
                reading = false
                if (pick != null) picks = picks + pick
                if (thenSend && pick != null) sendPicks()
            }
        }
    }

    fun remove(index: Int) {
        picks = picks.filterIndexed { i, _ -> i != index }
    }

    fun clearPicks() {
        picks = emptyList()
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
        try {
            context.contentResolver.query(uri, null, null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    c.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { name = c.getString(it) }
                    c.getColumnIndex(OpenableColumns.SIZE).takeIf { it >= 0 && !c.isNull(it) }
                        ?.let { size = c.getLong(it) }
                    c.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)
                        .takeIf { it >= 0 && !c.isNull(it) }
                        ?.let { mtime = c.getLong(it) / 1000 }
                }
            }
        } catch (_: Exception) {
            return null
        }
        val shown = path ?: name ?: uri.lastPathSegment ?: "file"
        if (size < 0) {
            // A pipe or a provider that does not say: the sender must know the
            // size before it offers, so copy it here.
            val dir = File(context.cacheDir, "send/${UUID.randomUUID()}").apply { mkdirs() }
            val copy = File(dir, "f")
            if (Storage.free(context.cacheDir) < 64L shl 20) return null
            try {
                context.contentResolver.openInputStream(uri)?.use { input ->
                    copy.outputStream().use { input.copyTo(it) }
                } ?: return null
            } catch (_: Exception) {
                copy.delete()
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

    // ---- Sending ---------------------------------------------------------

    /** Offers what was picked. */
    fun sendPicks() {
        val list = picks
        if (list.isEmpty()) return
        last = list to null
        start(Session(sending = true), list, null)
        picks = emptyList()
    }

    fun sendText(text: String): Session? {
        if (text.isEmpty()) return null
        val session = Session(sending = true)
        last = emptyList<Pick>() to text
        start(session, emptyList(), text)
        return session
    }

    /** "Kirim lagi": the same offer again, with a new ticket. */
    fun sendAgain() {
        val (list, text) = last ?: return
        clear()
        if (text != null) sendText(text) else {
            picks = list
            sendPicks()
        }
    }

    private fun start(session: Session, list: List<Pick>, text: String?) {
        val items = list.flatMap { it.items }
        val opener = object : Native.Opener {
            override fun open(index: Int): Int = items.getOrNull(index)?.opener?.invoke() ?: -1
        }
        current = session
        app?.let { TransferService.start(it) }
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
            session.failure = Native.FAILURE
            session.phase = Phase.Failed
        }
    }

    // ---- Receiving -------------------------------------------------------

    /** Dials the sender. Returns false when the text is not a ticket. */
    fun receive(context: Context, input: String): Boolean {
        val ticket = ticketIn(input)
        if (ticket == null) {
            badLink = true
            return false
        }
        badLink = false
        lastTicket = ticket
        app = context.applicationContext
        val session = Session(sending = false)
        session.onDone = { publishAsync(session) }
        current = session
        session.handle = Native.startReceive(
            session,
            ticket,
            Storage.staging(context).path,
            Storage.data(context).path,
        )
        if (session.handle == 0L) {
            session.message = "could not start"
            session.failure = Native.FAILURE
            session.phase = Phase.Failed
        }
        return true
    }

    /** Answers the offer. Declines instead when the phone has no room for it. */
    fun answer(context: Context, accept: Boolean) {
        val session = current ?: return
        if (accept) {
            val need = session.offer?.bytes ?: 0
            val free = Storage.free(Storage.staging(context))
            if (Storage.needed(need) > free) {
                session.declinedHere = true
                session.neededBytes = Storage.needed(need)
                session.freeBytes = free
                Native.answer(session.handle, false)
                return
            }
        } else {
            session.declinedHere = true
        }
        if (accept) {
            app = context.applicationContext
            TransferService.start(context.applicationContext)
        }
        Native.answer(session.handle, accept)
    }

    fun stop() {
        current?.let { Native.stop(it.handle) }
    }

    fun clear() {
        current?.let { Native.stop(it.handle) }
        current = null
    }
}
