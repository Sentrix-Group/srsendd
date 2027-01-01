package id.sentrixgroup.srsendd.trial

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReportTest {
    @Test
    fun theCodeIsReadBackAndOthersAreNot() {
        val t = Ticket.new(5)
        val same = Ticket.parse(t.text())!!
        assertEquals(listOf(t.name, t.pass, 5), listOf(same.name, same.pass, same.rounds))
        assertArrayEquals(t.token, same.token)
        assertNotEquals(t.text(), Ticket.new(5).text())
        for (bad in listOf("", "x", t.text() + "|1", t.text().replace("|5", "|11"), t.text().replace("|5", "|0"), t.text().replace("DIRECT-", "Rumah-"), t.text().dropLast(6) + "zz|5")) {
            assertNull(bad, Ticket.parse(bad))
        }
        assertFalse("no secret in a log by accident", t.token.hex() in t.toString() || t.pass in t.toString())
    }

    @Test
    fun aNameFromTheAirIsShortAndPrintable() {
        assertEquals("Tanpa nama", shownName(null))
        assertEquals("ab", shownName("a\u202E\nb"))
        assertEquals(30, shownName("x".repeat(500)).length)
    }

    @Test
    fun aFailureNeverCarriesTheMessage() {
        val e = java.net.ConnectException("failed to connect to /192.0.2.7 (port 47931): connect failed: ECONNREFUSED (Connection refused)")
        assertEquals(Fail(Reason.Lost, "ECONNREFUSED"), failOf(e))
        assertEquals(Fail(Reason.Lost, "IOException"), failOf(java.io.IOException("aa:bb:cc:dd:ee:ff")))
        assertEquals(Fail(Reason.System, "IllegalStateException"), failOf(IllegalStateException("DIRECT-ab-rahasia")))
    }

    @Test
    fun theResultHasEachStepAndNoAddresses() {
        var now = 0L
        val machine = Machine(Role.QrHost, 2) { now }
        machine.start()
        now += 1500
        repeat(3) { machine.on(Event.Ok(machine.gen)) }
        machine.on(Event.Met(machine.gen, 1, 2))
        now += 20_000
        machine.on(Event.Ok(machine.gen))
        machine.on(Event.Ok(machine.gen))
        machine.on(Event.Bad(machine.gen, Fail(Reason.Refused)))
        machine.on(Event.Ok(machine.gen))
        assertTrue(machine.finished)
        val seen = Seen().apply {
            during = Look(wifi = true, sameWifi = true, internet = true, via = "Wi-Fi")
            band = "5 GHz"
            screenOff = true
        }
        val look = Look(wifi = false, sameWifi = false, internet = true, via = "data seluler")
        val text = Report.text(Phone("Maker", "Model", "13", 33, location = false, vpn = true), Role.QrHost, 2, machine, mapOf(1 to Moved(10_000, 8_000, 200_000_000)), mapOf(1 to seen), look, look, "Wi-Fi biasa belum kembali setelah 30 detik")
        println(text)
        for (line in listOf(
            "Berhasil: 1 dari 2",
            "Lokasi: mati, VPN: menyala",
            "Percobaan 1: berhasil",
            "- Bersihkan sisa grup: 1,5 detik",
            "- Kecepatan kirim 20,0 MB/detik, terima 25,0 MB/detik",
            "- Layar mati selama data: ya",
            "Percobaan 2: GAGAL, izin ditolak",
        )) assertTrue(line, line in text)
        assertFalse(Regex("""\d+\.\d+\.\d+\.\d+|([0-9a-f]{2}:){5}|DIRECT-""").containsMatchIn(text))
    }
}
