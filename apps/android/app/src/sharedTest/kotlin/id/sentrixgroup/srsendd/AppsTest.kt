package id.sentrixgroup.srsendd

import android.graphics.Bitmap
import android.graphics.Color
import android.os.Looper
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The list of apps to send: search and a tap, also on an app of several parts. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class AppsTest {
    // The v2 rule: after the icon is read in the background, the row goes on on the main thread, as in the app.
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
        compose.setContent { AppsScreen(apps, {}) { picked += it.label } }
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

    @Before
    @After
    fun forget() {
        Apps.icons.evictAll()
    }

    private fun square(colour: Int): ImageBitmap = Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888).apply { eraseColor(colour) }.asImageBitmap()

    private fun icons() = compose.onAllNodesWithTag("app-icon", useUnmergedTree = true).fetchSemanticsNodes().size

    @Test
    fun theListIsThereBeforeAnyIconIsLoaded() {
        val gate = CountDownLatch(1)
        // The threads that change the screen once the icons may load.
        val writers = java.util.Collections.synchronizedSet(HashSet<Thread>())
        val watch = Snapshot.registerGlobalWriteObserver { if (gate.count == 0L) writers += Thread.currentThread() }
        compose.setContent {
            AppsScreen(apps, {}, icon = { _, _ ->
                gate.await()
                square(Color.RED)
            }) {}
        }
        try {
            compose.onAllNodesWithTag("app-row").assertCountEquals(3)
            assertEquals(0, icons())
        } finally {
            gate.countDown()
        }
        compose.waitUntil(10_000) { icons() == 3 }
        watch.dispose()
        assertEquals(setOf(Looper.getMainLooper().thread), writers.toSet())
    }

    @Test
    fun afterASearchARowHasTheIconOfItsOwnApp() {
        val colours = mapOf("Calculator" to Color.RED, "Maps" to Color.GREEN, "Notes" to Color.BLUE)
        compose.setContent { AppsScreen(apps, {}, icon = { app, _ -> square(colours.getValue(app.label)) }) {} }
        compose.waitUntil(10_000) { icons() == 3 }
        // The first row was the Calculator's until now.
        compose.onNodeWithTag("app-search").performTextInput("not")
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("app-row").fetchSemanticsNodes().size == 1 && icons() == 1 }
        val seen = compose.onNodeWithTag("app-icon", useUnmergedTree = true).captureToImage().asAndroidBitmap()
        assertEquals(Color.BLUE, seen.getPixel(seen.width / 2, seen.height / 2))
    }

    @Test
    fun theVersionIsReadWhenAnAppIsPickedAndIsInTheFileName() {
        val lister = object : AppLister {
            override fun list(context: android.content.Context) = apps

            override fun version(context: android.content.Context, app: InstalledApp) = "3.0"
        }
        val listed = InstalledApp("Notes", "", "/data/app/notes/base.apk", 5_000_000)
        val picked = Apps.picked(context, lister, listed)
        assertEquals("Notes 3.0.apk", Apps.fileName(picked.label, picked.version))
        assertEquals(listed.id, picked.id)
    }

    @Test
    fun whileTheListIsReadItSaysSo() {
        compose.setContent { AppsScreen(null, {}) {} }
        compose.onNodeWithText(context.getString(R.string.loading_apps)).assertExists()
        compose.onAllNodesWithTag("app-row").assertCountEquals(0)
    }
}
