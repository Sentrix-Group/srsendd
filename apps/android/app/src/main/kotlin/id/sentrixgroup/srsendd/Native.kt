package id.sentrixgroup.srsendd

import android.content.Context

/**
 * The functions of libsrsendd_android.so (crates/srsendd-android). The numbers
 * below are the contract with crates/srsendd-android/src/engine.rs; change both
 * together.
 */
object Native {
    /** Receives the events of every transfer, on a thread of the library. */
    interface Listener {
        fun onEvent(handle: Long, kind: Int, text: String?, extra: String?, a: Long, b: Long)

        /** Nearby: what to store if the person trusts the other device. Right before NEAR_TICKET or NEAR_SENT. */
        fun onSecret(handle: Long, secret: ByteArray) {}
    }

    /** Gives the library a file, as a descriptor it then owns. -1 if it cannot. */
    interface Opener {
        fun open(index: Int): Int
    }

    const val TICKET = 1
    const val CONNECTED = 2
    const val OFFER = 3
    const val ACCEPTED = 4
    const val PATH = 5
    const val PEER_NETWORK = 6
    const val PROGRESS = 7
    const val WAITING = 8
    const val VIA_RELAY = 9
    const val RECONNECTING = 10
    const val FILE_DONE = 11
    const val TEXT = 12
    const val WARNING = 13
    const val OTHER_DEVICE_TRIED = 14
    const val RELEASED = 15

    /** What the other device calls itself, in the text. Anybody can claim any name. */
    const val PEER = 16
    const val LEFT = 17

    /** Held to this phone's own networks, and the other device can only be reached beyond them. */
    const val ONLY_FAR = 18
    const val DONE = 20
    const val FAILED = 21

    // Nearby. A sender gets the list (one line for each device: id, a tab, name);
    // both sides get the code, then the ticket (receiver) or the word that it
    // was handed over (sender), or the reason why this request ended. With the code,
    // a is the place in the list of trusted devices, counted from 1, or 0.
    const val NEAR_LIST = 30
    const val NEAR_CODE = 31
    const val NEAR_TICKET = 32
    const val NEAR_SENT = 33
    const val NEAR_ENDED = 34
    const val NEAR_CLOSED = 35

    const val DECLINED = 1L
    const val CANCELLED = 2L
    const val STOPPED = 3L
    const val VERIFY = 4L
    const val FAILURE = 5L
    const val LOST = 6L
    const val BUSY = 7L
    const val RELEASED_FAILURE = 8L

    init {
        System.loadLibrary("srsendd_android")
    }

    @JvmStatic external fun init(context: Context): Boolean

    @JvmStatic external fun version(): String?

    @JvmStatic
    external fun startSend(
        callback: Listener,
        opener: Opener,
        paths: Array<String>,
        sizes: LongArray,
        mtimes: LongArray,
        text: String?,
    ): Long

    @JvmStatic
    external fun startReceive(callback: Listener, ticket: String, out: String, data: String): Long

    /** What this device calls itself in the transfers that start from now on. The other side sees it. */
    @JvmStatic external fun deviceName(name: String?)

    @JvmStatic external fun answer(handle: Long, accept: Boolean)

    @JvmStatic external fun stop(handle: Long)

    /**
     * While it is held a transfer uses only the networks this phone is on itself, a Wi-Fi or a hotspot:
     * no data through the relay, over mobile data or through a VPN. The engine stays connected to the relay. It is not over, and says [ONLY_FAR] when that is not enough.
     */
    @JvmStatic external fun hold(handle: Long, held: Boolean)

    /** A sender takes the transfer back from the device that holds it. */
    @JvmStatic external fun release(handle: Long)

    @JvmStatic external fun networkChanged()

    /**
     * The networks this phone is on itself, a Wi-Fi or its own hotspot, as `address/prefix` with commas
     * between, see [Link.own]. A held transfer uses nothing else.
     */
    @JvmStatic external fun networks(list: String)

    /** Nearby, receiver: announces this device on the local network until [nearStop]. [known]: the secrets of the trusted devices. */
    @JvmStatic external fun nearVisible(callback: Listener, known: Array<ByteArray>): Long

    /** Nearby, sender: looks for receivers on the local network until [nearStop]. [known]: the secrets of the trusted devices. */
    @JvmStatic external fun nearFind(callback: Listener, known: Array<ByteArray>): Long

    /** Nearby, sender: the person tapped this device. */
    @JvmStatic external fun nearAsk(handle: Long, id: String)

    /** Nearby, sender: the codes are the same and the ticket is handed over, or (null) they differ. */
    @JvmStatic external fun nearAnswer(handle: Long, ticket: String?)

    @JvmStatic external fun nearStop(handle: Long)
}
