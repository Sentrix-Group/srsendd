package id.sentrixgroup.srsendd

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * "No shared Wi-Fi?" in the real app with an engine that is played by the test.
 * Whether two phones find each other on a hotspot is not tested here.
 */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class NoWifiTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val realAddresses = Link.addresses

    private class Played : Engine {
        val sends = ArrayList<Native.Listener>()
        val stopped = ArrayList<Long>()
        var near: Native.Listener? = null
        var handle = 0L
        val shows = ArrayList<Long>()
        val finds = ArrayList<Long>()
        val nearStopped = ArrayList<Long>()
        val answers = ArrayList<String?>()
        private var next = 100L

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?, direct: Boolean): Long {
            sends += listener
            return sends.size.toLong()
        }

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String, direct: Boolean): Long = 0

        override fun answer(handle: Long, accept: Boolean) {}

        override fun stop(handle: Long) {
            stopped += handle
        }

        override fun release(handle: Long) {}

        private fun start(listener: Native.Listener, list: ArrayList<Long>): Long {
            near = listener
            handle = next++
            list += handle
            return handle
        }

        override fun nearVisible(listener: Native.Listener, known: Array<ByteArray>) = start(listener, shows)

        override fun nearFind(listener: Native.Listener, known: Array<ByteArray>) = start(listener, finds)

        override fun nearAnswer(handle: Long, ticket: String?) {
            answers += ticket
        }

        override fun nearStop(handle: Long) {
            nearStopped += handle
        }
    }

    private val engine = Played()

    @Before
    fun played() = instrumentation.runOnMainSync {
        Transfers.clear()
        Nearby.stop()
        Transfers.engine = engine
        Link.cellular = false
        Link.addresses = { setOf("192.0.2.5") }
    }

    @After
    fun real() = instrumentation.runOnMainSync {
        Link.cellular = false
        Link.addresses = realAddresses
        Transfers.clear()
        Nearby.stop()
        Transfers.engine = NativeEngine
    }

    private fun there(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun shows(tag: String) = compose.waitUntil(10_000) { there(tag) }

    private fun tap(tag: String) {
        shows(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun arrow() = compose.onNodeWithContentDescription(context.getString(R.string.back)).performClick()

    private fun systemBack(scenario: ActivityScenario<MainActivity>) {
        scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
    }

    private fun send(n: Int, kind: Int, text: String? = null) {
        engine.sends[n - 1].onEvent(n.toLong(), kind, text, null, 0, 0)
        instrumentation.waitForIdleSync()
    }

    private fun near(kind: Int, text: String? = null, extra: String? = null) {
        engine.near!!.onEvent(engine.handle, kind, text, extra, 0, 0)
        instrumentation.waitForIdleSync()
    }

    private fun offering(scenario: ActivityScenario<MainActivity>) {
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        send(1, Native.TICKET, "made-up-1")
        shows("near-looking")
    }

    private fun give(ticket: String) {
        near(Native.NEAR_LIST, extra = "id-Budi\tBudi\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421")
        tap("code-same")
        assertEquals(ticket, engine.answers.last())
        near(Native.NEAR_SENT)
    }

    private fun launched(test: (ActivityScenario<MainActivity>) -> Unit) =
        ActivityScenario.launch(MainActivity::class.java).use(test)

    @Test
    fun fromTheListAndBackToTheSameSearch() = launched { scenario ->
        offering(scenario)
        tap("no-wifi")
        shows("open-hotspot")
        assertFalse(there("visible-as"))
        // A device that comes meanwhile is in the list afterwards.
        near(Native.NEAR_LIST, extra = "id-Budi\tBudi\n")
        arrow()
        shows("near-device")
        tap("no-wifi")
        shows("open-hotspot")
        systemBack(scenario)
        shows("near-device")
        assertEquals("one search for all of it", 1, engine.finds.size)
        assertTrue(engine.nearStopped.isEmpty())
        assertTrue(engine.stopped.isEmpty())
        systemBack(scenario)
        shows("tab-send")
        assertNull(Transfers.current)
    }

    @Test
    fun oneMoreReceiverHasItToo() = launched { scenario ->
        offering(scenario)
        give("made-up-1")
        send(1, Native.CONNECTED)
        tap("add-receiver")
        shows("add-not-listed")
        tap("no-wifi")
        shows("open-wifi")
        systemBack(scenario)
        shows("add-not-listed")
        assertTrue(Transfers.adding)
    }

    @Test
    fun theReceiverStaysVisibleAndACodeTakesItsPlace() = launched { scenario ->
        compose.onNodeWithTag("tab-receive").performClick()
        tap("no-wifi")
        shows("visible-as")
        shows("open-hotspot")
        arrow()
        shows("receive-scan")
        tap("no-wifi")
        shows("open-hotspot")
        systemBack(scenario)
        shows("receive-scan")
        tap("no-wifi")
        shows("open-hotspot")
        assertEquals("visible all the time", 1, engine.shows.size)
        near(Native.NEAR_CODE, "0421")
        shows("near-code")
        assertFalse(there("open-hotspot"))
        arrow()
        shows("receive-scan")
    }

    @Test
    fun itStaysOpenWhenThePhoneIsTurned() = launched { scenario ->
        compose.onNodeWithTag("tab-receive").performClick()
        tap("no-wifi")
        shows("open-hotspot")
        scenario.recreate()
        shows("open-hotspot")
        arrow()
        shows("receive-scan")
    }

    @Test
    fun aNewNetworkGetsANewTicketBeforeADeviceIsPicked() = launched { scenario ->
        offering(scenario)
        val before = Transfers.current
        tap("no-wifi")
        instrumentation.runOnMainSync { Link.addresses = { setOf("192.0.2.5", "198.51.100.1") } }
        compose.waitUntil(10_000) { engine.sends.size == 2 }
        assertEquals(listOf(1L), engine.stopped)
        assertTrue(before !== Transfers.current)
        send(2, Native.TICKET, "made-up-2")
        shows("open-hotspot")
        // One that is gone is no reason for another.
        val now = Transfers.current
        instrumentation.runOnMainSync {
            Transfers.renew(setOf("198.51.100.1"))
            Transfers.renew(emptySet())
        }
        assertSame(now, Transfers.current)
        arrow()
        give("made-up-2")
        // Handed over: it stays, whatever the network does.
        instrumentation.runOnMainSync { Transfers.renew(setOf("203.0.113.9")) }
        assertEquals(2, engine.sends.size)
    }

    private fun fallToMobile() = instrumentation.runOnMainSync {
        Link.cellular = true
        Transfers.mobileDataCheck()
    }

    @Test
    fun theHotspotAsksNothingUntilTheQrCodeIsShown() = launched { scenario ->
        offering(scenario)
        instrumentation.runOnMainSync { Transfers.hotspotChosen() }
        fallToMobile()
        assertNull(Transfers.mobileQuestion)
        instrumentation.runOnMainSync { Transfers.shown(Transfers.current!!) }
        assertTrue(Transfers.current!!.waitingWifi)
    }

    @Test
    fun aDeviceOnTheHotspotIsNotAskedAbout() = launched { scenario ->
        offering(scenario)
        instrumentation.runOnMainSync { Transfers.hotspotChosen() }
        give("made-up-1")
        fallToMobile()
        assertNull(Transfers.mobileQuestion)
        assertFalse(Transfers.current!!.waitingWifi)
    }

    @Test
    fun theFirstPageThatOpensIsTakenAndNoneIsNoCrash() {
        val tried = ArrayList<String?>()
        fun phone(has: Set<String>): Context = object : ContextWrapper(context) {
            override fun startActivity(intent: Intent) {
                tried += intent.action
                if (intent.action == HOTSPOT_SETTINGS[0]) throw SecurityException("closed to other apps")
                if (intent.action !in has) throw ActivityNotFoundException()
            }
        }
        openSettings(phone(setOf(HOTSPOT_SETTINGS[1], HOTSPOT_SETTINGS[3])), HOTSPOT_SETTINGS)
        assertEquals(HOTSPOT_SETTINGS.take(2), tried)
        tried.clear()
        openSettings(phone(emptySet()), HOTSPOT_SETTINGS)
        assertEquals(HOTSPOT_SETTINGS, tried)
        tried.clear()
        openSettings(phone(setOf(WIFI_SETTINGS[1])), WIFI_SETTINGS)
        assertEquals(WIFI_SETTINGS, tried)
    }
}
