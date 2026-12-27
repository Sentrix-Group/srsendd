package id.sentrixgroup.srsendd

import android.app.NotificationManager
import android.media.AudioManager
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the app plays a sound and when it shows a notification: the decision alone. */
class AlertsTest {
    private fun plan(
        cue: Cue,
        onScreen: Boolean = true,
        sounds: Boolean = true,
        loud: Boolean = true,
        notifications: Boolean = true,
    ) = Alerts.plan(cue, onScreen, sounds, loud, notifications)

    @Test
    fun onScreenThereIsASoundAndNoNotification() {
        assertEquals(AlertPlan(sound = true, notify = false), plan(Cue.Incoming))
        assertEquals(AlertPlan(sound = true, notify = false), plan(Cue.Done))
        // On screen the sound needs no notification permission.
        assertEquals(AlertPlan(sound = true, notify = false), plan(Cue.Done, notifications = false))
    }

    @Test
    fun inTheBackgroundThereIsANotificationWithItsSound() {
        assertEquals(AlertPlan(sound = true, notify = true), plan(Cue.Incoming, onScreen = false))
        assertEquals(AlertPlan(sound = true, notify = true), plan(Cue.Done, onScreen = false))
    }

    @Test
    fun withNotificationsOffTheBackgroundIsSilentToo() {
        assertEquals(AlertPlan(sound = false, notify = false), plan(Cue.Incoming, onScreen = false, notifications = false))
        assertEquals(AlertPlan(sound = false, notify = false), plan(Cue.Done, onScreen = false, notifications = false))
    }

    @Test
    fun aFailureNeverMakesASound() {
        assertEquals(AlertPlan(sound = false, notify = false), plan(Cue.Failed))
        assertEquals(AlertPlan(sound = false, notify = true), plan(Cue.Failed, onScreen = false))
    }

    @Test
    fun theSwitchTurnsTheSoundOffAndKeepsTheNotification() {
        for (cue in listOf(Cue.Incoming, Cue.Done)) {
            assertEquals(AlertPlan(sound = false, notify = false), plan(cue, sounds = false))
            assertEquals(AlertPlan(sound = false, notify = true), plan(cue, onScreen = false, sounds = false))
        }
    }

    @Test
    fun aQuietPhoneStaysQuiet() {
        for (cue in listOf(Cue.Incoming, Cue.Done)) {
            assertEquals(AlertPlan(sound = false, notify = false), plan(cue, loud = false))
            assertEquals(AlertPlan(sound = false, notify = true), plan(cue, onScreen = false, loud = false))
        }
    }

    @Test
    fun onlyAPhoneThatRingsIsLoud() {
        val all = NotificationManager.INTERRUPTION_FILTER_ALL
        assertTrue(Alerts.loud(AudioManager.RINGER_MODE_NORMAL, all))
        assertFalse("vibrate", Alerts.loud(AudioManager.RINGER_MODE_VIBRATE, all))
        assertFalse("silent", Alerts.loud(AudioManager.RINGER_MODE_SILENT, all))
        // Do Not Disturb in each of its three forms.
        for (filter in listOf(
            NotificationManager.INTERRUPTION_FILTER_PRIORITY,
            NotificationManager.INTERRUPTION_FILTER_ALARMS,
            NotificationManager.INTERRUPTION_FILTER_NONE,
        )) {
            assertFalse("Do Not Disturb $filter", Alerts.loud(AudioManager.RINGER_MODE_NORMAL, filter))
        }
        // A phone that cannot say is taken as one that rings.
        assertTrue(Alerts.loud(AudioManager.RINGER_MODE_NORMAL, NotificationManager.INTERRUPTION_FILTER_UNKNOWN))
    }

    @Test
    fun eachPhaseHasItsCueOrNone() {
        assertEquals(Cue.Incoming, Alerts.cueOf(Phase.Offered, 0, false))
        assertEquals(Cue.Done, Alerts.cueOf(Phase.Done, 0, false))
        assertEquals(Cue.Failed, Alerts.cueOf(Phase.Failed, Native.LOST, false))
        assertEquals(Cue.Failed, Alerts.cueOf(Phase.Failed, Native.CANCELLED, false))
        // What this person stopped or declined is no news to them.
        assertNull(Alerts.cueOf(Phase.Failed, Native.STOPPED, false))
        assertNull(Alerts.cueOf(Phase.Failed, Native.DECLINED, true))
        for (phase in listOf(Phase.Starting, Phase.Waiting, Phase.Connected, Phase.Running)) {
            assertNull("$phase", Alerts.cueOf(phase, 0, false))
        }
    }

    /** A session tells each cue once: a second offer event or a rotation of the Done screen is not a second sound. */
    @Test
    fun aSessionRemembersWhatItTold() {
        val session = Session(sending = false)
        assertTrue(session.told.add(Cue.Incoming))
        assertFalse(session.told.add(Cue.Incoming))
        assertTrue(session.told.add(Cue.Done))
        assertFalse(session.told.add(Cue.Done))
    }

    /** With no app (a plain test, or before the app started) a change does nothing and breaks nothing. */
    @Test
    fun withoutAnAppAChangeIsIgnored() {
        val session = Session(sending = false)
        session.apply(Native.OFFER, null, null, 0, 0)
        Alerts.changed(session)
        Alerts.opened(session)
        assertTrue(session.told.isEmpty())
        assertFalse(Alerts.onScreen)
    }
}
