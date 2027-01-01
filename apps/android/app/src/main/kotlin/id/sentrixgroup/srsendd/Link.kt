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

    fun lost(online: Boolean = this.online, attempt: Int): Lost = when {
        !online -> Lost.NoNetwork
        attempt >= ATTEMPTS_BEFORE_NO_ANSWER -> Lost.NoAnswer
        else -> Lost.Reconnecting
    }
}
