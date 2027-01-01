package id.sentrixgroup.srsendd

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The screen of a receiver that looks for its sender, in the real app: Cancel
 * and the arrow both leave it at once. They used to ask a question that was
 * never drawn there, so nothing happened.
 */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class ContactingTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** The camera question would cover the Scan screen. */
    @get:Rule val camera: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    /** An engine whose sender never answers: the receiver stays on the looking screen. */
    private class Silent : Engine {
        val stopped = ArrayList<Long>()
        private var next = 1L

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?, direct: Boolean): Long = 0

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String, direct: Boolean): Long = next++

        override fun answer(handle: Long, accept: Boolean) {}

        override fun stop(handle: Long) {
            stopped += handle
        }

        override fun release(handle: Long) {}
    }

    private val engine = Silent()

    @Before
    fun silent() {
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            Transfers.clear()
            Transfers.engine = engine
        }
    }

    @After
    fun real() {
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            Transfers.clear()
            Transfers.engine = NativeEngine
        }
    }

    private fun shows(tag: String) {
        compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun cancelAndTheArrowBothGoBackToReceive() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val leave = listOf<() -> Unit>(
                { compose.onNodeWithTag("stop").performClick() },
                { compose.onNodeWithContentDescription(context.getString(R.string.back)).performClick() },
            )
            for ((n, tap) in leave.withIndex()) {
                scenario.onActivity {
                    check(Transfers.beginReceive("a ticket", Storage.staging(context).path, Storage.data(context).path))
                }
                shows("contacting-title")
                tap()
                // The Receive screen, and nothing left of the transfer.
                shows("receive-scan")
                assertEquals(0, compose.onAllNodes(hasTestTag("contacting-title")).fetchSemanticsNodes().size)
                assertNull(Transfers.current)
                assertEquals("the engine was told to stop", n + 1, engine.stopped.size)
            }
        }
    }
}
