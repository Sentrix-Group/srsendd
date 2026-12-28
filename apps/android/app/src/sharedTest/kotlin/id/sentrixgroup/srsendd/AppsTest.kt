package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The list of apps to send: search, a tap, and an app of several parts that cannot be picked. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class AppsTest {
    @get:Rule val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private val apps = listOf(
        InstalledApp("Calculator", "1.2", "/data/app/calc/base.apk", 2_000_000, split = false),
        InstalledApp("Maps", "25.1", "/data/app/maps/base.apk", 90_000_000, split = true),
        InstalledApp("Notes", "3.0", "/data/app/notes/base.apk", 5_000_000, split = false),
    )

    @Test
    fun searchNarrowsTheListAndATapPicksTheApp() {
        val picked = ArrayList<String>()
        compose.setContent { AppsScreen(apps, {}, { picked += it.label }) }
        compose.onAllNodesWithTag("app-row").assertCountEquals(3)
        // Made of several parts: it says so, and a tap does nothing.
        compose.onNodeWithText(context.getString(R.string.app_split)).assertExists()
        compose.onNodeWithText("Maps").performClick()
        assertEquals(emptyList<String>(), picked)
        compose.onNodeWithTag("app-search").performTextInput("not")
        compose.onAllNodesWithTag("app-row").assertCountEquals(1)
        compose.onNodeWithText("Notes").performClick()
        assertEquals(listOf("Notes"), picked)
    }

    @Test
    fun whileTheListIsReadItSaysSo() {
        compose.setContent { AppsScreen(null, {}, {}) }
        compose.onNodeWithText(context.getString(R.string.loading_apps)).assertExists()
        compose.onAllNodesWithTag("app-row").assertCountEquals(0)
    }
}
