package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class HistoryTest {
    private lateinit var dir: File
    private lateinit var file: File
    private var now = 1_000_000L
    private var on = true

    @Before
    fun setUp() {
        dir = Files.createTempDirectory("srsendd-history").toFile()
        file = File(dir, "history.bin")
        History.clock = { now++ }
        History.enabled = { on }
        on = true
        History.use(file)
        History.clear()
    }

    @After
    fun tearDown() {
        History.enabled = { Prefs.keepHistory }
        dir.deleteRecursively()
    }

    private fun entry(name: String = "a.jpg", sent: Boolean = true, outcome: Outcome = Outcome.Done, text: Boolean = false) =
        HistoryEntry(now++, sent, if (text) emptyList() else listOf(name), 1, 10, now, outcome, text, if (sent) emptyList() else listOf(name))

    @Test
    fun anEntryIsSavedAndComesBackAfterARestart() {
        History.add(entry("one.jpg"))
        History.add(entry("two.jpg", sent = false, outcome = Outcome.Failed))
        History.use(file)
        assertEquals(listOf("two.jpg", "one.jpg"), History.entries.map { it.names.single() })
        assertEquals(Outcome.Failed, History.entries[0].outcome)
        assertFalse(History.entries[0].sent)
        assertEquals(listOf("two.jpg"), History.entries[0].paths)
    }

    @Test
    fun theNameOfTheOtherDeviceComesBackAfterARestart() {
        History.add(HistoryEntry(now++, false, listOf("a.jpg"), 1, 10, now, Outcome.Done, false, listOf("a.jpg"), "Google Pixel 8"))
        History.add(entry("no-name.jpg"))
        History.use(file)
        assertEquals(listOf(null, "Google Pixel 8"), History.entries.map { it.peer })
    }

    /** A history written before names were kept is still read, and is not lost at the update. */
    @Test
    fun aHistoryFromBeforeNamesIsStillRead() {
        java.io.DataOutputStream(file.outputStream()).use { out ->
            out.writeInt(1)
            out.writeInt(1)
            out.writeLong(7)
            out.writeBoolean(true)
            out.writeInt(2)
            out.writeLong(300)
            out.writeLong(1_000)
            out.writeInt(Outcome.Done.ordinal)
            out.writeBoolean(false)
            out.writeInt(1)
            out.writeUTF("old.jpg")
            out.writeInt(0)
        }
        History.use(file)
        val e = History.entries.single()
        assertEquals("old.jpg", e.names.single())
        assertEquals(2, e.files)
        assertEquals(300L, e.bytes)
        assertEquals(null, e.peer)
    }

    @Test
    fun onlyTheLastHundredAreKept() {
        repeat(130) { History.add(entry("f$it")) }
        assertEquals(100, History.entries.size)
        assertEquals("f129", History.entries.first().names.single())
        assertEquals("f30", History.entries.last().names.single())
        History.use(file)
        assertEquals(100, History.entries.size)
    }

    @Test
    fun oneEntryCanBeDeleted() {
        History.add(entry("a"))
        History.add(entry("b"))
        History.delete(History.entries[0].id)
        assertEquals(listOf("a"), History.entries.map { it.names.single() })
        History.use(file)
        assertEquals(1, History.entries.size)
    }

    @Test
    fun everythingCanBeDeleted() {
        History.add(entry("a"))
        History.clear()
        assertTrue(History.entries.isEmpty())
        History.use(file)
        assertTrue(History.entries.isEmpty())
    }

    @Test
    fun withTheSwitchOffNothingIsWritten() {
        on = false
        History.add(entry("a"))
        assertTrue(History.entries.isEmpty())
        History.use(file)
        assertTrue(History.entries.isEmpty())
        on = true
        History.add(entry("b"))
        assertEquals(1, History.entries.size)
    }

    @Test
    fun aDamagedFileGivesAnEmptyHistory() {
        file.writeBytes(byteArrayOf(1, 2, 3))
        History.use(file)
        assertTrue(History.entries.isEmpty())
    }

    // The privacy rule: no ticket, link, address, device id or text content, anywhere in what is stored.
    @Test
    fun noTicketLinkAddressOrTextContentIsEverStored() {
        val ticket = "srs1endpointabcdefg234567secretticketvalue"
        val s = Session(sending = true)
        s.ticket = ticket
        s.offer = Summary(1, 21, true, emptyList())
        s.receivedText = "the secret words of the text"
        s.message = "failed to reach 192.168.1.20:4433 for $ticket"
        s.phase = Phase.Failed
        s.failure = Native.FAILURE
        val e = History.entryFor(s, Outcome.Failed)
        assertNotNull(e)
        History.add(e!!)
        val stored = String(file.readBytes(), Charsets.ISO_8859_1)
        assertFalse(stored.contains(ticket))
        assertFalse(stored.contains("srs1"))
        assertFalse(stored.contains("secret words"))
        assertFalse(stored.contains("192.168"))
        assertFalse(stored.contains(Transfers.link(ticket)))
        assertTrue(History.entries[0].text)
        assertTrue("a text has no names", History.entries[0].names.isEmpty())
    }

    @Test
    fun aSessionWithoutAnOfferLeavesNoEntry() {
        assertNull(History.entryFor(Session(sending = false), Outcome.Failed))
    }

    @Test
    fun cancelledMeansThePersonStoppedOrDeclined() {
        val declined = Session(sending = false).apply { phase = Phase.Failed; declinedHere = true }
        assertEquals(Outcome.Cancelled, History.outcomeOf(declined))
        val stopped = Session(sending = false).apply { phase = Phase.Failed; failure = Native.STOPPED }
        assertEquals(Outcome.Cancelled, History.outcomeOf(stopped))
        val lost = Session(sending = false).apply { phase = Phase.Failed; failure = Native.LOST }
        assertEquals(Outcome.Failed, History.outcomeOf(lost))
        val done = Session(sending = false).apply { phase = Phase.Done }
        assertEquals(Outcome.Done, History.outcomeOf(done))
    }

    @Test
    fun receivedFilesRememberTheirTopLevelPlace() {
        val s = Session(sending = false)
        s.offer = Summary(3, 30, false, listOf(TopEntry("photos", true, 3, 30)))
        s.phase = Phase.Done
        val e = History.entryFor(s, Outcome.Done, listOf("photos/a.jpg", "photos/b.jpg", "photos/sub/c.jpg"))!!
        assertEquals(listOf("photos"), e.paths)
        assertEquals(listOf("photos"), e.names)
    }

    @Test
    fun aHistoryOfVersionTwoIsStillRead() {
        java.io.DataOutputStream(file.outputStream()).use { out ->
            out.writeInt(2)
            out.writeInt(1)
            out.writeLong(7)
            out.writeBoolean(false)
            out.writeInt(16)
            out.writeLong(300)
            out.writeLong(1_000)
            out.writeInt(Outcome.Done.ordinal)
            out.writeBoolean(false)
            out.writeInt(2)
            out.writeUTF("a.jpg")
            out.writeUTF("b.jpg")
            out.writeInt(1)
            out.writeUTF("a.jpg")
            out.writeUTF("Budi")
        }
        History.use(file)
        val e = History.entries.single()
        assertEquals(listOf("a.jpg", "b.jpg"), e.names)
        assertEquals("Budi", e.peer)
        // What it does not have is left out.
        assertEquals(null, e.route)
        assertEquals(0L, e.millis)
        assertTrue(e.list.isEmpty())
        // The count is of the files, not of the names that were kept.
        assertEquals("a.jpg" to 15, History.title(e))
    }

    @Test
    fun routeDurationAndTheFilesComeBackAndAtMostTwoHundredAreKept() {
        val s = Session(sending = false)
        s.offer = Summary(250, 2500, false, List(250) { TopEntry("f$it.jpg", false, 1, 10) })
        s.phase = Phase.Done
        val made = History.entryFor(s, Outcome.Done, list = List(250) { Listed("f$it.jpg", 10L + it) })!!
        assertEquals(History.LIST, made.list.size)
        assertEquals(250, made.files)
        History.add(HistoryEntry(made.id, false, made.names, 250, 2500, made.at, Outcome.Done, false, made.paths, "Budi", Session.Route.Relay, 61_000, made.list))
        History.use(file)
        val e = History.entries.single()
        assertEquals(Session.Route.Relay, e.route)
        assertEquals(61_000L, e.millis)
        assertEquals(200, e.list.size)
        assertEquals("f199.jpg" to 209L, e.list.last().let { it.name to it.bytes })
        assertEquals("f0.jpg" to 249, History.title(e))
    }

    /** Accepted without a tap: the entry says so and has the stored name, not the one the sender gave itself. */
    @Test
    fun whatWasAcceptedAutomaticallyIsMarkedWithTheStoredName() {
        val s = Session(sending = false)
        s.offer = Summary(1, 10, false, listOf(TopEntry("a.jpg", false, 1, 10)))
        s.phase = Phase.Done
        s.peer = "Somebody"
        assertEquals(false, History.entryFor(s, Outcome.Done)!!.auto)
        assertEquals("Somebody", History.entryFor(s, Outcome.Done)!!.peer)
        s.autoFrom = "Budi"
        History.add(History.entryFor(s, Outcome.Done)!!)
        // A trusted device without a stored name: the mark, and no name that it could choose.
        s.autoFrom = ""
        History.add(History.entryFor(s, Outcome.Done)!!)
        History.use(file)
        val (unnamed, named) = History.entries
        assertTrue(named.auto && unnamed.auto)
        assertEquals("Budi", named.peer)
        assertEquals(null, unnamed.peer)
    }

    /** Version 3 had no mark: its entries were all accepted by hand. */
    @Test
    fun aHistoryOfVersionThreeIsStillReadAndNothingInItIsAutomatic() {
        java.io.DataOutputStream(file.outputStream()).use { out ->
            out.writeInt(3)
            out.writeInt(1)
            out.writeLong(7)
            out.writeBoolean(false)
            out.writeInt(1)
            out.writeLong(300)
            out.writeLong(1_000)
            out.writeInt(Outcome.Done.ordinal)
            out.writeBoolean(false)
            out.writeInt(1)
            out.writeUTF("a.jpg")
            out.writeInt(1)
            out.writeUTF("a.jpg")
            out.writeUTF("Budi")
            out.writeInt(Session.Route.WiFi.ordinal + 1)
            out.writeLong(2_000)
            out.writeInt(1)
            out.writeUTF("a.jpg")
            out.writeLong(300)
        }
        History.use(file)
        val e = History.entries.single()
        assertEquals("Budi", e.peer)
        assertEquals(Session.Route.WiFi, e.route)
        assertEquals(false, e.auto)
    }

    @Test
    fun withoutAListWhatWasOfferedStandsInAndATextHasNone() {
        val s = Session(sending = true)
        s.offer = Summary(12, 120, false, listOf(TopEntry("photos", true, 12, 120)))
        val e = History.entryFor(s, Outcome.Failed)!!
        assertEquals(listOf("photos" to 120L), e.list.map { it.name to it.bytes })
        // One folder: its name alone.
        assertEquals("photos" to 0, History.title(e))
        val t = Session(sending = false)
        t.offer = Summary(1, 21, true, emptyList())
        t.receivedText = "secret"
        assertTrue(History.entryFor(t, Outcome.Done)!!.list.isEmpty())
    }

    @Test
    fun daysAreCountedWhereThePersonIs() {
        val zone = java.time.ZoneId.of("Asia/Jakarta")
        val at = java.time.ZonedDateTime.of(2026, 12, 29, 0, 30, 0, 0, zone).toInstant().toEpochMilli()
        // Half an hour after midnight in Jakarta is still the day before in UTC.
        assertEquals(1L, History.dayOf(at, zone) - History.dayOf(at - 3_600_000, zone))
        assertEquals(0L, History.dayOf(at, java.time.ZoneOffset.UTC) - History.dayOf(at - 3_600_000, java.time.ZoneOffset.UTC))
    }
}
