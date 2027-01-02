package id.sentrixgroup.srsendd

import android.content.Intent
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A share starts a send once: the same intent coming back from the list of recent apps starts nothing. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class RecentsShareTest {
    // It holds the clock of the screen: the picture on Home never stops moving, and the launch would wait for it.
    @get:Rule val compose = createEmptyComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val engine = Recorded()

    @Before
    fun played() {
        Transfers.clear()
        Transfers.engine = engine
    }

    @After
    fun real() {
        Transfers.clear()
        Transfers.engine = NativeEngine
    }

    private fun share() = Intent(context, MainActivity::class.java).setAction(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "hello")

    @Test
    fun aShareStartsASend() {
        ActivityScenario.launch<MainActivity>(share()).use { assertEquals(listOf<String?>("hello"), engine.texts) }
    }

    @Test
    fun theSameShareFromRecentsStartsNothing() {
        // Android sets this flag when it starts an activity again from its history.
        ActivityScenario.launch<MainActivity>(share().addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)).use {
            assertEquals(emptyList<String?>(), engine.texts)
        }
    }
}
