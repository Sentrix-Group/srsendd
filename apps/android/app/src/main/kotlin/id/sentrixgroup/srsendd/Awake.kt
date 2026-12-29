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
 * Keeps the phone and its Wi-Fi awake while data moves, and only then: with
 * the screen off Android slows both down. Every hold ends by itself after
 * [LIMIT]. Only moving data renews it, so it cannot stay on by mistake.
 */
object Awake {
    const val LIMIT = 30_000L

    /** Data that keeps moving renews the hold this often, not with every event. */
    const val RENEW = 5_000L

    /** What is held. A test gives its own. */
    interface Locks {
        fun hold(millis: Long)

        fun release()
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

    private var heldAt = 0L
    private var cancel: (() -> Unit)? = null

    fun init(context: Context) {
        locks = SystemLocks(context.applicationContext)
    }

    /** Bytes moved just now. */
    fun moved() {
        val now = clock()
        if (on && now - heldAt < RENEW) return
        heldAt = now
        locks?.hold(LIMIT)
        on = true
        cancel?.invoke()
        cancel = later(LIMIT) { release() }
    }

    /** The transfer ended, or it waits for the other device. */
    fun release() {
        cancel?.invoke()
        cancel = null
        if (!on) return
        on = false
        locks?.release()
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
