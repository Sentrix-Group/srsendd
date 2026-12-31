package id.sentrixgroup.srsendd

import android.content.Context
import android.net.wifi.WifiManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * Nearby: a receiver shows itself on the Wi-Fi or hotspot, the sender picks it,
 * both compare a code, and the sender's ticket goes over. The transfer itself
 * is the usual one. Anybody on the network can show any name, so nothing is
 * sent before the sender said that the codes are the same. A trusted device
 * proves who it is with a secret instead, see [Trusted], and needs no code.
 */
object Nearby : Native.Listener {
    class Device(val id: String, val name: String)

    /** Sender: the receivers found. */
    var devices by mutableStateOf(emptyList<Device>())
        private set

    /** The code both screens show while the two people compare. */
    var code by mutableStateOf<String?>(null)
        private set

    /** Sender: the device that was tapped. */
    var asked by mutableStateOf<Device?>(null)
        private set

    /** Sender: the person said "same". */
    var confirmed by mutableStateOf(false)
        private set

    /** Sender: the last request ended without a handover, and not by "Different". */
    var failed by mutableStateOf(false)
        private set

    /** Receiver: this device is shown to senders. */
    var visible by mutableStateOf(false)
        private set

    /** Receiver: the transfer that came this way and its code, for the offer page. */
    var agreed by mutableStateOf<Pair<Session, String>?>(null)
        private set

    /** Sender: the trusted device that answered, when it now has another name than the one stored: asked first. */
    var renamed by mutableStateOf<TrustedDevice?>(null)
        private set

    /** The trusted devices this search or showing began with: the library gives a place in this list. */
    private var known = emptyList<TrustedDevice>()

    /** The trusted device on the other side of this request. */
    private var friend: TrustedDevice? = null

    /** What to store if the person trusts the other device. */
    private var fresh: ByteArray? = null
    private var finding = false
    private var handle = 0L
    private var lock: WifiManager.MulticastLock? = null
    private var app: Context? = null

    /** Sender: looks for receivers until [stop]. */
    fun find(context: Context) {
        start(context) { Transfers.engine.nearFind(this, it) }
        finding = true
    }

    /** Receiver: shows this device to senders until [stop]. */
    fun show(context: Context) {
        start(context) { Transfers.engine.nearVisible(this, it) }
        visible = handle != 0L
    }

    private fun start(context: Context, begin: (Array<ByteArray>) -> Long) {
        stop()
        app = context.applicationContext
        // Without this lock a phone does not hear the other devices on the Wi-Fi.
        lock = runCatching {
            (context.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager).createMulticastLock("srsendd").apply {
                setReferenceCounted(false)
                acquire()
            }
        }.getOrNull()
        known = Trusted.devices
        handle = begin(Array(known.size) { known[it].secret })
        if (handle == 0L) stop()
    }

    /** Ends the search or the showing, and a comparison that is open: nothing is sent. */
    fun stop() {
        if (handle != 0L) Transfers.engine.nearStop(handle)
        handle = 0L
        lock?.let { runCatching { it.release() } }
        lock = null
        devices = emptyList()
        known = emptyList()
        finding = false
        forget()
        failed = false
        visible = false
    }

    /** Drops what belongs to one request. */
    private fun forget() {
        code = null
        asked = null
        confirmed = false
        renamed = null
        friend = null
        fresh = null
    }

    /** The list of trusted devices changed: a search or a showing that runs begins again with the new one. */
    fun listChanged() {
        val context = app
        if (handle == 0L || context == null) return
        if (finding) find(context) else show(context)
    }

    /** Sender: the person tapped [device]. */
    fun ask(device: Device) {
        if (handle == 0L || asked != null) return
        failed = false
        asked = device
        Transfers.engine.nearAsk(handle, device.id)
    }

    /** Sender: the codes are the same, or it is the trusted device with a new name: [ticket] goes over. */
    fun same(ticket: String) {
        if (handle == 0L || (code == null && renamed == null) || confirmed) return
        renamed?.let { Trusted.rename(it.id, asked?.name.orEmpty()) }
        handOver(ticket)
    }

    private fun handOver(ticket: String) {
        confirmed = true
        Transfers.current?.nearby = true
        Transfers.engine.nearAnswer(handle, ticket)
    }

    /** Sender: the codes differ. Nothing is sent. */
    fun differ() {
        if (handle != 0L) Transfers.engine.nearAnswer(handle, null)
        forget()
    }

    override fun onEvent(handle: Long, kind: Int, text: String?, extra: String?, a: Long, b: Long) {
        Transfers.onMain {
            // Something that was stopped may still speak.
            if (handle == this.handle) event(kind, text, extra, a)
        }
    }

    override fun onSecret(handle: Long, secret: ByteArray) {
        Transfers.onMain { if (handle == this.handle) fresh = secret }
    }

    /** The other side proved that it is the trusted device at [place], counted from 1. */
    private fun recognised(place: Long) {
        // Looked up again: it may have been removed since the page was opened.
        val device = known.getOrNull((place - 1).toInt())?.let { Trusted.get(it.id) }
        val ticket = Transfers.current?.ticket
        when {
            device == null || (finding && ticket == null) -> {
                val tapped = asked != null
                listChanged()
                failed = tapped
            }
            !finding -> friend = device
            // The person tapped a name. If that is not the name they trusted, they say so.
            ticket != null && asked?.name == device.name -> handOver(ticket)
            else -> renamed = device
        }
    }

    private fun event(kind: Int, text: String?, extra: String?, a: Long) {
        when (kind) {
            Native.NEAR_LIST -> devices = extra.orEmpty().lines().mapNotNull { line ->
                val (id, name) = line.split('\t', limit = 2).takeIf { it.size == 2 } ?: return@mapNotNull null
                Device(id, name)
            }
            Native.NEAR_CODE -> if (a == 0L) code = text else recognised(a)
            Native.NEAR_TICKET -> {
                val shown = code
                val from = friend?.let { Trusted.get(it.id) }
                val secret = fresh
                val context = app
                stop()
                if (text != null && (shown != null || from != null) && context != null && Transfers.receive(context, text)) {
                    val session = Transfers.current
                    session?.trusted = from?.id
                    if (session != null && shown != null) {
                        agreed = session to shown
                        if (secret != null) Trusted.offer = TrustOffer(session, secret, null, shown)
                    }
                }
            }
            Native.NEAR_SENT -> {
                val session = Transfers.current
                val secret = fresh
                fresh = null
                // Not after a step back: another device may have been tapped since.
                if (confirmed && session != null && secret != null) Trusted.offer = TrustOffer(session, secret, asked?.name, null)
            }
            Native.NEAR_ENDED -> {
                // After "Different" nothing is asked any more, so that says nothing.
                failed = asked != null
                forget()
            }
            Native.NEAR_CLOSED -> stop()
        }
    }
}
