package id.sentrixgroup.srsendd

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

enum class Phase { Starting, Waiting, Connected, Offered, Running, Done, Failed }

class TopEntry(val name: String, val folder: Boolean, val files: Long, val bytes: Long)

class Summary(val files: Long, val bytes: Long, val text: Boolean, val top: List<TopEntry>) {
    companion object {
        fun parse(json: String?): Summary? {
            if (json == null) return null
            return try {
                val o = JSONObject(json)
                val top = o.getJSONArray("top")
                Summary(
                    o.getLong("files"),
                    o.getLong("bytes"),
                    o.getBoolean("text"),
                    List(top.length()) {
                        val t = top.getJSONObject(it)
                        TopEntry(t.getString("name"), t.getBoolean("folder"), t.getLong("files"), t.getLong("bytes"))
                    },
                )
            } catch (_: Exception) {
                null
            }
        }
    }
}

/** What the log of a transfer says. The screen turns each into a line. */
sealed interface Entry {
    data object Connecting : Entry

    class Route(val route: Session.Route) : Entry

    class Resumed(val bytes: Long) : Entry

    class File(val name: String) : Entry

    class Reconnecting(val attempt: Int) : Entry

    /** [what] is the number the library knows it by; [text] is its English, for a test's report only. */
    class Warning(val what: Int, val text: String) : Entry
}

/**
 * One transfer as the screen sees it. The library calls [onEvent] on a thread
 * of its own; every change goes through the main thread.
 */
class Session(val sending: Boolean, val summary: Summary? = null) : Native.Listener {
    enum class Route { WiFi, Internet, Relay }

    var handle = 0L

    /** The sender gave the ticket to a device it picked nearby: there is no other device to let in. */
    var nearby by mutableStateOf(false)

    /** Sender: the ticket was shown or handed to a device. No other device may be given it. */
    var out by mutableStateOf(false)

    /** Sender: the device the ticket was handed to: its id under Nearby, the name that was tapped, and its id in [Trusted] if it proved it. */
    var nearId by mutableStateOf<String?>(null)
    var nearName: String? = null
    var friend: String? = null

    /** The question whether to trust the other device of this transfer. Closing it stores nothing. */
    var trust by mutableStateOf<TrustOffer?>(null)

    /** Receiver: the id of the trusted device whose ticket this is. Set only by [Nearby], never from a name. */
    var trusted: String? = null

    /** Receiver: when that ticket came, or the person asked to go on with it, on the clock of [Transfers.uptime]. */
    var trustedAt = 0L

    /** Receiver: accepted without a tap, so the question is not shown. */
    var autoAccepted by mutableStateOf(false)

    /**
     * Receiver: the stored name of the trusted device whose offer was accepted
     * without a tap, "" when it has none. Not what the sender calls itself.
     */
    var autoFrom by mutableStateOf<String?>(null)

    /** What the other device calls itself, once it said so. Anybody can claim any name. */
    var peer by mutableStateOf<String?>(null)

    /** Whether the other side accepted: only then is there something to continue. */
    var accepted by mutableStateOf(false)

    /** When the transfer ended, in milliseconds. */
    var endedAt = 0L

    /** When the first byte moved, for the time taken and the average speed. 0 until then. */
    var dataStartedAt = 0L

    /** How long the data took to move, from the first byte to the end, in milliseconds; 0 when unknown. */
    fun tookMillis(): Long = if (dataStartedAt == 0L || endedAt <= dataStartedAt) 0 else endedAt - dataStartedAt

    /**
     * A receive that was stopped or lost after it began, while the sender is
     * still waiting: it keeps its place for [CONTINUE_WINDOW_MS], which is the
     * sender's own wait.
     */
    fun continuable(now: Long = System.currentTimeMillis()): Boolean =
        !sending && accepted && phase == Phase.Failed && !declinedHere &&
            (failure == Native.STOPPED || failure == Native.LOST) && now - endedAt <= CONTINUE_WINDOW_MS
    var phase by mutableStateOf(Phase.Starting)

    /** A sender whose receiver is there and has not said yes yet: nothing moves until it does. */
    val awaitingAccept: Boolean get() = sending && phase == Phase.Connected

    /** A sender whose receiver went away after it accepted: nothing moves until it is back. */
    var away by mutableStateOf(false)
    var ticket by mutableStateOf<String?>(null)
    var offer by mutableStateOf<Summary?>(summary)
    var done by mutableLongStateOf(0)
    var total by mutableLongStateOf(0)
    var connected by mutableStateOf(false)
    var viaRelay by mutableStateOf<Boolean?>(null)
    var peerLocal by mutableStateOf<Boolean?>(null)
    var failure by mutableLongStateOf(0)
    var message by mutableStateOf<String?>(null)
    var files by mutableLongStateOf(0)
    var bytes by mutableLongStateOf(0)
    var receivedText by mutableStateOf<String?>(null)

