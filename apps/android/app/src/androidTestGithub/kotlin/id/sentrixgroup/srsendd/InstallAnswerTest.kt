package id.sentrixgroup.srsendd

import android.content.Intent
import android.content.pm.PackageInstaller
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/**
 * What the app says after the system installer answered an install it asked
 * for. Only the GitHub build has an updater, so this test is in its own folder.
 */
class InstallAnswerTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    @Before
    fun openSettings() {
        // Answers the one-time question, so that no dialog is over the screen, and starts from nothing.
        compose.runOnUiThread { Updater.choose(compose.activity, false) }
        compose.waitForIdle()
        compose.onNodeWithTag("tab-settings").performClick()
        compose.waitForIdle()
    }

    @After
    fun restore() {
        compose.runOnUiThread { Updater.choose(compose.activity, false) }
    }

    /** The system installer's answer, as its broadcast brings it. */
    private fun answer(status: Int) {
        compose.runOnUiThread {
            InstallStatusReceiver().onReceive(compose.activity, Intent().putExtra(PackageInstaller.EXTRA_STATUS, status))
        }
        compose.waitForIdle()
    }

    private fun status(text: Int) {
        compose.onNodeWithTag("updates-status", useUnmergedTree = true)
            .performScrollTo()
            .assertTextEquals(compose.activity.getString(text))
    }

    @Test
    fun anInstallThePersonCancelledSaysSoInSettings() {
        status(R.string.updates_idle)
        answer(PackageInstaller.STATUS_FAILURE_ABORTED)
        assertEquals(UpdateState.Failed, Updater.state)
        assertEquals(UpdateFailure.NotInstalled, Updater.failure)
        status(R.string.updates_failed_install)
    }

    @Test
    fun anInstallThatWorkedShowsNoFailure() {
        answer(PackageInstaller.STATUS_SUCCESS)
        assertEquals(UpdateState.Idle, Updater.state)
        assertNull(Updater.failure)
        status(R.string.updates_idle)
    }
}
