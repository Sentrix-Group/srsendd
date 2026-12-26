package id.sentrixgroup.srsendd

import android.app.NotificationManager
import android.os.SystemClock
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The notifications for an offer and for the end of a transfer: only while the app is not on screen. */
class AlertsDeviceTest {
    @get:Rule val permissions: GrantPermissionRule = GrantPermissionRule.grant(
        *(if (android.os.Build.VERSION.SDK_INT >= 33) arrayOf(android.Manifest.permission.POST_NOTIFICATIONS) else emptyArray()),
    )

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val manager = context.getSystemService(NotificationManager::class.java)

    private fun shown() = manager.activeNotifications.filter { it.id == Alerts.ID }

    private fun waitFor(what: String, found: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + 20_000
        while (!found()) {
            if (SystemClock.uptimeMillis() > end) throw AssertionError("waited in vain for: $what")
            Thread.sleep(100)
        }
    }

    private fun offered() = Session(sending = false).apply {
        offer = Summary(3, 14_200_000, false, listOf(TopEntry("IMG_2041.jpg", false, 1, 4_800_000)))
        peer = "Chrome on Windows"
        phase = Phase.Offered
    }

    private fun words(): String {
        val extras = shown().single().notification.extras
        return listOf(extras.getCharSequence("android.title"), extras.getCharSequence("android.text"), extras.getCharSequence("android.bigText"))
            .filterNotNull().joinToString(" | ")
    }

    @Test
    fun aNotificationComesOnlyInTheBackgroundAndGoesWhenTheAppOpens() {
        // The screen of an earlier test may still be closing.
        waitFor("no screen of the app is open") { !Alerts.onScreen }
        manager.cancel(Alerts.ID)
        val sounds = Prefs.sounds
        // The test is about the notifications; the emulator need not play anything.
        Prefs.chooseSounds(false)
        try {
            val texts = localized(context)
            val session = offered()
            Alerts.changed(session)
            waitFor("the offer is announced") { shown().size == 1 }
            assertEquals(texts.getString(R.string.offer_question, texts.resources.getQuantityString(R.plurals.files, 3, 3)), words())
            assertFalse("no file name", words().contains("IMG_2041"))
            assertFalse("nothing about the sender", words().contains("Chrome"))
            assertEquals("no Accept button", 0, shown().single().notification.actions?.size ?: 0)

            // The same offer again is not announced a second time.
            manager.cancel(Alerts.ID)
            waitFor("the notification is taken away") { shown().isEmpty() }
            Alerts.changed(session)
            Thread.sleep(700)
            assertTrue("an offer is told once", shown().isEmpty())

            // It finished in the background: the texts of the Done screen.
            session.files = 3
            session.phase = Phase.Done
            Alerts.changed(session)
            waitFor("the end is announced") { shown().size == 1 }
            assertEquals(
                texts.resources.getQuantityString(R.plurals.done_received, 3, 3) + " | " + texts.getString(R.string.done_received_text),
                words(),
            )

            ActivityScenario.launch(MainActivity::class.java).use {
                waitFor("it goes away when the app opens") { shown().isEmpty() }
                assertTrue(Alerts.onScreen)
                // On screen there is the screen itself, and no notification.
                Alerts.changed(offered())
                val failed = offered().apply {
                    failure = Native.LOST
                    phase = Phase.Failed
                }
                Alerts.changed(failed)
                Thread.sleep(700)
                assertTrue("nothing is posted while the app is on screen", shown().isEmpty())
            }

            // A failure in the background: one short line, and it is not the offer's.
            waitFor("the screen is closed") { !Alerts.onScreen }
            val lost = offered().apply {
                failure = Native.LOST
                phase = Phase.Failed
            }
            Alerts.changed(lost)
            waitFor("the failure is announced") { shown().size == 1 }
            assertEquals(texts.getString(R.string.alert_failed), words())
        } finally {
            Prefs.chooseSounds(sounds)
            manager.cancel(Alerts.ID)
        }
    }
}
