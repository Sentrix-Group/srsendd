package id.sentrixgroup.srsendd

import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.NetworkInfo
import android.net.wifi.WifiManager
import android.net.wifi.p2p.WifiP2pConfig
import android.net.wifi.p2p.WifiP2pGroup
import android.net.wifi.p2p.WifiP2pManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.net.Inet4Address
import java.net.NetworkInterface
import java.nio.ByteBuffer

/** Both are in the same network. */
internal fun sameNet(a: ByteArray, b: ByteArray, prefix: Int): Boolean {
    if (a.size != 4 || b.size != 4 || prefix !in 1..32) return false
    val mask = -1 shl (32 - prefix)
    return ByteBuffer.wrap(a).int and mask == ByteBuffer.wrap(b).int and mask
}

/**
 * The calls of Android's Wi-Fi Direct, and nothing else. All on the main thread.
 * The app asks for the permissions before; without them the system says no, which is an answer too.
 */
@SuppressLint("MissingPermission")
class DirectWifi(private val context: Context, private val group: DirectGroup) : DirectAir {
    override var onEvent: (DirectAir.Event) -> Unit = {}

    private val handler = Handler(Looper.getMainLooper())
    private val manager: WifiP2pManager? = context.getSystemService(WifiP2pManager::class.java)
    private val wifi = context.getSystemService(WifiManager::class.java)
    private val prefs = context.getSharedPreferences("direct", Context.MODE_PRIVATE)
    internal var channel: WifiP2pManager.Channel? = null
    private var listening = false
    private var shut = false
    private var joins = 0
    private var broke = false
    private var cancelledAt = 0L
    private var lastOwn: Inet4Address? = null
    private var ownSince = 0L

