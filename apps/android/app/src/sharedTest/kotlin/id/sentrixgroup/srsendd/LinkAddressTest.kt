package id.sentrixgroup.srsendd

import android.content.Intent
import android.net.Uri
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class LinkAddressTest {
    // Made up: it has the form of a ticket and is nobody's.
    private val ticket = "srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)
    private val link = "https://srsendd.com/r/#$ticket"

    /**
     * The receive page of the website opens the app with an "intent:" address
     * that has the ticket after a "#" and Android's own part after a second
     * one. Android cuts at the last "#": the app gets the link with its ticket.
     */
    @Test
    fun theAddressOfTheWebPageGivesTheAppTheWholeTicket() {
        for (name in listOf("id.sentrixgroup.srsendd", "id.sentrixgroup.srsendd.nightly")) {
            val address = "intent://srsendd.com/r/#$ticket#Intent;scheme=https;package=$name;" +
                "S.browser_fallback_url=" + Uri.encode("https://srsendd.com/#devices") + ";end"
            val intent = Intent.parseUri(address, Intent.URI_INTENT_SCHEME)
            assertEquals(Intent.ACTION_VIEW, intent.action)
            assertEquals(link, intent.dataString)
            assertEquals(name, intent.`package`)
            assertEquals("https://srsendd.com/#devices", intent.getStringExtra("browser_fallback_url"))
            assertEquals(ticket, Transfers.ticketIn(intent.dataString.orEmpty()))
        }
    }
}