    /** Bytes per second, smoothed; 0 while unknown. */
    var speed by mutableStateOf(0.0)

    /** The attempt of a reconnect in progress, 0 when the link is fine. */
    var reconnecting by mutableIntStateOf(0)

    /** Sender: how many times another device found this transfer and was turned away. */
    var otherTried by mutableIntStateOf(0)

    /** Receiver: the offer was answered, by a tap or by the app. A second tap changes nothing. */
    var answered by mutableStateOf(false)

    /**
     * Receiver: what was in the staging folder when this transfer was first
     * accepted, as paths below it. What came later is this transfer's own. Null until then.
     */
    var stagedBefore: Set<String>? = null

    /** Receiver: the files finished before this transfer was continued, as the engine named them. */
    var receivedBefore: List<String> = emptyList()

    /** Set when the receiver chose to decline or the app declined for lack of room. */
    var declinedHere by mutableStateOf(false)

    /** Set with [declinedHere] when the offer did not fit: what it needs and what is free. */
    var neededBytes by mutableLongStateOf(0)
    var freeBytes by mutableLongStateOf(0)

    /** The person started this transfer on mobile data, or said yes to it: it is not asked about (again). */
    var mobileAllowed = false

    /** Sender: the person went to switch on the hotspot, which may end the Wi-Fi. Not asked while no QR code or link was shown. */
    var overHotspot = false

    /** Sender: the addresses this phone had when the ticket was made. The ticket names no others. */
    var addresses: Set<String> = emptySet()

    /** Stopped by the app because the phone fell to mobile data, and no yes yet. */
    var waitingWifi by mutableStateOf(false)

    /** Receiver: continue as soon as the engine has stopped, and whether mobile data is allowed then. */
    var goOnAllowed: Boolean? = null

    /** Called when the other side accepted and data is about to move. */
    var onAccepted: (() -> Unit)? = null

    /** Set when the transfer ended well, to publish what arrived. It calls [placed] when that is over. */
    var onDone: (() -> Unit)? = null

    /** Called once when the transfer has ended, well or not, for the history. */
    var onEnded: ((Session) -> Unit)? = null

    /** Called when an offer came in and when the transfer ended, for the sound and the notification. */
    var onCue: ((Session) -> Unit)? = null

    /** What the person was already told about this transfer: each sound and notification comes once. */
    val told = HashSet<Cue>()

    /** Receiving: finished files are being copied into Download, then these are their URIs. */
    var publishing by mutableStateOf(false)
    var published by mutableStateOf<List<android.net.Uri>>(emptyList())

    /** Their names below Download/srsendd, also for files whose URI is not known. */
    var publishedNames by mutableStateOf<List<String>>(emptyList())

    /** The same files with their sizes, for the list on the Done screen. */
    var publishedList by mutableStateOf<List<Listed>>(emptyList())

    /** How many received files could not be put into Download. They wait in the app's own folder. */
    var unplaced by mutableIntStateOf(0)

    /** Finished files, as the core names them (relative to the folder it received into). */
    val received = mutableStateListOf<String>()
    val log = mutableStateListOf<Entry>()

    /** "WiFi" only when the peer's address is on a local network. */
    val route: Route?
        get() = when {
            viaRelay == true -> Route.Relay
            viaRelay == false && peerLocal == true -> Route.WiFi
            viaRelay == false && peerLocal == false -> Route.Internet
            else -> null
        }

    /**
     * The two devices are not on one network: the path is a relay, or direct
     * over the internet. False on the same network and while the path is unknown.
     */
    val farApart: Boolean
        get() = route == Route.Relay || route == Route.Internet

    val percent: Int
        get() = Format.percent(done, total)

    private val main = Handler(Looper.getMainLooper())
    private var sampleAt = 0L

    /** When a byte last moved. */
    private var movedAt = 0L

    /** Running, and no byte for ten seconds: a speed would be a wrong number. */
    fun stalled(now: Long = SystemClock.elapsedRealtime()): Boolean =
        phase == Phase.Running && !publishing && reconnecting == 0 && !away && now - movedAt >= STALL_MS
    private var sampleDone = 0L
    private var routeLogged: Route? = null

