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

/** The list of apps to send: search and a tap, also on an app of several parts. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class AppsTest {
    @get:Rule val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private val apps = listOf(
        InstalledApp("Calculator", "1.2", "/data/app/calc/base.apk", 2_000_000),
        InstalledApp("Maps", "25.1", "/data/app/maps/base.apk", 90_000_000, listOf("/data/app/maps/split_config.en.apk")),
        InstalledApp("Notes", "3.0", "/data/app/notes/base.apk", 5_000_000),
    )

    @Test
    fun searchNarrowsTheListAndATapPicksTheApp() {
        val picked = ArrayList<String>()
        compose.setContent { AppsScreen(apps, {}, { picked += it.label }) }
        compose.onAllNodesWithTag("app-row").assertCountEquals(3)
        // Made of several parts: a row like the others.
        compose.onNodeWithText("Maps").performClick()
        assertEquals(listOf("Maps"), picked)
        picked.clear()
        compose.onNodeWithTag("app-search").performTextInput("not")
        compose.onAllNodesWithTag("app-row").assertCountEquals(1)
        compose.stopsMoving { compose.onNodeWithText("Notes") }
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
