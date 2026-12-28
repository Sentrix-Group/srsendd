package id.sentrixgroup.srsendd

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** "What's new": by itself once after an update, never on a fresh install or over something incoming. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class WhatsNewTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun start() {
        // As a release that was updated; a test that needs another start says so.
        WhatsNew.release = { true }
        WhatsNew.times = { 1L to 2L }
        WhatsNew.forget(context)
        Dist.updates?.choose(context, false)
    }

    @After
    fun clean() {
        scenario?.close()
        WhatsNew.release = WhatsNew::isRelease
        WhatsNew.times = WhatsNew::installTimes
        // The other tests start as on a fresh install.
        WhatsNew.forget(context)
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            Transfers.clear()
            Transfers.clearPicks()
            Transfers.badLink = false
        }
    }

    private fun open(intent: Intent? = null) {
        scenario?.close()
        scenario = if (intent == null) ActivityScenario.launch(MainActivity::class.java) else ActivityScenario.launch(intent)
    }

    private fun there(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    private fun shows(tag: String) {
        try {
            compose.waitUntil(10_000) { there(tag) }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            throw AssertionError("not there after 10 s: $tag", e)
        }
    }

    @Test
    fun afterAnUpdateItOpensOnceAndOkGoesHome() {
        open()
        shows("whats-new-ok")
        compose.onNodeWithText(context.getString(R.string.whats_new_title, "0.2.0")).assertExists()
        // The line about apps is only in a build that can send them.
        val lines = context.resources.getStringArray(R.array.whats_new).size + if (Dist.apps != null) 1 else 0
        compose.onAllNodesWithTag("whats-new-line").assertCountEquals(lines)
        assertEquals(Dist.apps != null, compose.onAllNodes(androidx.compose.ui.test.hasText(context.getString(R.string.whats_new_apps))).fetchSemanticsNodes().isNotEmpty())
        compose.onNodeWithTag("whats-new-ok").performClick()
        shows("choice-text")
        open()
        shows("choice-text")
        assertFalse("a second time", there("whats-new-ok"))
    }

    @Test
    fun aFreshInstallDoesNotOpenItAlsoNotWhenItIsUpdatedToTheSameRelease() {
        WhatsNew.times = { 5L to 5L }
        open()
        shows("choice-text")
        assertFalse(there("whats-new-ok"))
        WhatsNew.times = { 5L to 9L }
        open()
        shows("choice-text")
        assertFalse(there("whats-new-ok"))
    }

    @Test
    fun aLinkThatOpensTheAppIsNotCoveredAndThePageWaitsForTheNextStart() {
        open(Intent(context, MainActivity::class.java).setAction(Intent.ACTION_VIEW).setData(Uri.parse("https://srsendd.com/r/#hello")))
        compose.waitUntil(10_000) { there("ticket-input") || there("choice-text") }
        assertFalse("over a link", there("whats-new-ok"))
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            Transfers.clear()
            Transfers.badLink = false
        }
        open()
        shows("whats-new-ok")
    }

    @Test
    fun nightlyAndDebugBuildsNeverOpenItAndSettingsAlwaysDoes() {
        WhatsNew.release = { false }
        open()
        shows("choice-text")
        assertFalse(there("whats-new-ok"))
        compose.onNodeWithTag("tab-settings").performClick()
        compose.onNodeWithTag("set-whats-new").performScrollTo().performClick()
        shows("whats-new-ok")
        compose.onNodeWithTag("whats-new-ok").performClick()
        shows("set-whats-new")
    }

    @Test
    fun theButtonCanBeReachedOnASmallScreenWithLargeText() {
        open()
        var closed = 0
        scenario!!.onActivity {
            it.setContent {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 2f)) {
                    Box(Modifier.size(320.dp, 480.dp)) { WhatsNewScreen(apps = true) { closed++ } }
                }
            }
        }
        shows("whats-new-ok")
        compose.onNodeWithTag("whats-new-ok").performScrollTo().assertIsDisplayed().performClick()
        assertEquals(1, closed)
    }
}
