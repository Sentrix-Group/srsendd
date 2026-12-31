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
import java.util.concurrent.atomic.AtomicBoolean

/**
 * One file the app will offer. [size] below zero marks an empty folder.
 * [uri] and [mime] are what the picker gave: the check screen shows a small
 * picture from them and opens the file with them. A file that was copied to
 * [temp] keeps the address it was picked at; the copy itself is shown to no other app.
 */
class Item(
    val path: String,
    val size: Long,
    val mtime: Long,
    val temp: File? = null,
    val uri: Uri? = null,
    val mime: String? = null,
    val opener: () -> Int,
) {
    fun at(path: String) = Item(path, size, mtime, temp, uri, mime, opener)
}

/** What the person picked: a file, or a whole folder. */
class Pick(val label: String, val folder: Boolean, val items: List<Item>) {
    val bytes: Long get() = items.sumOf { it.size.coerceAtLeast(0) }
    val files: Int get() = items.count { it.size >= 0 }

    /** The name everything in it is sent under. */
    private val top: String get() = items.firstOrNull()?.path?.substringBefore('/') ?: label

    private fun named(name: String) = if (name == top) this else Pick(name, folder, items.map { it.at(name + it.path.removePrefix(top)) })

    /** Whether [other] is the same file or folder, picked again. */
    private fun sameAs(other: Pick): Boolean {
        fun sources(p: Pick) = p.items.map { it.uri to it.path.removePrefix(p.top) }
        return folder == other.folder && items.any { it.uri != null } && sources(this) == sources(other)
    }

    companion object {
        /**
         * [added] after [have], with no name used twice: the receiver refuses
         * such an offer. What is there already is read anew and keeps its
         * place; another file with a taken name gets a new name.
         */
        fun join(have: List<Pick>, added: List<Pick>): List<Pick> {
            // The receiver compares names in this form.
            fun key(name: String) = java.text.Normalizer.normalize(name, java.text.Normalizer.Form.NFC)
            val out = have.toMutableList()
            for (pick in added) {
                val again = out.indexOfFirst { it.sameAs(pick) }
                if (again >= 0) {
                    out[again] = pick.named(out[again].top)
                    continue
                }
                val taken = out.map { key(it.top) }.toSet()
                val free = { name: String -> key(name) !in taken }
                out += pick.named(
                    when {
                        free(pick.top) -> pick.top
                        pick.folder -> generateSequence(1) { it + 1 }.map { "${pick.top} ($it)" }.first(free)
                        else -> Storage.uniqueName(pick.top) { !free(it) }
                    },
                )
            }
            return out
        }
    }
}

/** What the transfers call into: the library in the app, a fake in the unit tests. */
interface Engine {
    fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long

    fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long

    fun answer(handle: Long, accept: Boolean)

    fun stop(handle: Long)

    fun release(handle: Long)

    /** A sender sends nothing while it is held. */
    fun hold(handle: Long, held: Boolean) {}

    // Nearby, see Native. 0: it could not start.
    fun nearVisible(listener: Native.Listener, known: Array<ByteArray>): Long = 0

    fun nearFind(listener: Native.Listener, known: Array<ByteArray>): Long = 0

    fun nearAsk(handle: Long, id: String) {}

    fun nearAnswer(handle: Long, ticket: String?) {}

    fun nearStop(handle: Long) {}
}

