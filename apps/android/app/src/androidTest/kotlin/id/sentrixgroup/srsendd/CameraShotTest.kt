package id.sentrixgroup.srsendd

import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.rule.GrantPermissionRule
import java.io.ByteArrayOutputStream
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/**
 * "Camera" on the Send screen, with something that stands in for the phone's
 * camera app: it gets the address the real one would get and writes to it.
 */
class CameraShotTest {
    @get:Rule(order = 0) val permissions: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    private val context get() = compose.activity

    @Before
    fun clean() {
        compose.runOnUiThread {
            Transfers.clear()
            Transfers.clearPicks()
        }
        compose.waitForIdle()
    }

    @After
    fun restore() {
        Shots.camera = null
        compose.runOnUiThread { Transfers.clearPicks() }
    }

    private fun jpeg(): ByteArray {
        val bitmap = Bitmap.createBitmap(320, 240, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(30, 90, 200)) }
        return ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.JPEG, 90, it) }.toByteArray()
    }

    private fun folders() = Shots.root(context).listFiles()?.toList().orEmpty()

    private fun thumbs() = compose.onAllNodesWithTag("check-thumb", useUnmergedTree = true).fetchSemanticsNodes().size

    @Test
    fun aPhotoJoinsTheListShowsItselfAndGoesWithItsRow() {
        val bytes = jpeg()
        val asked = ArrayList<Pair<Uri, Boolean>>()
        Shots.camera = { context, uri, video ->
            asked += uri to video
            // The way a camera app writes: through the address, not the file.
            context.contentResolver.openOutputStream(uri)!!.use { it.write(bytes) }
            true
        }
        compose.onNodeWithTag("choice-camera").performClick()
        compose.onNodeWithTag("shot-photo").performClick()
        compose.waitUntil(10_000) { Transfers.picks.size == 1 }
        val item = Transfers.picks.single().items.single()
        assertEquals(false, asked.single().second)
        assertEquals(asked.single().first, item.uri)
        assertEquals("image/jpeg", item.mime)
        assertTrue(item.path, item.path.startsWith("IMG_") && item.path.endsWith(".jpg"))
        assertEquals(bytes.size.toLong(), item.size)
        val dir = requireNotNull(item.temp)
        assertEquals("kept in the cache, in the folder for shots", Shots.root(context), dir.parentFile)
        assertEquals(listOf(dir), folders())
        // The app is on the check screen, and the row shows the photo.
        compose.onNodeWithTag("check-list").assertExists()
        compose.waitUntil(30_000) { thumbs() == 1 }

        // "Camera" on the check screen takes another one; this time the person leaves without a shot.
        Shots.camera = { _, _, video ->
            asked += Uri.EMPTY to video
            false
        }
        compose.onNodeWithTag("check-camera").performClick()
        compose.onNodeWithTag("shot-video").performClick()
        compose.waitUntil(10_000) { asked.size == 2 }
        compose.waitForIdle()
        assertEquals(true, asked[1].second)
        assertEquals(1, Transfers.picks.size)
        assertEquals("the folder of the shot that was not taken is gone", listOf(dir), folders())

        compose.onNodeWithTag("check-remove").performClick()
        compose.waitUntil(10_000) { !dir.exists() }
        assertTrue(Transfers.picks.isEmpty())
    }

    @Test
    fun aVideoJoinsTheListAndShowsAPictureOfItself() {
        val source = File(context.cacheDir, "camera-test.mp4")
        TestMedia.encode(source)
        Shots.camera = { context, uri, _ ->
            context.contentResolver.openOutputStream(uri)!!.use { out -> source.inputStream().use { it.copyTo(out) } }
            true
        }
        compose.onNodeWithTag("choice-camera").performClick()
        compose.onNodeWithTag("shot-video").performClick()
        compose.waitUntil(10_000) { Transfers.picks.size == 1 }
        source.delete()
        val item = Transfers.picks.single().items.single()
        assertEquals("video/mp4", item.mime)
        assertTrue(item.path, item.path.startsWith("VID_") && item.path.endsWith(".mp4"))
        compose.waitUntil(30_000) { thumbs() == 1 }
    }

    @Test
    fun aCameraThatSaysYesButWroteNothingAddsNothing() {
        var calls = 0
        Shots.camera = { context, uri, _ ->
            calls++
            context.contentResolver.openOutputStream(uri)!!.close()
            true
        }
        compose.onNodeWithTag("choice-camera").performClick()
        compose.onNodeWithTag("shot-photo").performClick()
        compose.waitUntil(10_000) { calls == 1 }
        compose.waitForIdle()
        assertTrue(Transfers.picks.isEmpty())
        assertTrue(folders().isEmpty())
        // Still on the Send screen.
        compose.onNodeWithTag("choice-camera").assertExists()
    }

    @Test
    fun whatAKilledRunLeftIsRemovedAtTheNextStart() {
        val left = File(Shots.root(context), "left-behind/IMG_20260101_000000.jpg")
        left.parentFile!!.mkdirs()
        left.writeBytes(jpeg())
        compose.activityRule.scenario.recreate()
        compose.waitForIdle()
        compose.waitUntil(10_000) { !left.parentFile!!.exists() }
    }

    @Test
    fun theProviderGivesOutTheShotFolderAndNothingElse() {
        val authority = "${context.packageName}.shots"
        val info = requireNotNull(context.packageManager.resolveContentProvider(authority, 0))
        assertFalse("not exported", info.exported)
        assertTrue("one file at a time, to the app it is handed to", info.grantUriPermissions)
        val inside = Shots.uriOf(context, File(Shots.root(context), "a/IMG.jpg"))
        assertEquals("content://$authority/shots/a/IMG.jpg", inside.toString())
        val outside = listOf(
            File(context.cacheDir, "send/a/f"),
            File(context.cacheDir, "other.txt"),
            File(context.filesDir, "history.json"),
            File(Shots.root(context), "../send/a/f"),
            File(context.filesDir.parentFile, "shared_prefs/prefs.xml"),
            File("/sdcard/Download/x"),
        )
        for (file in outside) {
            try {
                Shots.uriOf(context, file)
                fail("an address was made for $file")
            } catch (_: IllegalArgumentException) {
                // Not under the one folder.
            }
        }
        // And an address is only read back as a file when it is ours and stays inside.
        assertNull(Shots.fileOf(context, Uri.parse("content://media/external/images/media/1")))
        assertNull(Shots.fileOf(context, Uri.parse("content://$authority/shots/..%2F..%2Ffiles/history.json")))
        assertNull(Shots.fileOf(context, Uri.parse("content://$authority/other/a/IMG.jpg")))
        assertNull("no such file", Shots.fileOf(context, inside))
        assertNotNull(context)
    }
}
