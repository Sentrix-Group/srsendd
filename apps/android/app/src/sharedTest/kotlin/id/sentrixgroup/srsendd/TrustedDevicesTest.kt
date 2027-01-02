package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.UUID
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Trusted devices in the real app with an engine that is played by the test:
 * the offer after a code, the next time without one, and the page in Settings.
 */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class TrustedDevicesTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    // A name of its own for each test: no run finds the file of another.
    private val file = File(context.cacheDir, "trusted-test-${UUID.randomUUID()}.bin")

    // Made up: they have the form of a ticket and of a secret and are nobody's.
    private val ticket = "srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)
    private fun secret(n: Int) = ByteArray(Trusted.SECRET) { n.toByte() }

    private val offer = """{"files":1,"bytes":4,"text":false,"top":[{"name":"a.txt","folder":false,"files":1,"bytes":4}]}"""

    private class Played : Engine {
        var near: Native.Listener? = null
        var transfer: Native.Listener? = null
        var handle = 0L
        var known = emptyList<ByteArray>()
        var starts = 0
        val nearAnswers = ArrayList<String?>()
        val asked = ArrayList<String>()
        val answers = ArrayList<Boolean>()
        private var next = 1L

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
            transfer = listener
            return next++
        }

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long {
            transfer = listener
            return next++
        }

        override fun answer(handle: Long, accept: Boolean) {
            answers += accept
        }

        override fun stop(handle: Long) {}

        override fun release(handle: Long) {}

        private fun start(listener: Native.Listener, secrets: Array<ByteArray>): Long {
            near = listener
            known = secrets.toList()
            starts++
            handle = next++
            return handle
        }

        override fun nearVisible(listener: Native.Listener, known: Array<ByteArray>) = start(listener, known)

        override fun nearFind(listener: Native.Listener, known: Array<ByteArray>) = start(listener, known)

        override fun nearAsk(handle: Long, id: String) {
            asked += id
        }

        override fun nearAnswer(handle: Long, ticket: String?) {
            nearAnswers += ticket
        }
    }

    private val engine = Played()

    @Before
    fun played() = instrumentation.runOnMainSync {
        Transfers.clear()
        Nearby.stop()
        Transfers.engine = engine
        // A gigabyte: the JVM tests have a disk of their own with no room.
        Transfers.free = { 1_000_000_000 }
        Transfers.uptime = { now }
        Transfers.inFront = { inFront }
        Link.cellular = false
        Trusted.use(file)
    }

    // The clock and the place of the app, as the rules of automatic accept see them.
    private var now = 1_000_000L
    private var inFront = true

    @After
    fun real() {
        instrumentation.runOnMainSync {
            Transfers.clear()
            Nearby.stop()
            Transfers.engine = NativeEngine
            Transfers.free = Storage::free
            Transfers.uptime = android.os.SystemClock::elapsedRealtime
            Transfers.inFront = { Alerts.onScreen }
            Link.cellular = false
            Trusted.init(context.noBackupFilesDir)
        }
        file.delete()
    }

    private fun says(kind: Int, text: String? = null, extra: String? = null, a: Long = 0) {
        engine.near!!.onEvent(engine.handle, kind, text, extra, a, 0)
        instrumentation.waitForIdleSync()
    }

    private fun gives(secret: ByteArray) = engine.near!!.onSecret(engine.handle, secret)

    private fun transfer(kind: Int, text: String? = null, extra: String? = null, a: Long = 0, b: Long = 0) {
        engine.transfer!!.onEvent(1, kind, text, extra, a, b)
        instrumentation.waitForIdleSync()
    }

    private fun there(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun shows(tag: String) = compose.waitUntil(10_000) { there(tag) }

    private fun gone(tag: String) = compose.waitUntil(10_000) { !there(tag) }

    private fun tap(tag: String) {
        shows(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun trust(name: String, n: Int, auto: Boolean = false): String {
        var id = ""
        instrumentation.runOnMainSync {
            assertTrue(Trusted.add(name, secret(n)))
            id = Trusted.devices.last().id
            Trusted.autoAccept(id, auto)
        }
        return id
    }

    /** A text is offered and "Budi" is tapped in the list. */
    private fun asking(scenario: ActivityScenario<MainActivity>) {
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        transfer(Native.TICKET, ticket)
        shows("near-looking")
        says(Native.NEAR_LIST, extra = "id-one\tBudi\n")
        compose.onNodeWithTag("near-device").performClick()
    }

    private fun receiving() {
        compose.onNodeWithTag("tab-receive").performClick()
        shows("visible-as")
    }

    private fun launched(test: (ActivityScenario<MainActivity>) -> Unit) =
        ActivityScenario.launch(MainActivity::class.java).use(test)

    @Test
    fun theSenderIsOfferedToTrustAfterTheCodeAndStoresOnATap() = launched { scenario ->
        asking(scenario)
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        assertFalse("nobody with this name is trusted", there("name-note"))
        compose.onNodeWithTag("code-same").performClick()
        gives(secret(1))
        says(Native.NEAR_SENT)
        transfer(Native.CONNECTED)
        shows("trust-panel")
        assertTrue("nothing is stored by itself", Trusted.devices.isEmpty())
        tap("trust-yes")
        shows("trust-stored")
        assertEquals("Budi", Trusted.devices.single().name)
        assertArrayEquals(secret(1), Trusted.devices.single().secret)
        tap("trust-close")
        gone("trust-panel")
    }

    @Test
    fun theOfferStaysOnTheDonePageAndLeavingItStoresNothing() = launched { scenario ->
        asking(scenario)
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        compose.onNodeWithTag("code-same").performClick()
        gives(secret(1))
        says(Native.NEAR_SENT)
        transfer(Native.CONNECTED)
        transfer(Native.DONE)
        shows("done")
        shows("trust-panel")
        compose.onNodeWithTag("close").performClick()
        shows("tab-send")
        assertTrue(Trusted.devices.isEmpty())
        assertNull(Transfers.current)
    }

    @Test
    fun anOldVersionOnTheOtherSideGetsNoOffer() = launched { scenario ->
        asking(scenario)
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        compose.onNodeWithTag("code-same").performClick()
        says(Native.NEAR_SENT)
        transfer(Native.CONNECTED)
        shows("stop")
        assertFalse(there("trust-panel"))
    }

    /** The ticket went to one device, the person went back and tapped another: its name must not get the first one's secret. */
    @Test
    fun aSecretThatComesAfterAStepBackIsNotOffered() = launched { scenario ->
        asking(scenario)
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        compose.onNodeWithTag("code-same").performClick()
        compose.onNodeWithContentDescription(context.getString(R.string.back)).performClick()
        shows("near-looking")
        // The first ticket is used up: the next device gets another one.
        transfer(Native.TICKET, "$ticket-2")
        says(Native.NEAR_LIST, extra = "id-two\tAni\n")
        compose.onNodeWithTag("near-device").performClick()
        assertEquals(listOf("id-one", "id-two"), engine.asked)
        gives(secret(1))
        says(Native.NEAR_SENT)
        assertNull(Transfers.current!!.trust)
        says(Native.NEAR_CODE, "5566")
        shows("code-same")
        compose.onNodeWithTag("code-same").performClick()
        assertEquals("no device gets the ticket of another", listOf<String?>(ticket, null, "$ticket-2"), engine.nearAnswers)
    }

    @Test
    fun theReceiverIsAskedAboutTheCodeBeforeAnythingIsStored() = launched {
        receiving()
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        gives(secret(1))
        says(Native.NEAR_TICKET, ticket)
        transfer(Native.PEER, "Budi")
        transfer(Native.OFFER, extra = offer)
        shows("offer-code")
        // The offer to trust is not in the way of the answer.
        assertFalse(there("trust-panel"))
        assertEquals(emptyList<Boolean>(), engine.answers)
        compose.onNodeWithTag("accept").performClick()
        assertEquals(listOf(true), engine.answers)
        transfer(Native.ACCEPTED)
        tap("trust-yes")
        shows("trust-same")
        compose.onNodeWithTag("trust-text").assertTextEquals(context.getString(R.string.trust_compare_text, "0421"))
        assertTrue(Trusted.devices.isEmpty())
        tap("trust-different")
        shows("trust-differed")
        assertTrue(Trusted.devices.isEmpty())
    }

    @Test
    fun aTrustedSenderNeedsNoCodeButStillATap() = launched {
        trust("Budi", 1)
        receiving()
        assertArrayEquals(secret(1), engine.known.single())
        says(Native.NEAR_CODE, "0421", a = 1)
        assertFalse(there("near-code"))
        says(Native.NEAR_TICKET, ticket)
        // Another name changes nothing: the stored one is shown.
        transfer(Native.PEER, "Ani")
        transfer(Native.OFFER, extra = offer)
        shows("offer-trusted")
        compose.onNodeWithTag("offer-from").assertTextEquals(context.getString(R.string.offer_from, "Budi"))
        assertFalse(there("offer-code"))
        assertEquals(emptyList<Boolean>(), engine.answers)
        compose.onNodeWithTag("accept").performClick()
        assertEquals(listOf(true), engine.answers)
        transfer(Native.ACCEPTED)
        shows("stop")
        assertFalse("known already", there("trust-panel"))
    }

    @Test
    fun automaticAcceptTakesTheOfferWithoutATap() = launched {
        trust("Ani", 2)
        trust("Budi", 1, auto = true)
        receiving()
        says(Native.NEAR_CODE, "0421", a = 2)
        // While it waits for the ticket the page says for whom, by the stored name.
        shows("near-waiting")
        compose.onNodeWithTag("near-waiting").assertTextEquals(context.getString(R.string.near_waiting_for, "Budi"))
        says(Native.NEAR_TICKET, ticket)
        now += Transfers.AUTO_WITHIN
        // Another name changes nothing: the stored one is shown and kept.
        transfer(Native.PEER, "Ani")
        transfer(Native.OFFER, extra = offer)
        assertEquals(listOf(true), engine.answers)
        assertFalse(there("accept"))
        transfer(Native.ACCEPTED)
        shows("auto-from")
        compose.onNodeWithTag("auto-from").assertTextEquals(context.getString(R.string.auto_from, "Budi"))
        val session = Transfers.current!!
        assertEquals("Budi", session.autoFrom)
        // The notification and the history say the same.
        val extras = Alerts.build(context, session, Cue.Done).extras
        assertEquals(context.getString(R.string.auto_from, "Budi"), extras.getCharSequence(android.app.Notification.EXTRA_TEXT).toString())
        val entry = History.entryFor(session, Outcome.Done)!!
        assertTrue(entry.auto)
        assertEquals("Budi", entry.peer)
    }

    /** Each rule alone brings the question back: the offer is late, the app is not in front, the phone is on mobile data. */
    @Test
    fun automaticAcceptAsksWhenTheOfferIsLateTheAppIsBehindOrOnMobileData() = launched {
        trust("Budi", 1, auto = true)
        for (rule in listOf("late", "behind", "mobile data")) {
            receiving()
            says(Native.NEAR_CODE, "0421", a = 1)
            says(Native.NEAR_TICKET, ticket)
            when (rule) {
                "late" -> now += Transfers.AUTO_WITHIN + 1
                "behind" -> inFront = false
                else -> instrumentation.runOnMainSync { Link.cellular = true }
            }
            transfer(Native.OFFER, extra = offer)
            // Still the trusted device, and still a question.
            shows("offer-trusted")
            assertEquals(rule, emptyList<Boolean>(), engine.answers)
            val session = Transfers.current!!
            assertFalse(rule, session.autoAccepted)
            assertNull(rule, session.autoFrom)
            assertFalse(rule, History.entryFor(session, Outcome.Done)!!.auto)
            inFront = true
            instrumentation.runOnMainSync {
                Link.cellular = false
                Transfers.clear()
            }
        }
    }

    @Test
    fun theReceiverCanStopWaitingForATrustedDevice() = launched {
        trust("Budi", 1)
        receiving()
        val starts = engine.starts
        says(Native.NEAR_CODE, "0421", a = 1)
        shows("near-waiting")
        compose.onNodeWithTag("near-stop-waiting").performClick()
        shows("visible-as")
        assertFalse(there("near-waiting"))
        assertEquals(starts + 1, engine.starts)
        // One that went away by itself leaves the page as it was.
        says(Native.NEAR_CODE, "0421", a = 1)
        shows("near-waiting")
        says(Native.NEAR_ENDED, "gone")
        shows("visible-as")
        assertFalse(there("near-waiting"))
    }

    @Test
    fun automaticAcceptStillLooksAtTheFreeSpace() = launched {
        trust("Budi", 1, auto = true)
        receiving()
        says(Native.NEAR_CODE, "0421", a = 1)
        says(Native.NEAR_TICKET, ticket)
        transfer(Native.OFFER, extra = """{"files":1,"bytes":4000000000000000000,"text":false,"top":[]}""")
        assertEquals(listOf(false), engine.answers)
        assertTrue(Transfers.current!!.declinedHere)
    }

    @Test
    fun anOfferRefusedForRoomIsNotRecordedAsAcceptedAutomatically() = launched {
        trust("Budi", 1, auto = true)
        receiving()
        says(Native.NEAR_CODE, "0421", a = 1)
        says(Native.NEAR_TICKET, ticket)
        transfer(Native.OFFER, extra = """{"files":1,"bytes":4000000000000000000,"text":false,"top":[]}""")
        assertEquals(listOf(false), engine.answers)
        val session = Transfers.current!!
        assertFalse("nothing was accepted", session.autoAccepted)
        assertNull(session.autoFrom)
        assertFalse(History.entryFor(session, Outcome.Cancelled)!!.auto)
    }

    @Test
    fun aDeviceRemovedBeforeTheOfferIsAskedAbout() = launched {
        val id = trust("Budi", 1, auto = true)
        receiving()
        says(Native.NEAR_CODE, "0421", a = 1)
        says(Native.NEAR_TICKET, ticket)
        instrumentation.runOnMainSync { Trusted.remove(id) }
        transfer(Native.OFFER, extra = offer)
        shows("accept")
        assertFalse(there("offer-trusted"))
        assertEquals(emptyList<Boolean>(), engine.answers)
    }

    @Test
    fun removingADeviceStartsTheShowingAgainWithoutIt() = launched {
        val id = trust("Budi", 1, auto = true)
        receiving()
        val before = engine.handle
        val starts = engine.starts
        instrumentation.runOnMainSync { Trusted.remove(id) }
        assertEquals(starts + 1, engine.starts)
        assertTrue(engine.known.isEmpty())
        // What the old showing still says is not heard.
        engine.near!!.onEvent(before, Native.NEAR_CODE, "0421", null, 1, 0)
        engine.near!!.onEvent(before, Native.NEAR_TICKET, ticket, null, 0, 0)
        instrumentation.waitForIdleSync()
        assertNull(Transfers.current)
        // And a code is a code again.
        says(Native.NEAR_CODE, "5566")
        shows("near-code")
    }

    @Test
    fun aLinkOrACodeWithATrustedNameIsNeverAcceptedAutomatically() {
        trust("Budi", 1, auto = true)
        launched { scenario ->
            scenario.onActivity { assertTrue(Transfers.receive(it, ticket)) }
            transfer(Native.PEER, "Budi")
            transfer(Native.OFFER, extra = offer)
            shows("accept")
            assertFalse(there("offer-trusted"))
            assertEquals(emptyList<Boolean>(), engine.answers)
        }
        instrumentation.runOnMainSync { Transfers.clear() }
        launched {
            receiving()
            says(Native.NEAR_CODE, "0421")
            shows("near-code")
            says(Native.NEAR_TICKET, ticket)
            transfer(Native.PEER, "Budi")
            transfer(Native.OFFER, extra = offer)
            // The name only brings the note.
            shows("name-note")
            assertFalse(there("offer-trusted"))
            assertEquals(emptyList<Boolean>(), engine.answers)
        }
    }

    @Test
    fun aTrustedReceiverGetsTheTicketWithoutACode() = launched { scenario ->
        trust("Budi", 1)
        asking(scenario)
        says(Native.NEAR_CODE, "0421", a = 1)
        assertEquals(listOf<String?>(ticket), engine.nearAnswers)
        compose.onNodeWithTag("code-text").assertTextEquals(context.getString(R.string.waiting))
        assertFalse(there("near-code"))
        assertFalse(there("code-same"))
    }

    @Test
    fun aTrustedReceiverWithAnotherNameIsAskedAboutFirst() = launched { scenario ->
        trust("Ani", 1)
        asking(scenario)
        says(Native.NEAR_CODE, "0421", a = 1)
        shows("code-same")
        compose.onNodeWithTag("code-text").assertTextEquals(context.getString(R.string.trusted_renamed, "Ani", "Budi"))
        assertEquals(emptyList<String?>(), engine.nearAnswers)
        compose.onNodeWithTag("code-different").performClick()
        shows("near-looking")
        assertEquals(listOf<String?>(null), engine.nearAnswers)
        assertEquals("Ani", Trusted.devices.single().name)
        compose.onNodeWithTag("near-device").performClick()
        says(Native.NEAR_CODE, "0421", a = 1)
        shows("code-same")
        compose.onNodeWithTag("code-same").performClick()
        assertEquals(listOf<String?>(null, ticket), engine.nearAnswers)
        assertEquals("Budi", Trusted.devices.single().name)
    }

    @Test
    fun aCodeFromATrustedNameBringsANote() = launched { scenario ->
        trust("budi", 1)
        asking(scenario)
        says(Native.NEAR_CODE, "0421")
        shows("name-note")
        compose.onNodeWithTag("name-note").assertTextEquals(context.getString(R.string.trust_name_note))
        assertEquals("the name trusts nobody", emptyList<String?>(), engine.nearAnswers)
        // Trusting it again asks about the entry that is there.
        compose.onNodeWithTag("code-same").performClick()
        gives(secret(2))
        says(Native.NEAR_SENT)
        transfer(Native.CONNECTED)
        tap("trust-yes")
        shows("trust-keep-both")
        tap("trust-replace")
        shows("trust-stored")
        assertArrayEquals(secret(2), Trusted.devices.single().secret)
    }

    @Test
    fun aFullListSaysSo() = launched { scenario ->
        repeat(Trusted.LIMIT) { trust("d$it", it) }
        asking(scenario)
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        compose.onNodeWithTag("code-same").performClick()
        gives(secret(99))
        says(Native.NEAR_SENT)
        transfer(Native.CONNECTED)
        tap("trust-yes")
        shows("trust-full")
        assertEquals(Trusted.LIMIT, Trusted.devices.size)
    }

    @Test
    fun settingsListsSwitchesAndRemoves() = launched { scenario ->
        compose.onNodeWithTag("tab-settings").performClick()
        tap("set-trusted")
        shows("trusted-empty")
        scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        trust("Budi", 1)
        tap("set-trusted")
        shows("trusted-name")
        compose.onNodeWithTag("trusted-name").assertTextEquals("Budi")
        // A screen reader hears whose switch and whose button it is.
        compose.onNodeWithContentDescription(context.getString(R.string.trusted_auto_from, "Budi")).assertIsDisplayed()
        compose.onNodeWithContentDescription(context.getString(R.string.remove_item, "Budi")).assertExists()
        assertFalse("off at first", Trusted.devices.single().autoAccept)
        tap("trusted-auto")
        assertTrue(Trusted.devices.single().autoAccept)
        tap("trusted-auto")
        assertFalse(Trusted.devices.single().autoAccept)
        tap("trusted-remove")
        shows("trusted-remove-no")
        compose.onNodeWithTag("trusted-remove-no").performClick()
        assertEquals(1, Trusted.devices.size)
        tap("trusted-remove")
        shows("trusted-remove-yes")
        compose.onNodeWithTag("trusted-remove-yes").performClick()
        shows("trusted-empty")
        assertTrue(Trusted.devices.isEmpty())
    }
}
