package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The mail "Send feedback" prepares. */
class FeedbackTest {
    @Test
    fun theTextStartsWithTheLineThenRoomThenTheThreeFacts() {
        val text = Feedback.body("Your problem or idea:", "0.1.1", "14", "Google Pixel 8")
        assertEquals(
            listOf("Your problem or idea:", "", "", "", "srsendd 0.1.1", "Android 14", "Google Pixel 8", ""),
            text.split("\n"),
        )
    }

    @Test
    fun theAddressSubjectAndTextSurviveTheLink() {
        val link = Feedback.mailto("srsendd: feedback", "a & b\nc d")
        assertTrue(link, link.startsWith("mailto:hello@sentrixgroup.id?subject="))
        assertEquals("mailto:hello@sentrixgroup.id?subject=srsendd%3A%20feedback&body=a%20%26%20b%0Ac%20d", link)
        // Indonesian has no letters that need more, but a name of a phone can.
        assertTrue(Feedback.mailto("srsendd: masukan", "é").endsWith("body=%C3%A9"))
    }

    @Test
    fun theBrandIsNotSaidTwice() {
        assertEquals("Google Pixel 8", Feedback.model("Google", "Pixel 8"))
        assertEquals("samsung SM-A515F", Feedback.model("samsung", "SM-A515F"))
        assertEquals("Xiaomi 14T Pro", Feedback.model("Xiaomi", "Xiaomi 14T Pro"))
        assertEquals("Pixel 8", Feedback.model(null, "Pixel 8"))
        assertEquals("", Feedback.model(null, null))
    }

    @Test
    fun onGitHubThePersonPicksAForm() {
        assertEquals("https://github.com/Sentrix-Group/srsendd/issues/new/choose", Feedback.GITHUB)
    }
}
