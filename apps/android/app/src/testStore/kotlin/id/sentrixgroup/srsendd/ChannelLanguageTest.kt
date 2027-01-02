package id.sentrixgroup.srsendd

import android.app.NotificationManager
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** The name of the notification channel is in the language chosen in the app, like its notifications. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class ChannelLanguageTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @After
    fun system() = Prefs.chooseLanguage("")

    @Test
    fun theTransferChannelFollowsTheChosenLanguage() {
        Prefs.chooseLanguage("id")
        TransferService.channel(context)
        val channel = context.getSystemService(NotificationManager::class.java).getNotificationChannel(TransferService.CHANNEL)
        assertEquals("Transfer", channel.name.toString())
        assertEquals("Kemajuan file yang Anda kirim atau terima", channel.description)
    }
}
