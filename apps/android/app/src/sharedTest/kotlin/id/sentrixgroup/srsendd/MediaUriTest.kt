package id.sentrixgroup.srsendd

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** "Open file" names a picture or a video the way a gallery looks it up. */
@RunWith(AndroidJUnit4::class)
class MediaUriTest {
    private val download = Uri.parse("content://media/external/downloads/42")

    @Test
    fun picturesVideosAndSoundKeepTheirNumberInTheirOwnCollection() {
        assertEquals("content://media/external/images/media/42", Storage.mediaUri(download, "image/jpeg").toString())
        assertEquals("content://media/external/video/media/42", Storage.mediaUri(download, "video/mp4").toString())
        assertEquals("content://media/external/audio/media/42", Storage.mediaUri(download, "audio/mpeg").toString())
    }

    @Test
    fun everythingElseStaysAsItIs() {
        assertEquals(download, Storage.mediaUri(download, "application/pdf"))
        assertEquals(download, Storage.mediaUri(download, null))
        val other = Uri.parse("content://id.example.files/42")
        assertEquals(other, Storage.mediaUri(other, "image/jpeg"))
    }
}
