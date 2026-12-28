package id.sentrixgroup.srsendd

import android.content.Intent
import android.content.pm.PackageInstaller
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** What the app says after the system installer answered the install of a received app. */
class AppInstallAnswerTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    @Before
    @After
    fun clean() {
        // Answers the one-time question, so that no dialog is over the screen.
        compose.runOnUiThread {
            Updater.choose(compose.activity, false)
            AppInstall.dismiss()
        }
        compose.waitForIdle()
    }

    private fun there() = compose.onAllNodesWithTag("install-text").fetchSemanticsNodes().isNotEmpty()

    /** The system installer's answer, as its broadcast brings it. */
    private fun answer(status: Int) {
        compose.runOnUiThread {
            AppInstallReceiver().onReceive(compose.activity, Intent().putExtra(PackageInstaller.EXTRA_STATUS, status))
        }
        compose.waitForIdle()
    }

    @Test
    fun anAppThatDoesNotFitSaysSoUntilItIsClosed() {
        answer(PackageInstaller.STATUS_FAILURE_INCOMPATIBLE)
        assertEquals(InstallState.NoFit, AppInstall.state)
        compose.waitUntil(10_000) { there() }
        compose.onNodeWithTag("install-text").assertTextEquals(compose.activity.getString(R.string.install_no_fit))
        compose.onNodeWithTag("install-close").performClick()
        compose.waitUntil(10_000) { !there() }
        assertNull(AppInstall.state)
    }

    @Test
    fun anInstallThePersonRefusedSaysNothingAndTheUpdaterIsUntouched() {
        val before = Updater.state
        answer(PackageInstaller.STATUS_FAILURE_ABORTED)
        assertNull(AppInstall.state)
        assertEquals(before, Updater.state)
        answer(PackageInstaller.STATUS_SUCCESS)
        assertEquals(InstallState.Installed, AppInstall.state)
        assertEquals(before, Updater.state)
    }
}
