package id.sentrixgroup.srsendd

import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.rule.GrantPermissionRule
import org.junit.Rule
import org.junit.Test

/** Needs a real camera, so it runs on a device only. */
class ScanCameraTest {
    @get:Rule(order = 0) val permissions: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    private fun shows(tag: String) = compose.waitUntil(10_000) { compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun theCameraIsOnOnlyOnTheScanPage() {
        compose.runOnUiThread { Transfers.clear() }
        compose.onNodeWithTag("tab-receive").performClick()
        shows("receive-scan")
        compose.onNodeWithTag("receive-scan").performClick()
        shows("scan-box")
        compose.waitUntil(20_000) { Scanning.on }
        compose.onNodeWithContentDescription(compose.activity.getString(R.string.back)).performClick()
        shows("receive-scan")
        compose.waitUntil(10_000) { !Scanning.on }
    }
}
