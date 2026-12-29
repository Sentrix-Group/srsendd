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
 * sent before the sender said that the codes are the same.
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

    private var handle = 0L
    private var lock: WifiManager.MulticastLock? = null
    private var app: Context? = null

    /** Sender: looks for receivers until [stop]. */
    fun find(context: Context) = start(context) { Transfers.engine.nearFind(this) }

    /** Receiver: shows this device to senders until [stop]. */
    fun show(context: Context) {
        start(context) { Transfers.engine.nearVisible(this) }
        visible = handle != 0L
    }

    private fun start(context: Context, begin: () -> Long) {
        stop()
        app = context.applicationContext
        // Without this lock a phone does not hear the other devices on the Wi-Fi.
        lock = runCatching {
            (context.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager).createMulticastLock("srsendd").apply {
                setReferenceCounted(false)
                acquire()
            }
        }.getOrNull()
        handle = begin()
        if (handle == 0L) stop()
    }

    /** Ends the search or the showing, and a comparison that is open: nothing is sent. */
    fun stop() {
        if (handle != 0L) Transfers.engine.nearStop(handle)
        handle = 0L
        lock?.let { runCatching { it.release() } }
        lock = null
        devices = emptyList()
        code = null
        asked = null
        confirmed = false
        failed = false
        visible = false
    }

    /** Sender: the person tapped [device]. */
    fun ask(device: Device) {
        if (handle == 0L || asked != null) return
        failed = false
        asked = device
        Transfers.engine.nearAsk(handle, device.id)
    }

    /** Sender: the codes are the same, [ticket] goes over. */
    fun same(ticket: String) {
        if (handle == 0L || code == null || confirmed) return
        confirmed = true
        Transfers.current?.nearby = true
        Transfers.engine.nearAnswer(handle, ticket)
    }

    /** Sender: the codes differ. Nothing is sent. */
    fun differ() {
        if (handle != 0L) Transfers.engine.nearAnswer(handle, null)
        code = null
        asked = null
        confirmed = false
    }

    override fun onEvent(handle: Long, kind: Int, text: String?, extra: String?, a: Long, b: Long) {
        Transfers.onMain {
            // Something that was stopped may still speak.
            if (handle == this.handle) event(kind, text, extra)
        }
    }

    private fun event(kind: Int, text: String?, extra: String?) {
        when (kind) {
            Native.NEAR_LIST -> devices = extra.orEmpty().lines().mapNotNull { line ->
                val (id, name) = line.split('\t', limit = 2).takeIf { it.size == 2 } ?: return@mapNotNull null
                Device(id, name)
            }
            Native.NEAR_CODE -> code = text
            Native.NEAR_TICKET -> {
                val shown = code
                val context = app
                stop()
                if (text != null && shown != null && context != null && Transfers.receive(context, text)) {
                    agreed = Transfers.current?.let { it to shown }
                }
            }
            Native.NEAR_ENDED -> {
                // After "Different" nothing is asked any more, so that says nothing.
                failed = asked != null
                code = null
                asked = null
                confirmed = false
            }
            Native.NEAR_CLOSED -> stop()
        }
    }
}