object NativeEngine : Engine {
    override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?) =
        Native.startSend(listener, opener, paths, sizes, mtimes, text)

    override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String) =
        Native.startReceive(listener, ticket, out, data)

    override fun answer(handle: Long, accept: Boolean) = Native.answer(handle, accept)

    override fun stop(handle: Long) = Native.stop(handle)

    override fun release(handle: Long) = Native.release(handle)

    override fun hold(handle: Long, held: Boolean) = Native.hold(handle, held)

    override fun nearVisible(listener: Native.Listener, known: Array<ByteArray>) = Native.nearVisible(listener, known)

    override fun nearFind(listener: Native.Listener, known: Array<ByteArray>) = Native.nearFind(listener, known)

    override fun nearAsk(handle: Long, id: String) = Native.nearAsk(handle, id)

    override fun nearAnswer(handle: Long, ticket: String?) = Native.nearAnswer(handle, ticket)

    override fun nearStop(handle: Long) = Native.nearStop(handle)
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

    /** The room left where copies and received files are kept; a test says its own. */
    internal var free: (File) -> Long = Storage::free

    /** Where copies of files of unknown size are kept; set at start. */
    internal var sendRoot: File? = null

    /** Where shots from the camera are kept, a folder each. */
    internal var shotRoot: File? = null

    /** The folder the camera app is writing into right now. */
    internal var pendingShot: File? = null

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

    /** Set while the person is asked whether the transfer may use mobile data: the bytes still to move. */
    var mobileQuestion by mutableStateOf<Long?>(null)
        private set

    private var lastTicket: String? = null
    private var app: Context? = null

    /** Where a receive is continued; from the application context unless a test says otherwise. */
    internal var receivePaths: () -> Pair<String, String>? = {
        app?.let { Storage.staging(it).path to Storage.data(it).path }
    }

    /** Remembers the application context: a transfer can outlive the screen. */
    fun init(context: Context) {
        app = context.applicationContext
        Awake.init(context)
        val root = File(context.cacheDir, "send")
        sendRoot = root
        shotRoot = Shots.root(context)
        // Nothing holds a copy when the app has just started: clear what a killed run left.
        onWorker { root.deleteRecursively() }
    }

    /** The files of the offer on its way, so their copies are kept. */
    private var currentItems: List<Item> = emptyList()

    /**
     * Deletes copies in [sendRoot] and shots in [shotRoot] that nothing holds any
     * more. Never while files are being read, and never the shot being taken.
     */
    internal fun sweep() {
        if (reading) return
        val held = HashSet<File>()
        fun add(items: List<Item>) = items.forEach { item -> item.temp?.let { held += it } }
        picks.forEach { add(it.items) }
        unreadable?.readable?.forEach { add(it.items) }
        last?.first?.forEach { add(it.items) }
        add(currentItems)
        pendingShot?.let { held += it }
        for (root in listOfNotNull(sendRoot, shotRoot)) {
            root.listFiles()?.forEach { if (it !in held) it.deleteRecursively() }
        }
    }

    /**
     * The screen starts. [pending] is the folder of a shot the camera app may
     * still be writing, when the screen comes back after the app was closed
     * under it; every other shot that nothing holds was left by a run that was
     * killed, and goes.
     */
    fun shotsAtStart(pending: File?) {
        pendingShot = pending
        sweep()
    }

    /** The camera app is about to write [file]: its folder is kept until [shotDone]. */
    fun shotStarted(file: File) {
        pendingShot = file.parentFile
    }

    /**
     * The camera app came back. A shot that is there joins the picks, with its
     * folder as the copy to delete later; without one nothing is added and the
     * folder goes now. [uri] is the address of [file] for its picture and for
     * opening it. Returns whether a pick was added.
     */
    fun shotDone(file: File?, taken: Boolean, video: Boolean, uri: Uri?): Boolean {
        pendingShot = null
        val dir = file?.parentFile
        if (file == null || dir == null || dir.parentFile != shotRoot) return false
        if (!taken || file.length() <= 0) {
            dir.deleteRecursively()
            return false
        }
        val name = freeName(file.name)
        val item = Item(name, file.length(), file.lastModified() / 1000, dir, uri, if (video) "video/mp4" else "image/jpeg") {
            try {
                ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
            } catch (_: Exception) {
                -1
            }
        }
        picks = picks + Pick(name, false, listOf(item))
        return true
    }

    /** Set while an app of several parts is put into one file: the screen says so, and Back stops it. */
    var preparing by mutableStateOf(false)
        private set
    private var stopPreparing = AtomicBoolean(false)

    /** Stops the file that is being made for an app; the worker deletes what it wrote. */
    fun stopPreparing() {
        if (preparing) stopPreparing.set(true)
    }

    /**
     * An installed app joins the list as its APK, read straight from where the
     * system keeps it. One of several parts becomes one file first, a copy in
     * [sendRoot] that the sweep deletes.
     */
    fun addApp(app: InstalledApp) {
        if (app.splits.isNotEmpty()) {
            val root = sendRoot ?: return
            if (preparing) return
            val stop = AtomicBoolean(false)
            stopPreparing = stop
            preparing = true
            reading = true
            onWorker {
                val dir = File(root, UUID.randomUUID().toString())
                val set = File(dir, "f")
                val made = free(root.parentFile ?: root) - (64L shl 20) >= app.size && try {
                    dir.mkdirs()
                    ApkSet.write(set, File(app.path), app.splits.map(::File)) { stop.get() }
                    true
                } catch (_: Exception) {
                    false
                }
                if (!made || stop.get()) dir.deleteRecursively()
                onMain {
                    preparing = false
                    val name = freeName(Apps.fileName(app.label, app.version, parts = true))
                    val item = Item(name, set.length(), System.currentTimeMillis() / 1000, dir, mime = "application/octet-stream") {
                        try {
                            ParcelFileDescriptor.open(set, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
                        } catch (_: Exception) {
                            -1
                        }
                    }
                    when {
                        stop.get() -> collected(emptyList(), emptyList(), false)
                        made -> collected(listOf(Pick(name, false, listOf(item))), emptyList(), false)
                        else -> collected(emptyList(), listOf(name), false)
                    }
                }
            }
            return
        }
        val file = File(app.path)
        val name = freeName(Apps.fileName(app.label, app.version))
        val item = Item(name, file.length(), file.lastModified() / 1000, mime = "application/vnd.android.package-archive") {
            try {
                ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
            } catch (_: Exception) {
                -1
            }
        }
        picks = picks + Pick(name, false, listOf(item))
    }

    /** Two shots in one second have one name: the later one gets a number. */
    private fun freeName(name: String): String {
        val taken = picks.map { it.label }.toSet()
        if (name !in taken) return name
        val base = name.substringBeforeLast('.')
        val end = name.substringAfterLast('.', "")
        var n = 2
        while (true) {
            val next = if (end.isEmpty()) "$base-$n" else "$base-$n.$end"
            if (next !in taken) return next
            n++
        }
    }

    private fun active(s: Session) = s.phase != Phase.Done && s.phase != Phase.Failed

    /** Dials the last ticket again: the core resumes what is already there. */
    fun retryReceive(context: Context): Boolean {
        app = context.applicationContext
        return retry(Storage.staging(context).path, Storage.data(context).path)
    }

    /** The ticket stays in memory only, never in the history or on disk, and is forgotten when the screen closes. */
    internal fun retry(out: String, data: String): Boolean {
        val ticket = lastTicket ?: return false
        // The same ticket, so it is still from the same device.
        val from = current?.trusted
        clear()
        val began = beginReceive(ticket, out, data)
        if (began) current?.trusted = from
        // Continued by hand on mobile data: that is a yes.
        if (began) current?.mobileAllowed = Link.cellular
        return began
    }

    // ---- Mobile data (issue #109) ----------------------------------------

    /**
     * Stops the transfer and asks when the phone fell to mobile data, and goes
     * on without asking when Wi-Fi is back. Called when the default network
     * changes and when a transfer is accepted.
     */
    internal fun mobileDataCheck() {
        val s = current ?: return
        if (MobileData.mustAsk(Link.cellular, s.mobileAllowed, s.sending, s.accepted, active(s))) {
            if (s.waitingWifi) return
            s.waitingWifi = true
            s.goOnAllowed = null
            // A sender is held and its transfer stays; a receiver stops the way the Stop
            // button does: the sender waits for it and what was verified is kept.
            if (s.sending) engine.hold(s.handle, true) else engine.stop(s.handle)
            mobileQuestion = MobileData.left(s.total, s.done, s.offer?.bytes ?: 0)
        } else if (s.waitingWifi && !Link.cellular) {
            goOn(allow = false)
        }
    }

    /** The person said yes: this transfer may use mobile data from now on. */
    fun continueOnMobile() = goOn(allow = true)

    /** The person said no. A sender cancels; a receiver stays stopped and can be continued by hand. */
    fun stopOnMobile() {
        val s = current ?: return
        mobileQuestion = null
        if (!s.waitingWifi) return
        s.waitingWifi = false
        if (s.sending) engine.stop(s.handle)
    }

    private fun goOn(allow: Boolean) {
        val s = current ?: return
        mobileQuestion = null
        if (!s.waitingWifi) return
        s.waitingWifi = false
        if (s.sending) {
            if (allow) s.mobileAllowed = true
            engine.hold(s.handle, false)
            return
        }
        // The engine is still stopping: this goes on when it has.
        if (active(s)) s.goOnAllowed = allow else continueReceive(s, allow)
    }

    private fun continueReceive(s: Session, allow: Boolean) {
        // The sender waited only so long: after that there is nothing to continue.
        if (!s.continuable()) return
        val (out, data) = receivePaths() ?: return
        if (retry(out, data) && allow) current?.mobileAllowed = true
    }

    /** Writes the end of [s] to the history (which skips it when the history is off). */
    private fun remember(s: Session, published: List<String> = emptyList(), list: List<Listed> = emptyList()): Long? =
        History.entryFor(s, History.outcomeOf(s), published, list)?.let {
            History.add(it)
            it.id
        }

    /** What was put into Download, and how many files could not be. */
    internal class Placed(val files: List<Storage.Published>, val left: Int)

    /** Puts what arrived into Download; a test gives its own. */
    internal var place: () -> Placed? = {
        app?.let { context ->
            val files = try {
                Storage.publish(context)
            } catch (_: Exception) {
                emptyList()
            }
            Placed(files, Storage.pending(context).size)
        }
    }

    /** Publishes what a finished receive left, off the main thread; the transfer is done after that. */
    private fun publishAsync(session: Session) {
        onWorker {
            val result = place()
            onMain {
                keep(session, result)
                session.placed()
                remembered = remember(session, session.publishedNames, session.publishedList)
            }
        }
    }

    /** The entry of the last receive in the history. */
    private var remembered: Long? = null

    /** "Try again" on the Done screen: once more for the files that could not be put into Download. */
    fun placeAgain() {
        val session = current ?: return
        if (session.publishing || session.unplaced == 0) return
        session.publishing = true
        onWorker {
            val result = place()
            onMain {
                keep(session, result)
                session.publishing = false
                // The entry names all files, also those that came late.
                remembered?.let { History.delete(it) }
                remembered = remember(session, session.publishedNames, session.publishedList)
            }
        }
    }

    private fun keep(session: Session, result: Placed?) {
        val files = result?.files.orEmpty()
        session.publishedNames += files.map { it.name }
        session.publishedList += files.map { Listed(it.name, it.bytes) }
        session.published += files.mapNotNull { it.uri }
        session.unplaced = result?.left ?: 0
    }

    /** What the last send was made of, so "Kirim lagi" can offer it again. */
    private var last: Pair<List<Pick>, String?>? = null

    /** The link shown to the person: opens the web page for the same ticket. */
    fun link(ticket: String) = "https://srsendd.com/r/#$ticket"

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
        if (bad.isNotEmpty()) {
            // Nothing is added or offered until the person has seen which files are left out.
            unreadable = Unreadable(bad, added, thenSend)
        } else {
            take(added, thenSend)
        }
        sweep()
    }

    /** A share goes out on its own; a pick joins the list on the check screen. */
    private fun take(added: List<Pick>, thenSend: Boolean) {
        if (added.isEmpty()) return
        if (thenSend) offer(Pick.join(emptyList(), added)) else picks = Pick.join(picks, added)
    }

    /** The person chose to go on with what could be read. */
    fun continueUnreadable() {
        val u = unreadable ?: return
        unreadable = null
        take(u.readable, u.thenSend)
        sweep()
    }

    /** The person chose to drop the whole batch. */
    fun dismissUnreadable() {
        unreadable = null
        sweep()
    }

    fun remove(index: Int) {
        picks = picks.filterIndexed { i, _ -> i != index }
        sweep()
    }

    fun clearPicks() {
        stopPreparing()
        picks = emptyList()
        sweep()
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
        // The size column of a media provider can lag behind a file that was just written, and the
        // sender fails a file whose length differs from the offer. The descriptor knows the real one.
        try {
            context.contentResolver.openFileDescriptor(uri, "r")?.use { fd ->
                if (fd.statSize >= 0) size = fd.statSize
            }
        } catch (_: Exception) {
            // Keep what the column said; the open for sending reports a real problem.
        }
        val shown = path ?: name ?: uri.lastPathSegment ?: "file"
        val mime = try {
            context.contentResolver.getType(uri)
        } catch (_: Exception) {
            null
        }
        if (size < 0) {
            // A pipe or a provider that does not say: the sender must know the
            // size before it offers, so copy it here.
            val dir = File(context.cacheDir, "send/${UUID.randomUUID()}").apply { mkdirs() }
            val copy = File(dir, "f")
            if (Storage.free(context.cacheDir) < 64L shl 20) {
                dir.deleteRecursively()
                return Read.Bad(shown)
            }
            try {
                val stream = context.contentResolver.openInputStream(uri)
                if (stream == null) {
                    dir.deleteRecursively()
                    return Read.Bad(shown)
                }
                stream.use { input -> copy.outputStream().use { input.copyTo(it) } }
            } catch (_: Exception) {
                dir.deleteRecursively()
                return Read.Bad(shown)
            }
            return Read.Ok(Item(shown, copy.length(), mtime, dir, uri, mime) {
                try {
                    ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
                } catch (_: Exception) {
                    -1
                }
            })
        }
        return Read.Ok(Item(shown, size, mtime, null, uri, mime) {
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
        if (offer(list)) picks = emptyList()
    }

    /** Offers exactly [list], whatever else is picked. False when a transfer is running. */
    private fun offer(list: List<Pick>): Boolean {
        val ok = start(Session(sending = true), list, null)
        if (ok) last = list to null
        sweep()
        return ok
    }

    fun sendText(text: String): Session? {
        if (text.isEmpty()) return null
        val session = Session(sending = true)
        if (!start(session, emptyList(), text)) return null
        last = emptyList<Pick>() to text
        return session
    }

    /** "Kirim lagi": the same offer again, with a new ticket. */
    fun sendAgain() {
        val (list, text) = last ?: return
        drop()
        if (text != null) sendText(text) else offer(list)
    }

    /** The sound or the notification of [session], unless the person already closed it. */
    private fun cue(session: Session) {
        if (current === session) Alerts.changed(session)
    }

    /** Starts [session]; refuses, and says so, while another transfer is running. */
    private fun start(session: Session, list: List<Pick>, text: String?): Boolean {
        val old = current
        if (old != null && active(old)) {
            busy = true
            return false
        }
        busy = false
        old?.let { engine.stop(it.handle) }
        val items = list.flatMap { it.items }
        val opener = object : Native.Opener {
            override fun open(index: Int): Int = items.getOrNull(index)?.opener?.invoke() ?: -1
        }
        currentItems = items
        val sent = items.filter { it.size >= 0 }.map { Listed(it.path, it.size) }
        session.onEnded = { remember(it, list = sent) }
        session.onCue = { cue(it) }
        // Started on mobile data: the person chose that, and is not asked.
        session.mobileAllowed = Link.cellular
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
        return true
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
        return beginReceive(ticket, Storage.staging(context).path, Storage.data(context).path)
    }

    internal fun beginReceive(ticket: String, out: String, data: String): Boolean {
        val old = current
        if (old != null && active(old)) {
            busy = true
            return false
        }
        busy = false
        old?.let { engine.stop(it.handle) }
        lastTicket = ticket
        val session = Session(sending = false)
        session.onDone = { publishAsync(session) }
        session.onAccepted = { mobileDataCheck() }
        // A receive that went well is written after its files are in place, with where they are.
        session.onEnded = { if (it.phase != Phase.Done) remember(it) }
        session.onCue = {
            if (!acceptTrusted(it)) cue(it)
            val allow = it.goOnAllowed
            if (allow != null && it === current && it.phase == Phase.Failed) continueReceive(it, allow)
        }
        current = session
        session.handle = engine.startReceive(session, ticket, out, data)
        if (session.handle == 0L) {
            session.message = "could not start"
            session.failure = Native.FAILURE
            session.phase = Phase.Failed
        }
        return true
    }

    /**
     * Accepts the offer of a trusted device without asking, if its switch is
     * on. The list is looked at now: the device may have been removed since.
     * The checks of [answer] are the same as for a tap.
     */
    private fun acceptTrusted(session: Session): Boolean {
        if (session.phase != Phase.Offered || session !== current) return false
        if (Trusted.get(session.trusted)?.autoAccept != true) return false
        val context = app ?: return false
        session.autoAccepted = true
        answer(context, true)
        return true
    }

    /** Answers the offer. Declines instead when the phone has no room for it. */
    fun answer(context: Context, accept: Boolean) {
        val session = current ?: return
        if (accept) {
            val need = session.offer?.bytes ?: 0
            val free = this.free(Storage.staging(context))
            val room = Storage.neededFor(need, Storage.canMove(context))
            if (room > free) {
                session.declinedHere = true
                session.neededBytes = room
                session.freeBytes = free
                engine.answer(session.handle, false)
                return
            }
        } else {
            session.declinedHere = true
        }
        if (accept) {
            app = context.applicationContext
            // Accepted on mobile data: the person chose that, and is not asked.
            session.mobileAllowed = Link.cellular
            TransferService.start(context.applicationContext)
        }
        engine.answer(session.handle, accept)
    }

    fun stop() {
        current?.goOnAllowed = null
        current?.let { engine.stop(it.handle) }
    }

    /** Frees the transfer for another device: the one that holds it is let go at once. */
    fun release() {
        current?.takeIf { it.sending }?.let { engine.release(it.handle) }
    }

    /** Ends the screen of a transfer and forgets what "Kirim lagi" would send. */
    fun clear() {
        lastTicket = null
        drop()
        last = null
        sweep()
    }

    /** Stops and forgets the session but keeps what "Kirim lagi" needs. */
    private fun drop() {
        mobileQuestion = null
        Trusted.offer = null
        Awake.release()
        current?.let { engine.stop(it.handle) }
        current = null
        currentItems = emptyList()
    }
}
