package id.sentrixgroup.srsendd

import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The "Apps" row of Home and the row of the check page: only a build with a list of apps has them. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class HomeAppsTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    @Before
    @After
    fun clean() {
        compose.runOnUiThread {
            Transfers.clear()
            Transfers.clearPicks()
        }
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
    fun homeOpensTheAppListAndBackGoesHome() {
        shows("choice-text")
        if (Dist.apps == null) {
            compose.onAllNodesWithTag("choice-apps").assertCountEquals(0)
            return
        }
        compose.onNodeWithTag("choice-apps").performScrollTo().performClick()
        shows("app-search")
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        shows("choice-apps")
    }

    @Test
    fun everyRowOfHomeCanBeReachedOnASmallScreenWithLargeText() {
        var apps = 0
        compose.runOnUiThread {
            compose.activity.setContent {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 2f)) {
                    Box(Modifier.size(320.dp, 480.dp)) { HomeScreen({}, {}, {}, {}, {}, onApps = { apps++ }) }
                }
            }
        }
        shows("choice-apps")
        for (tag in listOf("choice-camera", "choice-apps", "choice-text")) compose.onNodeWithTag(tag).performScrollTo().assertIsDisplayed()
        compose.onNodeWithTag("choice-apps").performScrollTo().performClick()
        assertEquals(1, apps)
    }

    @Test
    fun theInstallDialogSaysHowItStandsAndOnlyABuildWithAListInstalls() {
        assertEquals(Dist.apps != null, Dist.installer != null)
        var closed = 0
        for (state in InstallState.entries) {
            compose.runOnUiThread { compose.activity.setContent { InstallDialog(state) { closed++ } } }
            compose.waitUntil(10_000) {
                compose.onAllNodesWithTag("install-text").fetchSemanticsNodes().isNotEmpty()
            }
            compose.onNodeWithTag("install-text").assertTextEquals(compose.activity.getString(state.text))
        }
        compose.onNodeWithTag("install-close").performClick()
        assertEquals(1, closed)
    }

    @Test
    fun theCheckPageHasARowForAnAppOnlyWithAList() {
        val picks = listOf(Pick("a.txt", false, listOf(Item("a.txt", 3, 0) { -1 })))
        compose.runOnUiThread { compose.activity.setContent { CheckScreen(picks, false, {}, {}, {}, {}, onApp = {}) } }
        shows("check-app")
        compose.onNodeWithTag("check-app").assertTextEquals(compose.activity.getString(R.string.add_app_row))
        compose.runOnUiThread { compose.activity.setContent { CheckScreen(picks, false, {}, {}, {}, {}) } }
        compose.waitUntil(10_000) { !there("check-app") }
    }
}
