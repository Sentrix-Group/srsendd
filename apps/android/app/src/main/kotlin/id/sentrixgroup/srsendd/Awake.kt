package id.sentrixgroup.srsendd

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView

/**
 * Keeps the phone and its Wi-Fi awake while data moves and while a lost
 * connection is tried again: with the screen off Android slows both down. The
 * end of the last transfer that needs it lets go. Should no end come, a hold
 * ends after [WAIT].
 */
object Awake {
    /** The screen stays on this long after the last byte. */
    const val LIMIT = 30_000L

    /** A little more than the time a transfer waits for the other device. */
    const val WAIT = Session.CONTINUE_WINDOW_MS + 60_000L

    /** Data that keeps moving renews the hold this often, not with every event. */
    const val RENEW = 5_000L

    /** What is held. A test gives its own. */
    interface Locks {
        fun hold(millis: Long)

        fun release()

        /** Lets the Wi-Fi hear what is said to everybody on the network, or stops that. */
        fun hear(on: Boolean) {}
    }

    internal var locks: Locks? = null
    internal var clock: () -> Long = { SystemClock.elapsedRealtime() }

    /** Runs the block after so many milliseconds, unless what it returns is called first. */
    internal var later: (Long, () -> Unit) -> (() -> Unit) = { millis, block ->
        val handler = Handler(Looper.getMainLooper())
        val run = Runnable { block() }
        handler.postDelayed(run, millis)
        val cancel = { handler.removeCallbacks(run) }
        cancel
    }

    /** Data is moving. The transfer page keeps the screen on meanwhile. */
    var on by mutableStateOf(false)
        private set

    /** The locks are taken. */
    internal var held = false
        private set

    /** The transfers that need the locks. */
    private val users = HashSet<Session>()

    /**
     * The transfers that lost their connection and look for the other device on
     * this network. Android drops what is said to everybody unless the app asks
     * for it, and that costs battery: only while one of them looks.
     */
    private val seekers = HashSet<Session>()

    /** The Wi-Fi hears what is said to everybody. */
    internal var hearing = false
        private set
    private var cancelHear: (() -> Unit)? = null

    private var heldAt = 0L
    private var cancelHold: (() -> Unit)? = null
    private var cancelScreen: (() -> Unit)? = null

    fun init(context: Context) {
        locks = SystemLocks(context.applicationContext)
    }

    /** Bytes of [who] moved just now. */
    fun moved(who: Session) {
        users += who
        found(who)
        val now = clock()
        if (on && now - heldAt < RENEW) return
        heldAt = now
        hold()
        on = true
        cancelScreen?.invoke()
        cancelScreen = later(LIMIT) { screenMayGoOff() }
    }

    /** The connection was lost and the transfer can still go on by itself. The screen may go off. */
    fun waiting(who: Session) {
        users += who
        screenMayGoOff()
        hold()
        // The end of the hold ends this too.
        seekers += who
        hear()
    }

    /** [who] has no connection yet and looks for the other device on this network, for at most [WAIT]. */
    fun looking(who: Session) {
        seekers += who
        cancelHear?.invoke()
        cancelHear = later(WAIT) {
            seekers.clear()
            hear()
        }
        hear()
    }

    /** [who] has its connection again, or ended. */
    private fun found(who: Session) {
        if (seekers.remove(who)) hear()
    }

    private fun hear() {
        val on = seekers.isNotEmpty()
        if (!on) {
            cancelHear?.invoke()
            cancelHear = null
        }
        if (hearing == on) return
        hearing = on
        locks?.hear(on)
    }

    /**
     * [who] ended, or nobody is connected to it yet. Another transfer that needs the locks keeps them.
     * One that is not [over] may still look for the other device.
     */
    fun release(who: Session, over: Boolean = true) {
        if (over) found(who)
        users -= who
        if (users.isEmpty()) release(all = false)
    }

    /** Lets go, whoever needed it. */
    fun release() = release(all = true)

    private fun release(all: Boolean) {
        if (all) {
            seekers.clear()
            hear()
        }
        users.clear()
        screenMayGoOff()
        cancelHold?.invoke()
        cancelHold = null
        if (!held) return
        held = false
        locks?.release()
    }

    private fun hold() {
        locks?.hold(WAIT)
        held = true
        cancelHold?.invoke()
        cancelHold = later(WAIT) { release() }
    }

    private fun screenMayGoOff() {
        cancelScreen?.invoke()
        cancelScreen = null
        on = false
    }
}

/** The locks of the system. The wake lock also ends by itself after the time it was given. */
internal class SystemLocks(context: Context) : Awake.Locks {
    private val wake = context.getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "srsendd:transfer").apply { setReferenceCounted(false) }

    // From Android 14 this mode is turned into the low latency one, which does nothing while the screen is off.
    @Suppress("DEPRECATION")
    private val wifi = if (Build.VERSION.SDK_INT >= 34) {
        null
    } else {
        context.getSystemService(WifiManager::class.java)
            ?.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "srsendd:transfer")?.apply { setReferenceCounted(false) }
    }

    private val multicast = context.getSystemService(WifiManager::class.java)
        ?.createMulticastLock("srsendd:again")?.apply { setReferenceCounted(false) }

    /** Whether the Wi-Fi hears what is said to everybody on the network. */
    val hears: Boolean get() = multicast?.isHeld == true

    /** Whether the wake lock is held, and the Wi-Fi lock where there is one. */
    val held: Pair<Boolean, Boolean?> get() = wake.isHeld to wifi?.isHeld

    override fun hold(millis: Long) {
        runCatching { wake.acquire(millis) }
        runCatching { wifi?.acquire() }
    }

    override fun release() {
        runCatching { if (wake.isHeld) wake.release() }
        runCatching { if (wifi?.isHeld == true) wifi.release() }
    }

    override fun hear(on: Boolean) {
        runCatching { if (on) multicast?.acquire() else if (multicast?.isHeld == true) multicast.release() }
    }
}

/** The screen does not lock by itself while [on]. The power button still locks it. */
@Composable
fun KeepScreenOn(on: Boolean) {
    val view = LocalView.current
    DisposableEffect(on) {
        view.keepScreenOn = on
        onDispose { view.keepScreenOn = false }
    }
}