    /** Goes up when a round begins or is cleared away: what an earlier step still had to ask is dropped. */
    private var turn = 0

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.action) {
                WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION -> {
                    look()
                    @Suppress("DEPRECATION")
                    val state = intent.getParcelableExtra<NetworkInfo>(WifiP2pManager.EXTRA_NETWORK_INFO)?.detailedState
                    // A cancelled one says the same, and that was asked for.
                    @Suppress("DEPRECATION")
                    if (state == NetworkInfo.DetailedState.FAILED && SystemClock.elapsedRealtime() - cancelledAt > 1500) {
                        broke = true
                        onEvent(DirectAir.Event.Broke)
                    }
                }
                WifiManager.WIFI_STATE_CHANGED_ACTION -> if (wifi?.isWifiEnabled != true) onEvent(DirectAir.Event.WifiOff)
            }
        }
    }

    /** Some makers hold broadcasts back with the screen off, so it also looks by itself. */
    private val poll = object : Runnable {
        override fun run() {
            look()
            handler.postDelayed(this, 2000)
        }
    }

    private fun look() {
        val c = channel ?: return
        manager?.requestConnectionInfo(c) { info ->
            if (!shut && info != null) onEvent(if (info.groupFormed) DirectAir.Event.Connected else DirectAir.Event.Lost)
        }
    }

    private fun listener(done: (DirectReason?) -> Unit) = object : WifiP2pManager.ActionListener {
        override fun onSuccess() {
            if (!shut) done(null)
        }

        override fun onFailure(reason: Int) {
            if (shut) return
            done(
                when (reason) {
                    WifiP2pManager.P2P_UNSUPPORTED -> DirectReason.NoDirect
                    WifiP2pManager.BUSY -> DirectReason.Busy
                    else -> DirectReason.System
                },
            )
        }
    }

    /** Asks one after the other, whatever each one answers. One that never answers is left behind. */
    private fun all(calls: List<(WifiP2pManager.ActionListener) -> Unit>, then: () -> Unit) {
        val call = calls.firstOrNull() ?: return then()
        var over = false
        val next = {
            if (!over && !shut) {
                over = true
                all(calls.drop(1), then)
            }
        }
        handler.postDelayed({ next() }, 2000)
        try {
            call(listener { next() })
        } catch (_: RuntimeException) {
            next()
        }
    }

    /** What an unfinished join leaves behind. */
    private fun quiet(m: WifiP2pManager, c: WifiP2pManager.Channel): List<(WifiP2pManager.ActionListener) -> Unit> = listOf(
        { m.stopPeerDiscovery(c, it) },
        { m.cancelConnect(c, it) },
    )

    private fun groupNow(m: WifiP2pManager, c: WifiP2pManager.Channel, done: (WifiP2pGroup?) -> Unit) =
        m.requestGroupInfo(c) { if (!shut) done(it) }

    /** Takes the group down and looks until it has been away three times: one that was still coming up is caught too. */
    private fun remove(m: WifiP2pManager, c: WifiP2pManager.Channel, away: Int, left: Int, done: (DirectReason?) -> Unit) {
        groupNow(m, c) { group ->
            when {
                group == null && away >= 2 -> {
                    prefs.edit().putBoolean(OURS, false).commit()
                    done(null)
                }
                left == 0 -> done(DirectReason.Remains)
                else -> {
                    if (group != null) m.removeGroup(c, null)
                    handler.postDelayed({ if (!shut) remove(m, c, if (group == null) away + 1 else 0, left - 1, done) }, 500)
                }
            }
        }
    }

    override fun clean(done: (DirectReason?) -> Unit) {
        val m = manager
        if (m == null || !context.packageManager.hasSystemFeature(PackageManager.FEATURE_WIFI_DIRECT)) return done(DirectReason.NoDirect)
        if (wifi?.isWifiEnabled != true) return done(DirectReason.WifiOff)
        val c = channel ?: m.initialize(context, Looper.getMainLooper()) { channel = null } ?: return done(DirectReason.NoDirect)
        channel = c
        turn++
        joins = 0
        lastOwn = null
        ownSince = 0
        broke = false
        if (!listening) {
            listening = true
            context.registerReceiver(
                receiver,
                IntentFilter(WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION).apply { addAction(WifiManager.WIFI_STATE_CHANGED_ACTION) },
            )
            handler.postDelayed(poll, 2000)
        }
        groupNow(m, c) { group ->
            when {
                group == null -> all(quiet(m, c)) {
                    prefs.edit().putBoolean(OURS, false).commit()
                    done(null)
                }
                !prefs.getBoolean(OURS, false) -> done(DirectReason.InUse)
                else -> all(quiet(m, c)) { remove(m, c, 0, 20, done) }
            }
        }
    }

    /** Written before the group is there, so that it is known after a crash too. */
    private fun ours() {
        if (!prefs.getBoolean(OURS, false)) prefs.edit().putBoolean(OURS, true).commit()
    }

    private fun ready(done: (DirectReason?) -> Unit, block: (WifiP2pManager, WifiP2pManager.Channel) -> Unit) {
        val c = channel
        if (manager == null || c == null) done(DirectReason.System) else block(manager, c)
    }

    private fun config(freq: Int) = WifiP2pConfig.Builder().setNetworkName(group.name).setPassphrase(group.pass).enablePersistentMode(false)
        .apply { if (freq > 0) setGroupOperatingFrequency(freq) }
        .build()

    override fun create(done: (DirectReason?) -> Unit) = ready(done) { m, c ->
        ours()
        m.createGroup(c, config(0), listener(done))
    }

    override fun join(retry: Boolean, done: (DirectReason?) -> Unit) = ready(done) { m, c ->
        ours()
        val now = turn
        // One channel is scanned much faster than all. After two times it may have moved.
        val freq = if (joins++ < 2) group.freq else 0
        val over = broke
        broke = false
        if (retry && !over) {
            cancelledAt = SystemClock.elapsedRealtime()
            all(listOf { m.cancelConnect(c, it) }) { guarded(now, done) { m.connect(c, config(freq), listener(done)) } }
        } else {
            m.connect(c, config(freq), listener(done))
        }
    }

    /** For calls that come later than the caller can catch. */
    private fun guarded(of: Int, done: (DirectReason?) -> Unit, block: () -> Unit) {
        if (of != turn) return
        try {
            block()
        } catch (_: SecurityException) {
            done(DirectReason.Refused)
        } catch (_: RuntimeException) {
            done(DirectReason.System)
        }
    }

    override fun address(done: (DirectNet?) -> Unit) {
        val m = manager
        val c = channel
        if (m == null || c == null) return done(null)
        m.requestConnectionInfo(c) { info ->
            if (shut) return@requestConnectionInfo
            if (info == null || !info.groupFormed) return@requestConnectionInfo done(null)
            if (!info.isGroupOwner) return@requestConnectionInfo done((info.groupOwnerAddress as? Inet4Address)?.let(::netOf))
            if (ownSince == 0L) ownSince = SystemClock.elapsedRealtime()
            groupNow(m, c) { group ->
                val net = group?.`interface`?.let { ownNet(it, group.frequency.coerceAtLeast(0)) }
                // Twice the same: right after the start it may still change.
                val steady = net != null && net.mine == lastOwn
                lastOwn = net?.mine
                if (!steady && SystemClock.elapsedRealtime() - ownSince > OWN_ADDRESS) onEvent(DirectAir.Event.NoAddress)
                done(net.takeIf { steady })
            }
        }
    }

    /** Our group: the address that its network card really has. Android 12 now and then leaves that card switched off. */
    private fun ownNet(card: String, freq: Int): DirectNet? = runCatching {
        NetworkInterface.getByName(card)?.takeIf { it.isUp }?.interfaceAddresses?.firstNotNullOfOrNull { at ->
            (at.address as? Inet4Address)?.let { DirectNet(it, it, card, true, freq) }
        }
    }.getOrNull()

    /** The address of this phone in the network of the group owner, from the system and never written here. */
    private fun netOf(owner: Inet4Address): DirectNet? = runCatching {
        NetworkInterface.getNetworkInterfaces().asSequence()
            .filter { it.isUp }
            .flatMap { card -> card.interfaceAddresses.asSequence().map { card.name to it } }
            .mapNotNull { (card, at) ->
                val mine = at.address as? Inet4Address ?: return@mapNotNull null
                if (mine != owner && sameNet(mine.address, owner.address, at.networkPrefixLength.toInt())) DirectNet(mine, owner, card, false) else null
            }
            // The home network may use the same numbers.
            .sortedBy { !it.card.contains("p2p") }
            .firstOrNull()
    }.getOrNull()

    override fun close(done: (DirectReason?) -> Unit) {
        turn++
        val now = turn
        val m = manager
        val c = channel
        if (m == null || c == null) return done(null)
        all(quiet(m, c)) { guarded(now, done) { remove(m, c, 0, 20, done) } }
    }

    override fun shut() {
        if (shut) return
        shut = true
        handler.removeCallbacks(poll)
        if (listening) runCatching { context.unregisterReceiver(receiver) }
        channel?.close()
        channel = null
    }

    companion object {
        private const val OURS = "ours"

        /** Measured on emulators: the address is there after half a second to a second. */
        private const val OWN_ADDRESS = 5_000L

        /** The link on the main thread of this phone. */
        fun link(context: Context, group: DirectGroup, host: Boolean, onReady: (DirectNet) -> Unit, onEnd: (DirectReason?) -> Unit): DirectLink {
            val handler = Handler(Looper.getMainLooper())
            val later = { millis: Long, block: () -> Unit ->
                val run = Runnable(block)
                handler.postDelayed(run, millis)
                val cancel = { handler.removeCallbacks(run) }
                cancel
            }
            return DirectLink(DirectWifi(context.applicationContext, group), host, later, onReady, onEnd)
        }
    }
}
