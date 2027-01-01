package id.sentrixgroup.srsendd

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File

enum class Outcome { Done, Cancelled, Failed }

/** One file of a transfer: its name or path as the person knows it, and its size. */
class Listed(val name: String, val bytes: Long)

/**
 * One line of the history. It says what moved and how it ended, nothing that
 * could be used to repeat or follow it: no ticket, no link, no address, no
 * device id, and never the content of a text (only that it was a text). The
 * name the other device gave itself is kept: it is what the person saw.
 */
class HistoryEntry(
    val id: Long,
    val sent: Boolean,
    /** What the person would recognise, at most [History.NAMES] names. Empty for a text. */
    val names: List<String>,
    val files: Int,
    val bytes: Long,
    val at: Long,
    val outcome: Outcome,
    val text: Boolean,
    /** Received only: where the files are, as names below Download/srsendd (top level). */
    val paths: List<String>,
    /** What the other device called itself, if it said so. */
    val peer: String? = null,
    /** How it travelled, and how long the data took in milliseconds. Entries from before have neither. */
    val route: Session.Route? = null,
    val millis: Long = 0,
    /** The files with their sizes, at most [History.LIST]. Received and done: paths below Download/srsendd. */
    val list: List<Listed> = emptyList(),
    /** Received: accepted without a tap, from a trusted device. [peer] is then the name stored for it. */
    val auto: Boolean = false,
)

/** The history kept in a file in the app's private storage (excluded from backup). */
object History {
    const val LIMIT = 100
    const val NAMES = 5
    private const val NAME_LENGTH = 200
    private const val PATHS = 50
    const val LIST = 200
    private const val PATH_LENGTH = 1000

    /** Version 1 has no name of the other device. Version 2 has no route, duration and file list. Version 3 does not say what was accepted without a tap. */
    private const val VERSION = 4

    var entries by mutableStateOf<List<HistoryEntry>>(emptyList())
        private set

    private var file: File? = null
    internal var clock: () -> Long = { System.currentTimeMillis() }
    internal var enabled: () -> Boolean = { Prefs.keepHistory }

    fun init(dir: File) {
        file = File(dir, "history.bin")
        entries = read(file!!)
    }

    /** Only for tests: reads from [target] and writes there. */
    internal fun use(target: File) {
        file = target
        entries = read(target)
    }

    /** Adds [entry] unless the person turned the history off; the oldest go past [LIMIT]. */
    fun add(entry: HistoryEntry) {
        if (!enabled()) return
        entries = (listOf(entry) + entries).take(LIMIT)
        write()
    }

    fun delete(id: Long) {
        entries = entries.filter { it.id != id }
        write()
    }

    fun clear() {
        entries = emptyList()
        write()
    }

    /** What to record for [s], or null when there is nothing to say about it. */
    fun entryFor(s: Session, outcome: Outcome, published: List<String> = emptyList(), list: List<Listed> = emptyList()): HistoryEntry? {
        val offer = s.offer ?: return null
        val text = offer.text
        val top = published.map { it.substringBefore('/') }.distinct()
        val auto = s.autoFrom
        return HistoryEntry(
            id = nextId(),
            sent = s.sending,
            names = if (text) emptyList() else offer.top.take(NAMES).map { it.name.take(NAME_LENGTH) },
            files = (if (outcome == Outcome.Done && s.files > 0) s.files else offer.files).toInt(),
            bytes = if (outcome == Outcome.Done && s.bytes > 0) s.bytes else offer.bytes,
            at = clock(),
            outcome = outcome,
            text = text,
            paths = if (s.sending) emptyList() else top.take(PATHS),
            // Accepted without a tap: the name the person stored, not what the sender says now.
            // One that never connected said no name: then the one that was tapped.
            peer = if (auto != null) auto.ifEmpty { null } else s.peer ?: s.nearName?.let(DeviceName::clean),
            auto = auto != null,
            route = s.route,
            millis = s.tookMillis(),
            // Without a list of the files, what was offered at the top level stands in.
            list = when {
                text -> emptyList()
                list.isNotEmpty() -> list
                else -> offer.top.map { Listed(it.name, it.bytes) }
            }.take(LIST).map { Listed(it.name.take(PATH_LENGTH), it.bytes) },
        )
    }

