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

    /**
     * The same pick under names the engine takes, see [SendName]. Two names
     * in one folder that become the same are told apart with a number.
     */
    private fun fitted(): Pick {
        if (!folder) {
            val items = items.map { it.at(SendName.clean(it.path)) }
            val name = items.firstOrNull()?.path ?: SendName.clean(label)
            return if (name == label && items.map { it.path } == this.items.map { it.path }) this else Pick(name, false, items)
        }
        // A folder as it is named here, and the path it is sent under.
        val folders = HashMap<String, String>()
        val taken = HashSet<String>()
        fun fit(path: String, isFolder: Boolean): String {
            if (isFolder) folders[path]?.let { return it }
            val slash = path.lastIndexOf('/')
            val parent = if (slash < 0) "" else fit(path.substring(0, slash), true) + "/"
            val sent = parent + Storage.uniqueName(SendName.clean(path.substring(slash + 1))) { parent + it in taken }
            taken += sent
            if (isFolder) folders[path] = sent
            return sent
        }
        val moved = items.map { it.at(fit(it.path, it.size < 0)) }
        val name = moved.firstOrNull()?.path?.substringBefore('/') ?: SendName.clean(label)
        return if (name == label && moved.map { it.path } == items.map { it.path }) this else Pick(name, true, moved)
    }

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
            for (raw in added) {
                val pick = raw.fitted()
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

/**
 * The transfer the app shows, and what leads to it. A send to several devices
 * nearby is a transfer for each of them, with a ticket of its own, from the
 * same picked content.
 */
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

    /** A send has one for each receiver, also those that ended. A receive is alone. */
    var sessions by mutableStateOf<List<Session>>(emptyList())
        private set

    /** The only transfer, or the first of a send to several receivers. */
    val current: Session? get() = sessions.firstOrNull()

    /** The page where the next receiver is chosen is open. */
    var adding by mutableStateOf(false)
        private set

    /** A send that waits for its device: nobody has its ticket, and it is no receiver yet. */
    private var spare by mutableStateOf<Session?>(null)

    /** The send whose ticket nobody has seen. Only this one may be handed to a device. */
    val unseen: Session? get() = (current?.takeIf { it.sending && !it.out && !adding } ?: spare)?.takeIf { active(it) }

    /** The receivers that have the content or are getting it. One that failed can be tried again and does not count. */
    val full: Boolean get() = sessions.count { it.phase != Phase.Failed } >= MOST

    /** One send goes to at most this many receivers. */
    const val MOST = 8

    /** Picked and not yet offered: the "Cek dulu" screen. */
    var picks by mutableStateOf<List<Pick>>(emptyList())
        private set

    /** True while a folder is read. */
    var reading by mutableStateOf(false)
        private set

    /** The reads that run: a share can come while a pick is still read. Main thread only. */
    private var reads = 0

    private fun readBegins() {
        reads++
        reading = true
    }

    private fun readEnds() {
        reads = (reads - 1).coerceAtLeast(0)
        reading = reads > 0
    }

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
            readBegins()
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

    internal fun active(s: Session) = s.phase != Phase.Done && s.phase != Phase.Failed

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
        // A yes to mobile data is for the transfer, also when it is continued.
        val allowed = current?.mobileAllowed == true
        // What the transfer wrote so far is its own, also after it is continued.
        val before = current?.stagedBefore
        val got = current?.let { it.receivedBefore + it.received }.orEmpty()
        continuing = true
        clear()
        continuing = false
        val began = beginReceive(ticket, out, data)
        if (began) current?.trusted = from
        if (began) current?.let {
            it.stagedBefore = before
            it.receivedBefore = got
        }
        // Continued by hand on mobile data: that is a yes.
        if (began) current?.mobileAllowed = allowed || Link.cellular
        // Its sender may be on this network at a new address: the engine listens for it.
        if (began) current?.let(Awake::looking)
        return began
    }

    // ---- Mobile data (issue #109) ----------------------------------------

    /** Every transfer that may use the network, also the one no device has yet. */
    private fun all() = sessions + listOfNotNull(spare)

    /**
     * Stops every transfer and asks once when the phone fell to mobile data, and goes
     * on without asking when Wi-Fi is back. Called when the default network
     * changes and when a transfer is accepted.
     */
    internal fun mobileDataCheck() {
        val stop = all().filter { !it.waitingWifi && MobileData.mustAsk(Link.cellular, it.mobileAllowed || it.overHotspot, it.sending, it.accepted, active(it)) }
        for (s in stop) {
            s.waitingWifi = true
            s.goOnAllowed = null
            // A sender is held and its transfer stays; a receiver stops the way the Stop
            // button does: the sender waits for it and what was verified is kept.
            if (s.sending) engine.hold(s.handle, true) else engine.stop(s.handle)
        }
        if (stop.isNotEmpty()) {
            mobileQuestion = sessions.filter { it.waitingWifi }.sumOf { MobileData.left(it.total, it.done, it.offer?.bytes ?: 0) }
        } else if (!Link.cellular && all().any { it.waitingWifi }) {
            goOn(allow = false)
        }
    }

    /** The person said yes: this transfer, to all its receivers, may use mobile data from now on. */
    fun continueOnMobile() = goOn(allow = true)

    /** The person said no. A sender cancels; a receiver stays stopped and can be continued by hand. */
    fun stopOnMobile() {
        mobileQuestion = null
        for (s in all().filter { it.waitingWifi }) {
            s.waitingWifi = false
            if (s.sending) engine.stop(s.handle)
        }
    }

    private fun goOn(allow: Boolean) {
        mobileQuestion = null
        for (s in all().filter { it.waitingWifi }) goOn(s, allow)
    }

    private fun goOn(s: Session, allow: Boolean) {
        s.waitingWifi = false
        // Also for a receiver that is still stopping: more news of the network asks nothing again.
        if (allow) s.mobileAllowed = true
        if (s.sending) {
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
    internal var place: (Session) -> Placed? = { session ->
        app?.let { context ->
            // Only what this transfer brought. A transfer that was stopped earlier may have
            // left files in the same folder: they are not this one's to hand out.
            val root = Storage.staging(context)
            val top = session.offer?.top
            val got = session.receivedBefore + session.received
            val files = try {
                Storage.publish(context, Storage.ours(root, top, got), Storage.emptyFolders(root, top))
            } catch (_: Exception) {
                emptyList()
            }
            Placed(files, Storage.ours(root, top, got).size)
        }
    }

    /** Publishes what a finished receive left, off the main thread; the transfer is done after that. */
    private fun publishAsync(session: Session) {
        onWorker {
            val result = place(session)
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
            val result = place(session)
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
        readBegins()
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
        readBegins()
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
        readEnds()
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
                // Below zero for a pipe or a socket. The engine checks the length and reads
                // at any place, so whatever the column said, such a file is copied below.
                size = fd.statSize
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

    /** The longest text the engine offers, in bytes of UTF-8 (MAX_TEXT in crates/srsendd-proto). */
    const val MAX_TEXT = 32 * 1024

    /** Set when a text was too long to offer, for the screen to say so. */
    var textTooLong by mutableStateOf(false)

    fun sendText(text: String): Session? {
        if (text.isEmpty()) return null
        textTooLong = text.toByteArray().size > MAX_TEXT
        if (textTooLong) return null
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

    /**
     * The sound or the notification of [session], unless the person already
     * closed it. With several receivers there is one, when the last of them ended.
     */
    private fun cue(session: Session) {
        when {
            session === spare -> if (session.phase == Phase.Failed) Nearby.notReady()
            session !in sessions -> {}
            sessions.size == 1 -> Alerts.changed(session)
            // Stopped here: the person knows.
            sessions.any(::active) || session.failure == Native.CANCELLED -> {}
            else -> Alerts.allEnded(session, sessions.count { it.phase == Phase.Done }, sessions.size)
        }
    }

    /** Set while a receive is dialled again: its files stay where the engine looks for them. */
    private var continuing = false

    /**
     * A receive that was stopped or lost is left for good. The files it
     * finished go into Download: nothing would show them later. Partial files stay.
     */
    private fun handOut(session: Session) {
        if (continuing || session.sending || !session.accepted || session.phase != Phase.Failed) return
        onWorker { place(session) }
    }

    /** What was there before goes: something new takes its place. */
    private fun replace() {
        sessions.forEach(::handOut)
        sessions.forEach { engine.stop(it.handle) }
        dropSpare()
        adding = false
    }

    /** Starts [session]; refuses, and says so, while another transfer is running. */
    private fun start(session: Session, list: List<Pick>, text: String?): Boolean {
        if (sessions.any(::active)) {
            busy = true
            return false
        }
        busy = false
        replace()
        currentItems = list.flatMap { it.items }
        record(session)
        // Started on mobile data: the person chose that, and is not asked.
        session.mobileAllowed = Link.cellular
        sessions = listOf(session)
        app?.let { TransferService.start(it) }
        launch(session, text)
        return true
    }

    /** The end of a send goes to the history, with its files. */
    private fun record(session: Session) {
        val sent = currentItems.filter { it.size >= 0 }.map { Listed(it.path, it.size) }
        session.onEnded = { remember(it, list = sent) }
    }

    /** Offers [currentItems] or [text] with a ticket of its own. */
    private fun launch(session: Session, text: String?) {
        val items = currentItems
        val opener = object : Native.Opener {
            override fun open(index: Int): Int = items.getOrNull(index)?.opener?.invoke() ?: -1
        }
        session.onCue = { cue(it) }
        session.addresses = Link.addresses()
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

    // ---- Several receivers ------------------------------------------------

    /** "Add a receiver": opens the list again. What runs goes on. */
    fun add() {
        if (sessions.isEmpty() || full || sessions.any { !it.sending || !it.nearby }) return
        adding = true
        prepare()
    }

    /** Leaves the list without a new receiver. */
    fun stopAdding() {
        adding = false
        dropSpare()
    }

    /** Whether the device with this id under Nearby is getting the content right now. */
    fun sendingTo(id: String): Boolean = adding && sessions.any { it.nearId == id && active(it) }

    /**
     * Makes sure that there is a ticket nobody has seen while a device is
     * chosen: for the next receiver, or in place of a ticket that was shown as a
     * QR code or handed to a device that never came.
     */
    fun prepare() {
        val first = current ?: return
        val text = last?.second
        if (last == null || !first.sending || unseen != null) return
        if (if (adding) full else !unused(first)) return
        val session = Session(sending = true)
        // One question is for the whole send, and so is its answer.
        session.mobileAllowed = sessions.any { it.mobileAllowed } || Link.cellular && sessions.none { it.waitingWifi }
        session.overHotspot = sessions.any { it.overHotspot }
        spare = session
        launch(session, text)
        if (session.phase == Phase.Failed) Nearby.notReady()
        mobileDataCheck()
    }

    /**
     * The phone has a network that the ticket nobody has seen does not name, such
     * as a hotspot that was just switched on: a new ticket takes its place.
     */
    fun renew(now: Set<String>) {
        val old = unseen ?: return
        if (last == null || !unused(old) || old.waitingWifi || Nearby.asked != null || old.addresses.containsAll(now)) return
        val session = Session(sending = true)
        session.mobileAllowed = old.mobileAllowed
        session.overHotspot = old.overHotspot
        if (old === spare) {
            spare = session
        } else {
            record(session)
            sessions = listOf(session)
        }
        forget(old)
        launch(session, last?.second)
        mobileDataCheck()
    }

    /** The person goes to switch on the hotspot, which may end the Wi-Fi: that is no reason to ask about mobile data. */
    fun hotspotChosen() {
        unseen?.overHotspot = true
    }

    /** The QR code and the link of [s] are on the screen: whoever comes with them may be far away, over mobile data. */
    fun shown(s: Session) {
        s.out = true
        s.overHotspot = false
        mobileDataCheck()
    }

    /** Nobody has come for this ticket yet. */
    private fun unused(s: Session) = s.phase == Phase.Starting || s.phase == Phase.Waiting

    /** The ticket of [s], which nobody has seen, goes to [device] now. [friend]: the trusted device it proved to be. */
    internal fun handTo(s: Session, device: Nearby.Device?, friend: String?) {
        s.out = true
        s.nearby = true
        s.nearId = device?.id
        s.nearName = device?.name
        s.friend = friend
        if (s !== spare) return
        spare = null
        record(s)
        if (adding) {
            sessions = sessions + s
        } else {
            // The QR code or the link that nobody used, or a device that never came: this is one send.
            sessions.forEach(::forget)
            sessions = listOf(s)
        }
        // The one of before may have ended with the last transfer.
        app?.let { TransferService.start(it) }
    }

    /** The ticket has arrived, or is on its way with nobody to say more: [s] is a receiver now. */
    internal fun handed(s: Session) {
        if (!adding || s !in sessions) return
        adding = false
        // Tried again: the new try stands in place of the one that failed.
        val before = sessions.indexOfFirst { it !== s && it.phase == Phase.Failed && sameReceiver(it, s) }
        if (before >= 0) sessions = (sessions - s).toMutableList().also { it[before] = s }
    }

    /** The request ended before the ticket arrived, or the person went back. It is no receiver, unless it came all the same. */
    internal fun takeBack(s: Session) {
        if (!adding || s !in sessions) return
        if (!unused(s)) return handed(s)
        sessions = sessions - s
        forget(s)
    }

    /** Whether both went to the same device. A device has a new id each time it shows itself, so without trust only its name tells. */
    private fun sameReceiver(a: Session, b: Session): Boolean = when {
        a.friend != null && b.friend != null -> a.friend == b.friend
        a.nearId == b.nearId -> true
        else -> !a.nearName.isNullOrEmpty() && a.nearName == b.nearName
    }

    /** Stops the transfer of one receiver. The others go on. */
    fun stop(s: Session) = engine.stop(s.handle)

    /** Stops a send that never had a receiver: nothing of it is kept. */
    private fun forget(s: Session) {
        s.onEnded = null
        engine.stop(s.handle)
    }

    /** The list was left: the send that waited for the next device goes. */
    internal fun dropSpare() {
        spare?.let(::forget)
        spare = null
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
        if (sessions.any(::active)) {
            busy = true
            return false
        }
        busy = false
        replace()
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
        sessions = listOf(session)
        session.handle = engine.startReceive(session, ticket, out, data)
        if (session.handle == 0L) {
            session.message = "could not start"
            session.failure = Native.FAILURE
            session.phase = Phase.Failed
        }
        return true
    }

    /** The ticket of [session] came from the trusted device [id] under Nearby, now. */
    internal fun fromTrusted(session: Session, id: String?) {
        session.trusted = id
        session.trustedAt = uptime()
    }

    /** How long after its ticket an offer is still accepted without a tap. A sender cannot hold it back for later. */
    const val AUTO_WITHIN = 30_000L

    /** Milliseconds that only go forward; a test gives its own. */
    internal var uptime: () -> Long = android.os.SystemClock::elapsedRealtime

    /** Whether the person can see the app now; a test gives its own. */
    internal var inFront: () -> Boolean = { Alerts.onScreen }

    /**
     * Accepts the offer of a trusted device without asking, if its switch is
     * on. The list is looked at now: the device may have been removed since.
     * Only when the offer comes soon after the ticket, the app is in front and
     * the phone is not on mobile data, which would cost the person money
     * nobody asked them about. Otherwise the question is shown as for anybody.
     * The checks of [answer] are the same as for a tap.
     */
    private fun acceptTrusted(session: Session): Boolean {
        if (session.phase != Phase.Offered || session !== current) return false
        val device = Trusted.get(session.trusted) ?: return false
        if (!device.autoAccept) return false
        if (uptime() - session.trustedAt !in 0..AUTO_WITHIN || !inFront() || Link.cellular) return false
        val context = app ?: return false
        answer(context, true)
        // Only what was accepted is recorded as accepted: there may have been no room.
        if (!session.declinedHere) {
            session.autoAccepted = true
            session.autoFrom = device.name
        }
        return true
    }

    /** Answers the offer. Declines instead when the phone has no room for it. */
    fun answer(context: Context, accept: Boolean) {
        val session = current ?: return
        // Once: the engine may take a while to begin, and the offer is shown until it does.
        if (session.answered) return
        session.answered = true
        if (accept) {
            val need = session.offer?.bytes ?: 0
            val staging = Storage.staging(context)
            val free = this.free(staging)
            // A transfer that is continued has part of its bytes on the disk already.
            val before = session.stagedBefore
            val held = if (before == null) 0 else Storage.heldSince(staging, before).coerceAtMost(need)
            if (before == null) session.stagedBefore = Storage.stagedNow(staging)
            val room = (Storage.neededFor(need, Storage.canMove(context)) - held).coerceAtLeast(0)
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

    /** Stops the transfer, to all its receivers. */
    fun stop() {
        current?.goOnAllowed = null
        sessions.forEach { engine.stop(it.handle) }
        stopAdding()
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
        Awake.release()
        replace()
        sessions = emptyList()
        currentItems = emptyList()
    }
}
