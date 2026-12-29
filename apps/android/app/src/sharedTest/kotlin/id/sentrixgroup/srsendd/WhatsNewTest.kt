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

    @Test
    fun seeAllVersionsOpensTheListAndBackReturns() {
        open()
        shows("whats-new-ok")
        compose.onNodeWithTag("whats-new-all").performScrollTo().performClick()
        shows("version-title")
        compose.onNodeWithText(context.getString(R.string.all_versions)).assertExists()
        scenario!!.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        shows("whats-new-ok")
    }

    @Test
    fun allVersionsAreListedNewestFirstInBothLanguagesAlsoWithLargeText() {
        open()
        val indonesian = context.createConfigurationContext(
            android.content.res.Configuration(context.resources.configuration).apply { setLocale(java.util.Locale("id")) },
        )
        for ((strings, december) in listOf(context to "December", indonesian to "Desember")) {
            for (fontScale in listOf(1f, 2f)) {
                for (apps in listOf(true, false)) {
                    scenario!!.onActivity {
                        it.setContent {
                            CompositionLocalProvider(
                                androidx.compose.ui.platform.LocalContext provides strings,
                                LocalDensity provides Density(LocalDensity.current.density, fontScale),
                            ) {
                                Box(Modifier.size(320.dp, 480.dp)) { AllVersionsScreen(apps = apps) {} }
                            }
                        }
                    }
                    shows("version-title")
                    val titles = compose.onAllNodesWithTag("version-title").fetchSemanticsNodes().map {
                        it.config[androidx.compose.ui.semantics.SemanticsProperties.Text].first().text
                    }
                    // This release has no date yet. The older ones have theirs.
                    assertEquals(listOf("0.2.0", "0.1.1, 27 $december 2026", "0.1.0, 24 $december 2026"), titles)
                    val now = strings.resources.getStringArray(R.array.whats_new).size + if (apps) 1 else 0
                    compose.onAllNodesWithTag("whats-new-line").assertCountEquals(now + 5 + 2)
                    val about = compose.onAllNodes(androidx.compose.ui.test.hasText(strings.getString(R.string.whats_new_apps)))
                    assertEquals(apps, about.fetchSemanticsNodes().isNotEmpty())
                    // The last line of the oldest release can be reached.
                    val last = strings.resources.getStringArray(R.array.version_0_1_0).last()
                    compose.onNodeWithText(last).performScrollTo().assertIsDisplayed()
                }
            }
        }
    }

    @Test
    fun theUpdateQuestionIsShortInBothLanguages() {
        val indonesian = context.createConfigurationContext(
            android.content.res.Configuration(context.resources.configuration).apply { setLocale(java.util.Locale("id")) },
        )
        assertEquals("Tell you about new versions?", context.getString(R.string.updates_question_title))
        assertEquals("Beri tahu kalau ada versi baru?", indonesian.getString(R.string.updates_question_title))
        for (strings in listOf(context, indonesian)) {
            assertEquals(3, strings.getString(R.string.updates_question_text).count { it == '.' })
        }
        assertEquals(listOf("Yes, tell me", "Not now"), listOf(R.string.updates_yes, R.string.updates_no).map(context::getString))
        assertEquals(listOf("Ya, beri tahu", "Nanti saja"), listOf(R.string.updates_yes, R.string.updates_no).map(indonesian::getString))
    }
}
