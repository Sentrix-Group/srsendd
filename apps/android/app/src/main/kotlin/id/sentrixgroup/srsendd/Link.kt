package id.sentrixgroup.srsendd

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.net.Inet4Address
import java.net.NetworkInterface

/** Why a transfer in progress lost its connection, as the person should be told. */
enum class Lost {
    /** The phone has no network at all: only the phone's settings can help. */
    NoNetwork,

    /** The phone is on a network without internet, such as a hotspot: the other device is looked for there. */
    Looking,

    /** There is a network and the engine is dialling again. */
    Reconnecting,

    /** There is a network and several attempts got no answer: the other side is gone or not listening. */
    NoAnswer,
}

/** The line under a running transfer that says how it could be faster. */
enum class Hint {
    None,

    /** Not on one network: the same Wi-Fi or a hotspot would be faster. */
    Nearby,

    /** Not on one network and a VPN is on: the VPN is the likely cause. */
    Vpn,
}

/** What the phone knows about its own network, kept by [SrsenddApp]. */
object Link {
    /** Whether the phone has a default network (Wi-Fi, mobile data, a hotspot), validated or not. */
    var online by mutableStateOf(true)

    /** Whether the default network is mobile data: what a transfer would use, and pay for. */
    var cellular by mutableStateOf(false)

    /**
     * Whether the default network runs through a VPN. Two phones on one Wi-Fi
     * then often do not find each other. Only read for the hint on the screen:
     * never sent, logged or saved.
     */
    var vpn by mutableStateOf(false)

    /** The IPv4 addresses of this phone on all its networks, its own hotspot too. A test gives its own. */
    internal var addresses: () -> Set<String> = {
        runCatching {
            NetworkInterface.getNetworkInterfaces().asSequence()
                .flatMap { it.inetAddresses.asSequence() }
                .filter { it is Inet4Address && !it.isLoopbackAddress }
                .mapNotNull { it.hostAddress }
                .toSet()
        }.getOrDefault(emptySet())
    }

    /** A network Android knows: its interface, what it is, and this phone's addresses on it as `address/prefix`. */
    data class Known(val face: String?, val wifi: Boolean, val vpn: Boolean, val cellular: Boolean, val addresses: List<String>)

    /** An interface of the phone with its IPv4 addresses as `address/prefix`. */
    data class Face(val name: String, val addresses: List<String>)

    /** Names of interfaces that a phone's own hotspot, USB or Bluetooth tethering and Wi-Fi Direct use. */
    private val SHARED = listOf("wlan", "swlan", "ap", "softap", "p2p", "rndis", "usb", "bt-pan", "eth")

    /**
     * The networks this phone is on itself, where a transfer needs no yes: a Wi-Fi (or a cable) that is
     * no VPN, and the phone's own hotspot. Android names no network for its hotspot, so that one is an
     * interface no network of Android has, with a name a hotspot uses and a private address. Mobile data
     * and a VPN are never in it, whatever addresses they have: a name that is not known is left out, and
     * the person is asked.
     */
    fun own(known: List<Known>, faces: List<Face>): List<String> {
        val wifi = known.filter { it.wifi && !it.vpn && !it.cellular }.flatMap { it.addresses }
        val taken = known.mapNotNull { it.face }.toSet()
        val shared = faces
            .filter { face -> face.name !in taken && SHARED.any { face.name.startsWith(it) } }
            .flatMap { it.addresses }
            .filter { private4(it) }
        return (wifi + shared).distinct()
    }

    /** Whether `address/prefix` is a private IPv4 address: 10/8, 172.16/12 or 192.168/16. */
    internal fun private4(cidr: String): Boolean {
        val parts = cidr.substringBefore('/').split('.').mapNotNull { it.toIntOrNull() }
        if (parts.size != 4) return false
        return parts[0] == 10 || parts[0] == 172 && parts[1] in 16..31 || parts[0] == 192 && parts[1] == 168
    }

    /** No network of any kind: no default network and no address, not even this phone's own hotspot. */
    fun alone(): Boolean = !online && addresses().isEmpty()

    /** Which hint a transfer shows: none while the two devices are on one network. */
    fun hint(farApart: Boolean, vpn: Boolean = this.vpn): Hint = when {
        !farApart -> Hint.None
        vpn -> Hint.Vpn
        else -> Hint.Nearby
    }

    /** Attempts without an answer after which the other side is the likelier cause. */
    const val ATTEMPTS_BEFORE_NO_ANSWER = 3

    fun lost(online: Boolean = this.online, attempt: Int, alone: Boolean = !online && alone()): Lost = when {
        !online && alone -> Lost.NoNetwork
        !online -> Lost.Looking
        attempt >= ATTEMPTS_BEFORE_NO_ANSWER -> Lost.NoAnswer
        else -> Lost.Reconnecting
    }
}
