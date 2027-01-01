package id.sentrixgroup.srsendd.trial

import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.MacAddress
import android.net.NetworkInfo
import android.net.wifi.WifiManager
import android.net.wifi.WpsInfo
import android.net.wifi.p2p.WifiP2pConfig
import android.net.wifi.p2p.WifiP2pDevice
import android.net.wifi.p2p.WifiP2pGroup
import android.net.wifi.p2p.WifiP2pManager
import android.net.wifi.p2p.nsd.WifiP2pDnsSdServiceInfo
import android.net.wifi.p2p.nsd.WifiP2pDnsSdServiceRequest
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.net.Inet4Address
import java.net.NetworkInterface

/**
 * The calls of Android's Wi-Fi Direct, and nothing else. All on the main thread.
 * The app asks for the permissions before; without them the system says no, which is an answer too.
 */
@SuppressLint("MissingPermission")
class DirectWifi(
    private val context: Context,
    /** B: the group to make or to join. */
    private val ticket: Ticket?,
    /** C: what this phone is called in the list, and the token it shows there. */
    private val name: String,
    private val token: ByteArray,
    /** C: the devices in the list, by token. */
    private val onList: (Map<String, String>) -> Unit,
) : Wifi {
    override var onEvent: (Event) -> Unit = {}

    private val handler = Handler(Looper.getMainLooper())
    private val manager: WifiP2pManager? = context.getSystemService(WifiP2pManager::class.java)
    private val wifi = context.getSystemService(WifiManager::class.java)
    private val prefs = context.getSharedPreferences("trial", Context.MODE_PRIVATE)
    private var channel: WifiP2pManager.Channel? = null
    private var listening = false
    private var shut = false

    /** Token to the name and the Wi-Fi Direct address of the device. */
    private val found = LinkedHashMap<String, Pair<String, String>>()
    private var invited: String? = null
    private var wasInvited = false

    /** The channel of the first group: the next ones are made there, where the other phone looks. */
    private var freq = ticket?.freq ?: 0
    private var groupMissing = false
    private var joins = 0
    private var broke = false
    private var cancelledAt = 0L

    /** C: only numbers, for the result. */
    var air = Air()
        private set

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
                    if (state == NetworkInfo.DetailedState.FAILED && SystemClock.elapsedRealtime() - cancelledAt > 1500) {
                        broke = true
                        onEvent(Event.Broke)
                    }
                }
                WifiP2pManager.WIFI_P2P_PEERS_CHANGED_ACTION -> lookAtInvited()
                WifiManager.WIFI_STATE_CHANGED_ACTION -> if (!wifi.isWifiEnabled) onEvent(Event.WifiOff)
            }
        }
    }

    /** Some makers hold broadcasts back with the screen off, so it also looks by itself. */
    private val poll = object : Runnable {
        override fun run() {
            look()
            lookAtInvited()
            if (ticket == null) lookAround()
            handler.postDelayed(this, 2000)
        }
    }

    private fun look() {
        val c = channel ?: return
        manager?.requestConnectionInfo(c) { info ->
            if (!shut && info != null) onEvent(if (info.groupFormed) Event.Connected else Event.Lost)
        }
    }

    /** Whether other devices are there at all, and whether the system is searching: this tells our fault from the radio's. */
    private fun lookAround() {
        val c = channel ?: return
        runCatching {
            manager?.requestPeers(c) { if (!shut) air = air.copy(devices = maxOf(air.devices, it.deviceList.size)) }
            manager?.requestDiscoveryState(c) { state ->
                if (!shut) air = air.copy(looks = air.looks + 1, searching = air.searching + if (state == WifiP2pManager.WIFI_P2P_DISCOVERY_STARTED) 1 else 0)
            }
        }
    }

    private fun lookAtInvited() {
        val address = invited ?: return
        val c = channel ?: return
        runCatching {
            manager?.requestPeers(c) { peers ->
                if (shut || invited != address) return@requestPeers
                when (peers.deviceList.firstOrNull { it.deviceAddress == address }?.status) {
                    WifiP2pDevice.INVITED -> wasInvited = true
                    WifiP2pDevice.AVAILABLE, WifiP2pDevice.FAILED -> if (wasInvited) onEvent(Event.Declined)
                }
            }
        }
    }

    private fun failure(reason: Int): Fail = when (reason) {
        WifiP2pManager.P2P_UNSUPPORTED -> Fail(Reason.NoDirect)
        WifiP2pManager.BUSY -> Fail(Reason.Busy)
        WifiP2pManager.NO_SERVICE_REQUESTS -> Fail(Reason.System, "NO_SERVICE_REQUESTS")
        WifiP2pManager.ERROR -> Fail(Reason.System)
        else -> Fail(Reason.System, "kode $reason")
    }

    private fun listener(done: (Fail?) -> Unit) = object : WifiP2pManager.ActionListener {
        override fun onSuccess() {
            if (!shut) done(null)
        }

        override fun onFailure(reason: Int) {
            if (!shut) done(failure(reason))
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
        } catch (_: Exception) {
            next()
        }
    }

    /** What a search, a service or an invitation leaves behind. */
    private fun quiet(m: WifiP2pManager, c: WifiP2pManager.Channel): List<(WifiP2pManager.ActionListener) -> Unit> = listOf(
        { m.clearLocalServices(c, it) },
        { m.clearServiceRequests(c, it) },
        { m.stopPeerDiscovery(c, it) },
        { m.cancelConnect(c, it) },
    )

    private fun groupNow(m: WifiP2pManager, c: WifiP2pManager.Channel, done: (WifiP2pGroup?) -> Unit) =
        m.requestGroupInfo(c) { if (!shut) done(it) }

    /** Takes the group down and looks until it has been away three times: one that was still coming up is caught too. */
    private fun remove(m: WifiP2pManager, c: WifiP2pManager.Channel, away: Int, left: Int, done: (Fail?) -> Unit) {
        groupNow(m, c) { group ->
            when {
                group == null && away >= 2 -> done(null)
                left == 0 -> done(Fail(Reason.Remains))
                else -> {
                    if (group != null) m.removeGroup(c, null)
                    handler.postDelayed({ if (!shut) remove(m, c, if (group == null) away + 1 else 0, left - 1, done) }, 500)
                }
            }
        }
    }

    override fun clean(done: (Fail?) -> Unit) {
        val m = manager
        if (m == null || !context.packageManager.hasSystemFeature(PackageManager.FEATURE_WIFI_DIRECT)) return done(Fail(Reason.NoDirect))
        if (!wifi.isWifiEnabled) return done(Fail(Reason.WifiOff))
        val c = channel ?: m.initialize(context, Looper.getMainLooper()) { channel = null } ?: return done(Fail(Reason.NoDirect))
        channel = c
        turn++
        found.clear()
        invited = null
        joins = 0
        lastOwn = null
        ownSince = 0
        blind = TestDoor.blind(context)
        otherAddress = false
        broke = false
        air = Air()
        if (!listening) {
            listening = true
            context.registerReceiver(
                receiver,
                IntentFilter(WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION).apply {
                    addAction(WifiP2pManager.WIFI_P2P_PEERS_CHANGED_ACTION)
                    addAction(WifiManager.WIFI_STATE_CHANGED_ACTION)
                },
            )
            handler.postDelayed(poll, 2000)
        }
        groupNow(m, c) { group ->
            when {
                group == null -> all(quiet(m, c)) { done(null) }
                // A screen on a TV, a printer: not ours to end.
                !prefs.getBoolean(OURS, false) -> done(Fail(Reason.InUse))
                else -> all(quiet(m, c)) { remove(m, c, 0, 20) { fail -> gone(fail, done) } }
            }
        }
    }

    private fun gone(fail: Fail?, done: (Fail?) -> Unit) {
        if (fail == null) prefs.edit().putBoolean(OURS, false).commit()
        done(fail)
    }

    /** Written before the group is there, so that it is known after a crash too. */
    private fun ours() {
        if (!prefs.getBoolean(OURS, false)) prefs.edit().putBoolean(OURS, true).commit()
    }

    private fun ready(done: (Fail?) -> Unit, block: (WifiP2pManager, WifiP2pManager.Channel) -> Unit) {
        val c = channel
        if (manager == null || c == null) done(Fail(Reason.System, "kanal ditutup")) else block(manager, c)
    }

    private fun config(t: Ticket, freq: Int) = WifiP2pConfig.Builder().setNetworkName(t.name).setPassphrase(t.pass).enablePersistentMode(false)
        .apply { if (freq > 0) setGroupOperatingFrequency(freq) }
        .build()

    override fun create(done: (Fail?) -> Unit) = ready(done) { m, c ->
        ours()
        // No group came on that channel: the system chooses.
        if (groupMissing) freq = 0
        groupMissing = true
        m.createGroup(c, config(ticket!!, freq), listener(done))
    }

    override fun join(retry: Boolean, done: (Fail?) -> Unit) = ready(done) { m, c ->
        ours()
        val now = turn
        // One channel is scanned much faster than all. After two times it may have moved.
        val at = if (joins++ < 2) freq else 0
        val connect = { m.connect(c, config(ticket!!, at), listener(done)) }
        val over = broke
        broke = false
        if (retry && !over) cancelledAt = SystemClock.elapsedRealtime()
        if (retry && !over) all(listOf { m.cancelConnect(c, it) }) { guarded(now, done, connect) } else connect()
    }

    /** For calls that come later than the runner can catch. */
    private fun guarded(of: Int, done: (Fail?) -> Unit, block: () -> Unit) {
        if (of != turn) return
        try {
            block()
        } catch (e: Exception) {
            done(failOf(e))
        }
    }

    override fun announce(done: (Fail?) -> Unit) = ready(done) { m, c ->
        val now = turn
        val info = WifiP2pDnsSdServiceInfo.newInstance("srstrial-" + token.hex().take(6), TYPE, mapOf("t" to token.hex(), "n" to name))
        m.addLocalService(
            c,
            info,
            listener { fail -> if (fail != null) done(fail) else guarded(now, done) { m.discoverPeers(c, listener(done)) } },
        )
    }

    /** Refused while an invitation is being answered, which is right: it would break that off. */
    override fun listen() = ready({}) { m, c -> m.discoverPeers(c, null) }

    private var asked = -1

    override fun search(done: (Fail?) -> Unit) = ready(done) { m, c ->
        m.setDnsSdResponseListeners(c, { _, _, _ -> air = air.copy(answers = air.answers + 1) }) { domain, record, device ->
            val id = record["t"]
            if (!shut && domain.contains("_srstrial", ignoreCase = true) && id != null && unhex(id)?.size == 16 && (id in found || found.size < 20)) {
                found[id] = shownName(record["n"]) to device.deviceAddress
                onList(found.mapValues { it.value.first })
                onEvent(Event.Seen(found.keys.toSet()))
            }
        }
        val now = turn
        // Once for a round: to clear it again and again breaks off what the system is asking just then.
        // For all services: a request for one type brings only its name, never the text with the token.
        val request = WifiP2pDnsSdServiceRequest.newInstance()
        all(if (asked == turn) emptyList() else listOf({ m.clearServiceRequests(c, it) }, { m.addServiceRequest(c, request, it) })) {
            asked = now
            guarded(now, done) { m.discoverServices(c, listener(done)) }
        }
    }

    /** Up to Android 12 the builder wants a network name, which an invitation does not have. Then the system remembers the group. */
    private fun invitation(address: String): WifiP2pConfig = try {
        WifiP2pConfig.Builder().setDeviceAddress(MacAddress.fromString(address)).enablePersistentMode(false).build()
    } catch (_: IllegalStateException) {
        WifiP2pConfig().apply {
            deviceAddress = address
            wps.setup = WpsInfo.PBC
        }
    }

    override fun invite(id: String, retry: Boolean, done: (Fail?) -> Unit) = ready(done) { m, c ->
        val address = found[id]?.second ?: return@ready done(Fail(Reason.Lost))
        ours()
        invited = address
        wasInvited = false
        val config = invitation(address)
        val now = turn
        val end = SystemClock.elapsedRealtime() + 15_000
        var searched = false
        // The system refuses a device that it has just lost sight of: wait until it is there again.
        fun whenSeen() {
            if (shut || turn != now || invited != address) return
            m.requestPeers(c) { peers ->
                if (shut || turn != now || invited != address) return@requestPeers
                when {
                    peers.deviceList.any { it.deviceAddress == address } -> guarded(now, done) { m.connect(c, config, listener(done)) }
                    SystemClock.elapsedRealtime() > end -> done(Fail(Reason.Away))
                    else -> {
                        if (!searched) m.discoverPeers(c, null)
                        searched = true
                        handler.postDelayed({ guarded(now, done, ::whenSeen) }, 500)
                    }
                }
            }
        }
        whenSeen()
    }

    override fun address(done: (Net?) -> Unit) {
        val c = channel ?: return done(null)
        // Also the one that came by an invitation: it was not there when this round began.
        ours()
        invited = null
        manager!!.requestConnectionInfo(c) { info ->
            if (shut) return@requestConnectionInfo
            val owner = info?.takeIf { it.groupFormed }?.groupOwnerAddress as? Inet4Address
            if (info == null || !info.groupFormed) return@requestConnectionInfo done(null)
            if (!info.isGroupOwner) return@requestConnectionInfo done(owner?.let(::netOf))
            if (ownSince == 0L) ownSince = SystemClock.elapsedRealtime()
            groupNow(manager, c) { group ->
                val at = group?.frequency?.takeIf { it > 0 } ?: 0
                val net = group?.`interface`?.let { ownNet(it, at) }.takeUnless { blind }
                // Twice the same: right after the start it may still change.
                val steady = net != null && net.mine == lastOwn
                lastOwn = net?.mine
                if (!steady) {
                    if (SystemClock.elapsedRealtime() - ownSince > OWN_ADDRESS) {
                        onEvent(Event.NoAddress(shape(group?.`interface`, owner != null)))
                    }
                    return@groupNow done(null)
                }
                otherAddress = owner != null && net!!.mine != owner
                groupMissing = false
                freq = at
                done(net)
            }
        }
    }

    private var ownSince = 0L
    private var blind = false

    /** Whether the system names the address of the group at all, asked while it is in use. */
    fun named(done: (Boolean) -> Unit) {
        val c = channel ?: return
        runCatching { manager?.requestConnectionInfo(c) { if (!shut) done(it?.groupOwnerAddress != null) } }
    }

    /** What the network cards look like, in counts only: for the result when there is no address. */
    private fun shape(card: String?, named: Boolean): String = runCatching {
        val all = NetworkInterface.getNetworkInterfaces().asSequence().filter { it.name.contains("p2p") }.toList()
        val own = card?.let(NetworkInterface::getByName)
        val ip4 = own?.interfaceAddresses?.count { it.address is Inet4Address } ?: 0
        val state = if (card == null) "tanpa nama" else if (own == null) "tidak ada" else if (own.isUp) "hidup" else "mati"
        "kartu grup $state, IPv4 $ip4, kartu p2p ${all.size}, alamat menurut sistem ${if (named) "ada" else "tidak ada"}"
    }.getOrElse { it.javaClass.simpleName }

    private var lastOwn: Inet4Address? = null

    /** The system named another address for our group than the one it has. Android 12 does that after a few groups. */
    var otherAddress = false
        private set

    /** Our group: the address that its network card really has. */
    private fun ownNet(card: String, freq: Int): Net? = runCatching {
        NetworkInterface.getByName(card)?.takeIf { it.isUp }?.interfaceAddresses?.firstNotNullOfOrNull { at ->
            (at.address as? Inet4Address)?.let { Net(it, it, at.networkPrefixLength.toInt(), true, freq) }
        }
    }.getOrNull()

    /** The address of this phone in the network of the group owner, from the system and never written here. */
    private fun netOf(owner: Inet4Address): Net? = runCatching {
        NetworkInterface.getNetworkInterfaces().asSequence()
            .filter { it.isUp }
            .flatMap { card -> card.interfaceAddresses.asSequence().map { card.name to it } }
            .mapNotNull { (card, at) ->
                val mine = at.address as? Inet4Address ?: return@mapNotNull null
                val prefix = at.networkPrefixLength.toInt()
                if (mine != owner && sameNet(mine.address, owner.address, prefix)) card to Net(mine, owner, prefix, false) else null
            }
            // The home network may use the same numbers.
            .sortedBy { !it.first.contains("p2p") }
            .firstOrNull()?.second
    }.getOrNull()

    /** Which band the group uses, for the result. */
    fun band(done: (String) -> Unit) {
        val c = channel ?: return
        runCatching {
            manager?.requestGroupInfo(c) { group ->
                val at = group?.frequency ?: 0
                if (at > 0) done(if (at < 3000) "2,4 GHz" else if (at < 5925) "5 GHz" else "6 GHz")
            }
        }
    }

    override fun close(group: Boolean, done: (Fail?) -> Unit) {
        turn++
        invited = null
        val now = turn
        val m = manager
        val c = channel
        if (m == null || c == null) return done(null)
        all(quiet(m, c)) {
            if (group) guarded(now, done) { remove(m, c, 0, 20) { fail -> gone(fail, done) } } else done(null)
        }
    }

    override fun shut() {
        if (shut) return
        shut = true
        handler.removeCallbacks(poll)
        if (listening) runCatching { context.unregisterReceiver(receiver) }
        channel?.close()
        channel = null
    }

    private companion object {
        const val OURS = "ours"

        /** Measured: the address is there after half a second to a second. */
        const val OWN_ADDRESS = 5_000L
        const val TYPE = "_srstrial._tcp"
    }
}
