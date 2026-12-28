package id.sentrixgroup.srsendd

import android.content.res.Configuration
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.core.view.WindowCompat
import androidx.test.core.app.ActivityScenario
import org.junit.Assert.assertFalse
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The app is dark in every mode, so the icons of the system bars must be light. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class SystemBarsTest {
    // Holds the clock of the app's animations: without it they run on without end in the JVM test.
    @get:Rule val compose = createEmptyComposeRule()

    @Test
    fun inLightModeBothBarsAskForLightIcons() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity {
                val night = it.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
                assumeTrue("the phone is in light mode", !night)
                val bars = WindowCompat.getInsetsController(it.window, it.window.decorView)
                assertFalse("dark icons on the status bar", bars.isAppearanceLightStatusBars)
                assertFalse("dark icons on the navigation bar", bars.isAppearanceLightNavigationBars)
            }
        }
    }
}
