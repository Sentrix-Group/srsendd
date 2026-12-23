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
class Item(val path: String, val size: Long, val mtime: Long, val temp: File? = null, val opener: () -> Int)

/** What the person picked: a file, or a whole folder. */
class Pick(val label: String, val folder: Boolean, val items: List<Item>) {
    val bytes: Long get() = items.sumOf { it.size.coerceAtLeast(0) }
    val files: Int get() = items.count { it.size >= 0 }
}

/** What the transfers call into: the library in the app, a fake in the unit tests. */
interface Engine {
    fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long

    fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long

    fun answer(handle: Long, accept: Boolean)

    fun stop(handle: Long)
}

object NativeEngine : Engine {
    override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?) =
        Native.startSend(listener, opener, paths, sizes, mtimes, text)

    override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String) =
        Native.startReceive(listener, ticket, out, data)

    override fun answer(handle: Long, accept: Boolean) = Native.answer(handle, accept)

    override fun stop(handle: Long) = Native.stop(handle)
}

/** Files that could not be read when something was collected, and what was readable. */
class Unreadable(val names: List<String>, val readable: List<Pick>, val thenSend: Boolean)

/** The transfer the app shows, and what leads to it. The engine itself can run several. */
object Transfers {
    private val reader = Executors.newSingleThreadExecutor { Thread(it, "srsendd-picks") }
    private val main = Handler(Looper.getMainLooper())

    internal var engine: Engine = NativeEngine
    internal var onMain: (() -> Unit) -> Unit = { main.post(it) }
    internal var onWorker: (() -> Unit) -> Unit = { reader.execute(it) }

    /** Where copies of files of unknown size are kept; set at start. */
    internal var sendRoot: File? = null

    /** Something was shared or started while a transfer was running: the screen says so once. */
    var busy by mutableStateOf(false)

    /** Set when files could not be read; the screen asks what to do. */
    var unreadable by mutableStateOf<Unreadable?>(null)
        private set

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
        sendRoot = File(context.cacheDir, "send")
    }

    /** Deletes copies in [sendRoot] that nothing holds any more. */
    internal fun sweep() {}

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
        onWorker {
            val uris = try {
                Storage.publish(context)
            } catch (_: Exception) {
                emptyList()
            }
            onMain {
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
        onWorker {
            val added = ArrayList<Pick>()
            val bad = ArrayList<String>()
            for (uri in ok) when (val r = fileItem(context, uri, null)) {
                is Read.Ok -> added += Pick(r.item.path, false, listOf(r.item))
                is Read.Bad -> bad += r.name
            }
            onMain { collected(added, bad, thenSend) }
        }
    }

    /** A folder picked with the tree picker; read off the main thread. */
    fun addTree(context: Context, tree: Uri, thenSend: Boolean = false) {
        if (!allowed(context, tree)) return
        reading = true
        onWorker {
            val root = DocumentFile.fromTreeUri(context, tree)
            val items = ArrayList<Item>()
            val bad = ArrayList<String>()
            if (root != null) walk(context, root, root.name ?: "folder", items, bad)
            val pick = if (items.isEmpty()) null else Pick(root?.name ?: "folder", true, items)
            onMain { collected(listOfNotNull(pick), bad, thenSend) }
        }
    }

    /** What reading produced, back on the main thread. */
    internal fun collected(added: List<Pick>, bad: List<String>, thenSend: Boolean) {
        reading = false
        if (added.isNotEmpty()) picks = picks + added
        if (thenSend && added.isNotEmpty()) sendPicks()
    }

    /** The person chose to go on with what could be read. */
    fun continueUnreadable() {}

    /** The person chose to drop the whole batch. */
    fun dismissUnreadable() {}

    fun remove(index: Int) {
        picks = picks.filterIndexed { i, _ -> i != index }
    }

    fun clearPicks() {
        picks = emptyList()
    }

    private fun walk(context: Context, dir: DocumentFile, path: String, out: MutableList<Item>, bad: MutableList<String>) {
        val children = dir.listFiles()
        if (children.isEmpty()) {
            out += Item(path, -1, 0, null) { -1 }
            return
        }
        for (child in children) {
            val name = child.name ?: continue
            if (child.isDirectory) {
                walk(context, child, "$path/$name", out, bad)
            } else {
                when (val r = fileItem(context, child.uri, "$path/$name")) {
                    is Read.Ok -> out += r.item
                    is Read.Bad -> bad += r.name
                }
            }
        }
    }

    private sealed interface Read {
        class Ok(val item: Item) : Read

        class Bad(val name: String) : Read
    }

    /** One file. A file of unknown size is copied to the cache first. */
    private fun fileItem(context: Context, uri: Uri, path: String?): Read {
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
            return Read.Bad(path ?: uri.lastPathSegment ?: "file")
        }
        val shown = path ?: name ?: uri.lastPathSegment ?: "file"
        if (size < 0) {
            // A pipe or a provider that does not say: the sender must know the
            // size before it offers, so copy it here.
            val dir = File(context.cacheDir, "send/${UUID.randomUUID()}").apply { mkdirs() }
            val copy = File(dir, "f")
            if (Storage.free(context.cacheDir) < 64L shl 20) return Read.Bad(shown)
            try {
                context.contentResolver.openInputStream(uri)?.use { input ->
                    copy.outputStream().use { input.copyTo(it) }
                } ?: return Read.Bad(shown)
            } catch (_: Exception) {
                copy.delete()
                return Read.Bad(shown)
            }
            return Read.Ok(Item(shown, copy.length(), mtime, dir) {
                try {
                    ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
                } catch (_: Exception) {
                    -1
                }
            })
        }
        return Read.Ok(Item(shown, size, mtime) {
            try {
                context.contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: -1
            } catch (_: Exception) {
                -1
            }
        })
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
        session.handle = engine.startSend(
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
        app = context.applicationContext
        beginReceive(ticket, Storage.staging(context).path, Storage.data(context).path)
        return true
    }

    internal fun beginReceive(ticket: String, out: String, data: String) {
        lastTicket = ticket
        val session = Session(sending = false)
        session.onDone = { publishAsync(session) }
        current = session
        session.handle = engine.startReceive(session, ticket, out, data)
        if (session.handle == 0L) {
            session.message = "could not start"
            session.failure = Native.FAILURE
            session.phase = Phase.Failed
        }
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
                engine.answer(session.handle, false)
                return
            }
        } else {
            session.declinedHere = true
        }
        if (accept) {
            app = context.applicationContext
            TransferService.start(context.applicationContext)
        }
        engine.answer(session.handle, accept)
    }

    fun stop() {
        current?.let { engine.stop(it.handle) }
    }

    fun clear() {
        current?.let { engine.stop(it.handle) }
        current = null
    }
}