    /**
     * The name that stands for [e] and how many more files there are. One name
     * alone is one file or one folder. The count is of the files, not of the
     * names that were kept.
     */
    fun title(e: HistoryEntry): Pair<String, Int> =
        e.names.firstOrNull().orEmpty() to if (e.names.size > 1) (e.files - 1).coerceAtLeast(1) else 0

    /** The day of [at] where the person is, as a number that grows by one a day. */
    fun dayOf(at: Long, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): Long =
        java.time.Instant.ofEpochMilli(at).atZone(zone).toLocalDate().toEpochDay()

    private var last = 0L

    private fun nextId(): Long {
        val now = clock()
        last = if (now > last) now else last + 1
        return last
    }

    /** How a failed session counts: the person stopping or declining is "cancelled". */
    fun outcomeOf(s: Session): Outcome = when {
        s.phase == Phase.Done -> Outcome.Done
        s.declinedHere || s.failure == Native.DECLINED || s.failure == Native.CANCELLED || s.failure == Native.STOPPED -> Outcome.Cancelled
        else -> Outcome.Failed
    }

    // ---- File ------------------------------------------------------------

    private fun write() {
        val target = file ?: return
        try {
            val temp = File(target.parentFile, target.name + ".tmp")
            DataOutputStream(temp.outputStream().buffered()).use { out ->
                out.writeInt(VERSION)
                out.writeInt(entries.size)
                for (e in entries) {
                    out.writeLong(e.id)
                    out.writeBoolean(e.sent)
                    out.writeInt(e.files)
                    out.writeLong(e.bytes)
                    out.writeLong(e.at)
                    out.writeInt(e.outcome.ordinal)
                    out.writeBoolean(e.text)
                    out.writeInt(e.names.size)
                    e.names.forEach { out.writeUTF(it) }
                    out.writeInt(e.paths.size)
                    e.paths.forEach { out.writeUTF(it) }
                    out.writeUTF(e.peer.orEmpty())
                    out.writeInt(e.route?.let { it.ordinal + 1 } ?: 0)
                    out.writeLong(e.millis)
                    out.writeInt(e.list.size)
                    for (f in e.list) {
                        out.writeUTF(f.name)
                        out.writeLong(f.bytes)
                    }
                    out.writeBoolean(e.auto)
                }
            }
            if (!temp.renameTo(target)) {
                target.delete()
                temp.renameTo(target)
            }
        } catch (_: Exception) {
            // The history is a convenience: a full disk must not break a transfer.
        }
    }

    private fun read(source: File): List<HistoryEntry> {
        if (!source.exists()) return emptyList()
        return try {
            DataInputStream(source.inputStream().buffered()).use { input ->
                val version = input.readInt()
                if (version !in 1..VERSION) return emptyList()
                val count = input.readInt()
                List(count.coerceIn(0, LIMIT)) {
                    val id = input.readLong()
                    val sent = input.readBoolean()
                    val files = input.readInt()
                    val bytes = input.readLong()
                    val at = input.readLong()
                    val outcome = Outcome.entries.getOrElse(input.readInt()) { Outcome.Failed }
                    val text = input.readBoolean()
                    val names = List(input.readInt().coerceIn(0, NAMES)) { input.readUTF() }
                    val paths = List(input.readInt().coerceIn(0, PATHS)) { input.readUTF() }
                    val peer = if (version >= 2) DeviceName.clean(input.readUTF()) else null
                    if (version < 3) return@List HistoryEntry(id, sent, names, files, bytes, at, outcome, text, paths, peer)
                    val route = Session.Route.entries.getOrNull(input.readInt() - 1)
                    val millis = input.readLong()
                    val list = List(input.readInt().coerceIn(0, LIST)) { Listed(input.readUTF(), input.readLong()) }
                    val auto = version >= 4 && input.readBoolean()
                    HistoryEntry(id, sent, names, files, bytes, at, outcome, text, paths, peer, route, millis, list, auto)
                }
            }
        } catch (_: Exception) {
            emptyList()
        }
    }
}