    override fun onEvent(handle: Long, kind: Int, text: String?, extra: String?, a: Long, b: Long) {
        main.post { apply(kind, text, extra, a, b) }
    }

    private fun logRoute() {
        val now = route ?: return
        if (now != routeLogged) {
            routeLogged = now
            // One line for the way: when it changes (relay first, then direct) it is rewritten, not added.
            val at = log.indexOfLast { it is Entry.Route }
            if (at >= 0) log[at] = Entry.Route(now) else log += Entry.Route(now)
        }
    }

    internal fun apply(kind: Int, text: String?, extra: String?, a: Long, b: Long) {
        when (kind) {
            Native.TICKET -> {
                ticket = text
                offer = Summary.parse(extra)
                phase = Phase.Waiting
            }
            Native.CONNECTED -> {
                away = false
                connected = true
                reconnecting = 0
                if (phase == Phase.Starting || phase == Phase.Waiting) phase = Phase.Connected
                log += Entry.Connecting
            }
            Native.PEER -> peer = text?.let(DeviceName::clean)
            Native.OFFER -> {
                offer = Summary.parse(extra)
                phase = Phase.Offered
                onCue?.invoke(this)
            }
            Native.ACCEPTED -> {
                accepted = true
                phase = Phase.Running
                reconnecting = 0
                done = a
                if (a > 0) log += Entry.Resumed(a)
                onAccepted?.invoke()
            }
            Native.PATH -> {
                viaRelay = a == 1L
                logRoute()
            }
            Native.PEER_NETWORK -> {
                peerLocal = a == 1L
                logRoute()
            }
            Native.PROGRESS -> {
                phase = Phase.Running
                reconnecting = 0
                if (dataStartedAt == 0L) dataStartedAt = System.currentTimeMillis()
                val now = SystemClock.elapsedRealtime()
                if (sampleAt != 0L && now - sampleAt >= 500 && a >= sampleDone) {
                    speed = Format.smooth(speed, (a - sampleDone) * 1000.0 / (now - sampleAt))
                    sampleAt = now
                    sampleDone = a
                } else if (sampleAt == 0L) {
                    sampleAt = now
                    sampleDone = a
                }
                if (a != done || movedAt == 0L) movedAt = now
                if (a != done) Awake.moved(this)
                done = a
                total = b
            }
            // Not connected yet. A receive that is continued still looks for its sender.
            Native.WAITING -> Awake.release(this, over = false)
            Native.VIA_RELAY -> {}
            Native.RECONNECTING -> {
                Awake.waiting(this)
                reconnecting = a.toInt().coerceAtLeast(1)
                speed = 0.0
                sampleAt = 0L
                log += Entry.Reconnecting(reconnecting)
            }
            Native.FILE_DONE -> if (text != null) {
                received += text
                log += Entry.File(text)
            }
            Native.TEXT -> receivedText = text
            Native.WARNING -> if (text != null) log += Entry.Warning(a.toInt(), text)
            Native.LEFT -> if (accepted) {
                Awake.waiting(this)
                away = true
                speed = 0.0
                sampleAt = 0L
            }
            Native.OTHER_DEVICE_TRIED -> otherTried++
            // The transfer was freed: it waits for any device again.
            Native.RELEASED -> {
                Awake.release(this)
                away = false
                otherTried = 0
                accepted = false
                connected = false
                reconnecting = 0
                done = 0
                speed = 0.0
                sampleAt = 0L
                dataStartedAt = 0L
                phase = Phase.Waiting
            }
            Native.DONE -> {
                files = a
                bytes = b
                reconnecting = 0
                // The time taken is that of the data, not of putting the files in place.
                endedAt = System.currentTimeMillis()
                val put = onDone
                if (put == null) {
                    placed()
                } else {
                    publishing = true
                    put()
                }
            }
            Native.FAILED -> {
                failure = a
                message = text
                reconnecting = 0
                phase = Phase.Failed
                ended()
                onCue?.invoke(this)
            }
        }
    }

    /** What arrived is where it belongs, as far as that worked: only now the transfer is done. */
    fun placed() {
        publishing = false
        phase = Phase.Done
        ended()
        onCue?.invoke(this)
    }

    private var endedOnce = false

    private fun ended() {
        Awake.release(this)
        if (endedOnce) return
        endedOnce = true
        if (phase != Phase.Done) endedAt = System.currentTimeMillis()
        onEnded?.invoke(this)
    }

    companion object {
        /** How long a sender waits for its receiver to come back. */
        const val CONTINUE_WINDOW_MS = 5 * 60 * 1000L
        const val STALL_MS = 10_000L
    }
}
