package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LinkTest {
    @Test
    fun noNetworkWinsOverEverythingElse() {
        for (attempt in 1..9) assertEquals(Lost.NoNetwork, Link.lost(online = false, attempt = attempt, alone = true))
    }

    @Test
    fun onANetworkWithoutInternetTheOtherDeviceIsLookedFor() {
        // This phone's own hotspot without mobile data: no default network, and yet a network.
        for (attempt in 1..9) assertEquals(Lost.Looking, Link.lost(online = false, attempt = attempt, alone = false))
    }

    @Test
    fun withANetworkTheFirstAttemptsAreReconnectingAndLaterOnesGetNoAnswer() {
        assertEquals(Lost.Reconnecting, Link.lost(online = true, attempt = 1))
        assertEquals(Lost.Reconnecting, Link.lost(online = true, attempt = 2))
        assertEquals(Lost.NoAnswer, Link.lost(online = true, attempt = Link.ATTEMPTS_BEFORE_NO_ANSWER))
        assertEquals(Lost.NoAnswer, Link.lost(online = true, attempt = 40))
    }

    @Test
    fun aPhoneIsAloneOnlyWithoutADefaultNetworkAndWithoutAnyAddress() {
        val real = Link.addresses
        try {
            Link.online = false
            Link.addresses = { emptySet() }
            assertEquals(true, Link.alone())
            // Its own hotspot without mobile data: no default network, and yet a network.
            Link.addresses = { setOf("192.0.2.1") }
            assertEquals(false, Link.alone())
            Link.online = true
            Link.addresses = { emptySet() }
            assertEquals(false, Link.alone())
        } finally {
            Link.online = true
            Link.addresses = real
        }
    }

    @Test
    fun theDefaultReadsTheLiveValue() {
        val real = Link.addresses
        try {
            Link.online = false
            Link.addresses = { emptySet() }
            assertEquals(Lost.NoNetwork, Link.lost(attempt = 1))
            Link.addresses = { setOf("192.0.2.1") }
            assertEquals(Lost.Looking, Link.lost(attempt = 1))
            Link.online = true
            assertEquals(Lost.Reconnecting, Link.lost(attempt = 1))
        } finally {
            Link.online = true
            Link.addresses = real
        }
    }

    /** M1 of the review: only a Wi-Fi and the phone's own hotspot are its own networks. */
    @Test
    fun onlyWifiAndTheOwnHotspotAreThisPhonesNetworks() {
        val wifi = Link.Known("wlan0", wifi = true, vpn = false, cellular = false, addresses = listOf("192.168.1.7/24", "fd00::7/64"))
        val mobile = Link.Known("rmnet_data0", wifi = false, vpn = false, cellular = true, addresses = listOf("10.23.4.5/30"))
        val vpn = Link.Known("tun0", wifi = false, vpn = true, cellular = false, addresses = listOf("10.8.0.2/24"))
        val vpnOverWifi = Link.Known("wlan0", wifi = true, vpn = true, cellular = false, addresses = listOf("10.9.0.2/24"))
        val faces = listOf(
            Link.Face("wlan0", listOf("192.168.1.7/24")),
            Link.Face("rmnet_data0", listOf("10.23.4.5/30")),
            Link.Face("tun0", listOf("10.8.0.2/24")),
            // The hotspot: Android names no network for it.
            Link.Face("wlan1", listOf("192.168.43.1/24")),
            // Mobile data that Android does not show to the app, with a private address.
            Link.Face("rmnet_data2", listOf("10.77.1.2/29")),
            // Carrier NAT on an interface with a hotspot's name: not private.
            Link.Face("ap0", listOf("100.64.3.4/24")),
            Link.Face("dummy0", emptyList()),
        )
        assertEquals(
            listOf("192.168.1.7/24", "fd00::7/64", "192.168.43.1/24"),
            Link.own(listOf(wifi, mobile, vpn), faces),
        )
        assertEquals("only mobile data and a VPN: nothing", emptyList<String>(), Link.own(listOf(mobile, vpn), faces.filter { it.name != "wlan1" && it.name != "wlan0" }))
        assertEquals("a VPN over Wi-Fi is a VPN", listOf("192.168.43.1/24"), Link.own(listOf(vpnOverWifi), faces))
        // The phone is the hotspot and has mobile data: the hotspot alone.
        assertEquals(listOf("192.168.43.1/24"), Link.own(listOf(mobile), faces.filter { it.name != "wlan0" }))
        assertTrue(Link.private4("172.16.0.1/12"))
        assertFalse(Link.private4("172.32.0.1/12"))
        assertFalse(Link.private4("fd00::1/64"))
    }

    @Test
    fun theHintNamesTheVpnOnlyWhenTheDevicesAreNotOnOneNetwork() {
        assertEquals(Hint.None, Link.hint(farApart = false, vpn = false))
        assertEquals("one network through a VPN: nothing to say", Hint.None, Link.hint(farApart = false, vpn = true))
        assertEquals(Hint.Nearby, Link.hint(farApart = true, vpn = false))
        assertEquals(Hint.Vpn, Link.hint(farApart = true, vpn = true))
    }

    @Test
    fun theHintReadsTheLiveVpnState() {
        Link.vpn = true
        assertEquals(Hint.Vpn, Link.hint(farApart = true))
        Link.vpn = false
        assertEquals(Hint.Nearby, Link.hint(farApart = true))
    }
}
