package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Test

class LinkTest {
    @Test
    fun noNetworkWinsOverEverythingElse() {
        for (attempt in 1..9) assertEquals(Lost.NoNetwork, Link.lost(online = false, attempt = attempt))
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
        Link.online = false
        assertEquals(Lost.NoNetwork, Link.lost(attempt = 1))
        Link.online = true
        assertEquals(Lost.Reconnecting, Link.lost(attempt = 1))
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
