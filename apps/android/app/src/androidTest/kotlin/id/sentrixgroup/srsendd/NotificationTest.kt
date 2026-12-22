package id.sentrixgroup.srsendd

import android.app.NotificationManager
import android.content.Context
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import androidx.test.uiautomator.UiDevice
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The foreground notification: it shows while a transfer waits, never carries the ticket, and goes when it ends. */
class NotificationTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    @get:Rule val permissions: GrantPermissionRule = GrantPermissionRule.grant(
        *(if (android.os.Build.VERSION.SDK_INT >= 33) arrayOf(android.Manifest.permission.POST_NOTIFICATIONS) else emptyArray()),
    )

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val device = UiDevice.getInstance(instrumentation)

    private fun active() = context.getSystemService(NotificationManager::class.java)
        .activeNotifications.filter { it.id == TransferService.ID }

    @Test
    fun theNotificationAppearsHasNoTicketAndGoesAway() {
        Transfers.sendText("notification test")
        compose.waitUntil(60_000) { Transfers.current?.ticket != null }
        val ticket = requireNotNull(Transfers.current?.ticket)
        compose.waitUntil(30_000) { active().isNotEmpty() }
        val posted = active().single().notification
        assertEquals(2, posted.actions.size)
        val everything = listOf(
            posted.extras.getCharSequence("android.title"),
            posted.extras.getCharSequence("android.text"),
            posted.extras.getCharSequence("android.bigText"),
        ).joinToString(" ")
        assertFalse("the ticket is not in the notification", everything.contains(ticket))
        assertFalse("no part of the ticket", everything.contains(ticket.take(24)))

        val dir = File(context.filesDir, "out/screens/notification").apply { mkdirs() }
        device.openNotification()
        Thread.sleep(1500)
        device.takeScreenshot(File(dir, "01-notification.png"))
        device.pressBack()

        Transfers.stop()
        compose.waitUntil(30_000) { active().isEmpty() }
        assertTrue("it went away", active().isEmpty())
    }
}
