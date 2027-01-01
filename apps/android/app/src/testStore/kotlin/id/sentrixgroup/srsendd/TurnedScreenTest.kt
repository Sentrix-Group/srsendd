package id.sentrixgroup.srsendd

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A phone that is turned while two people compare a code: the code stays. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class TurnedScreenTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val engine = Recorded()

    @Before
    fun played() = instrumentation.runOnMainSync {
        Transfers.clear()
        Nearby.stop()
        Transfers.engine = engine
    }

    @After
    fun real() = instrumentation.runOnMainSync {
        Transfers.clear()
        Nearby.stop()
        Transfers.engine = NativeEngine
    }

    private fun says(kind: Int, text: String? = null, extra: String? = null) {
        engine.near!!.onEvent(engine.nearHandle, kind, text, extra, 0, 0)
        instrumentation.waitForIdleSync()
    }

    private fun shows(tag: String) = compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun theReceiverKeepsItsCode() = ActivityScenario.launch(MainActivity::class.java).use { scenario ->
        compose.onNodeWithTag("tab-receive").performClick()
        shows("visible-as")
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        val starts = engine.nearStarts
        scenario.recreate()
        shows("near-code")
        assertEquals("it did not begin anew", starts, engine.nearStarts)
    }

    @Test
    fun theSenderKeepsItsCode() = ActivityScenario.launch(MainActivity::class.java).use { scenario ->
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        Transfers.current!!.onEvent(1, Native.TICKET, MADE_UP_TICKET, null, 0, 0)
        instrumentation.waitForIdleSync()
        shows("near-looking")
        says(Native.NEAR_LIST, extra = "id-one\tBudi\n")
        compose.onNodeWithTag("near-device").performClick()
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        val starts = engine.nearStarts
        scenario.recreate()
        shows("near-code")
        assertEquals("it did not begin anew", starts, engine.nearStarts)
    }
}
