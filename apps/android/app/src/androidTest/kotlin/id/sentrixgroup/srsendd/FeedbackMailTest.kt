package id.sentrixgroup.srsendd

import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Build
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** "Send feedback" by email: what is handed to the mail app, and a phone without one. */
class FeedbackMailTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun theMailAppGetsTheAddressTheSubjectAndTheFacts() {
        var sent: Intent? = null
        assertTrue(Feedback.mail(context, "0.1.1") { sent = it })
        val intent = sent!!
        assertEquals(Intent.ACTION_SENDTO, intent.action)
        val data = intent.data!!
        assertEquals("mailto", data.scheme)
        val link = android.net.MailTo.parse(data.toString())
        assertEquals(Feedback.ADDRESS, link.to)
        assertEquals(context.getString(R.string.feedback_subject), link.subject)
        val body = link.body!!
        assertTrue(body, body.startsWith(context.getString(R.string.feedback_lead) + "\n\n\n\n"))
        assertTrue(body, body.contains("srsendd 0.1.1\nAndroid ${Build.VERSION.RELEASE}\n"))
        // Nothing that was not asked for.
        assertEquals(8, body.split("\n").size)
        assertEquals(null, intent.extras)
    }

    @Test
    fun aPhoneWithNoMailAppSaysSo() {
        assertFalse(Feedback.mail(context, "0.1.1") { throw ActivityNotFoundException() })
    }
}
