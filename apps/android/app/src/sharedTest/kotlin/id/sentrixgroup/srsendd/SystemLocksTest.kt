package id.sentrixgroup.srsendd

import android.os.Build
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The real locks: taken and given back, the Wi-Fi one only below Android 14. And the screen that stays on. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class SystemLocksTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun theLocksAreTakenAndGivenBack() {
        val locks = SystemLocks(InstrumentationRegistry.getInstrumentation().targetContext)
        val wifi = if (Build.VERSION.SDK_INT >= 34) null else true
        assertEquals(false to wifi?.not(), locks.held)
        locks.hold(Awake.LIMIT)
        assertEquals(true to wifi, locks.held)
        // Held again: still one hold, and one release ends it.
        locks.hold(Awake.LIMIT)
        locks.release()
        assertEquals(false to wifi?.not(), locks.held)
        locks.release()
    }

    @Test
    fun theScreenStaysOnOnlyWhileAsked() {
        val on = androidx.compose.runtime.mutableStateOf(true)
        lateinit var view: android.view.View
        compose.setContent {
            view = LocalView.current
            KeepScreenOn(on.value)
        }
        compose.waitForIdle()
        assertEquals(true, view.keepScreenOn)
        on.value = false
        compose.waitForIdle()
        assertEquals(false, view.keepScreenOn)
    }
}
