package id.sentrixgroup.srsendd

import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.rule.GrantPermissionRule
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** The large preview of a photo or a video on the check screen. */
class PreviewTest {
    @get:Rule(order = 0) val permissions: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    private val context get() = compose.activity

    @Before
    fun clean() {
        compose.runOnUiThread {
            Transfers.clear()
            Transfers.clearPicks()
        }
    }

    @After
    fun remove() {
        Shots.camera = null
        compose.activityRule.scenario.onActivity { Transfers.clearPicks() }
        TestMedia.deleteAll(context)
    }

    private fun there(tag: String) = compose.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    /** Reads the files the way a pick does, so the test sees what a picker's addresses give. */
    private fun picked(uris: List<Uri>): List<Pick> {
        compose.runOnUiThread { Transfers.addUris(context, uris) }
        compose.waitUntil(30_000) { !Transfers.reading && Transfers.picks.size == uris.size }
        return Transfers.picks
    }

    private var opened by mutableStateOf<Pick?>(null)

    /** The check screen as the app shows it, with the picks of the app and a preview that is remembered. */
    private fun show() {
        compose.runOnUiThread {
            compose.activity.setContent {
                var previewOf by rememberSaveable { mutableStateOf<String?>(null) }
                CheckOrPreview(Transfers.picks, false, previewOf, { previewOf = it }, {}, { Transfers.remove(it) }, {}, {}, { opened = it }, {})
            }
        }
        compose.waitForIdle()
    }

    /** A point in the lower right part of the picture: the test picture is sand coloured there, the screen is black. */
    private fun colourInThePicture(): Triple<Float, Float, Float> {
        val pixels = compose.onNodeWithTag("preview-picture", useUnmergedTree = true).captureToImage().toPixelMap()
        val colour = pixels[pixels.width * 5 / 8, pixels.height * 9 / 16]
        return Triple(colour.red, colour.green, colour.blue)
    }

    @Test
    fun aPhotoFromAPickerOpensLargeAndIsNotBlack() {
        val picks = picked(listOf(TestMedia.picture(context, "IMG_3001.jpg", 1600, 1200)))
        show()
        compose.onNodeWithTag("check-row").performClick()
        compose.waitUntil(30_000) { there("preview-picture") }
        assertFalse(there("preview-icon"))
        assertFalse("a photo has no play mark", there("preview-play"))
        val (red, green, blue) = colourInThePicture()
        assertTrue("the picture is dark: $red $green $blue", red > 0.6f && green > 0.5f && blue > 0.3f)
        // The name and the size stand under it, and nothing was handed to another app.
        compose.onNodeWithTag("preview-name", useUnmergedTree = true).assertExists()
        assertEquals(Format.bytes(picks.single().bytes), compose.onNodeWithTag("preview-size", useUnmergedTree = true).fetchSemanticsNode().config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.Text)?.single()?.text)
        assertNull(opened)
        // "Close" goes back to the list, with the item still in it.
        compose.onNodeWithTag("preview-close").performClick()
        compose.waitUntil(10_000) { there("check-list") }
        assertEquals(1, Transfers.picks.size)
    }

    @Test
    fun aVideoShowsOneStillPictureWithAPlayMark() {
        picked(listOf(TestMedia.video(context)))
        show()
        compose.onNodeWithTag("check-row").performClick()
        compose.waitUntil(30_000) { there("preview-picture") }
        assertTrue(there("preview-play"))
    }

    @Test
    fun removeInThePreviewRemovesThatItemOutOfSeveral() {
        val uris = listOf(TestMedia.picture(context, "one.jpg"), TestMedia.picture(context, "two.jpg"), TestMedia.picture(context, "three.jpg"))
        picked(uris)
        show()
        compose.onAllNodesWithTag("check-row")[1].performClick()
        compose.waitUntil(30_000) { there("preview-picture") }
        compose.onNodeWithTag("preview-remove").performScrollTo().performClick()
        // The check screen is back, with the other two in their order.
        compose.waitUntil(10_000) { there("check-list") }
        assertEquals(listOf(uris[0], uris[2]), Transfers.picks.map { it.items.single().uri })
        assertEquals(2, compose.onAllNodesWithTag("check-row").fetchSemanticsNodes().size)
        // The last one, removed from its preview, leaves an empty list and no preview.
        compose.onAllNodesWithTag("check-row")[0].performClick()
        compose.waitUntil(30_000) { there("preview-picture") }
        compose.onNodeWithTag("preview-remove").performScrollTo().performClick()
        compose.waitUntil(10_000) { there("check-list") }
        compose.onAllNodesWithTag("check-row")[0].performClick()
        compose.waitUntil(30_000) { there("preview-picture") }
        compose.onNodeWithTag("preview-remove").performScrollTo().performClick()
        compose.waitUntil(10_000) { Transfers.picks.isEmpty() && !there("preview") }
    }

    @Test
    fun aBrokenPictureShowsItsIconAndItsName() {
        // The name and the type of a photo, and bytes that are no picture.
        val uri = TestMedia.broken(context, "broken.jpg")
        val pick = Pick("broken.jpg", false, listOf(Item("broken.jpg", 12, 0, null, uri, "image/jpeg") { -1 }))
        compose.runOnUiThread { compose.activity.setContent { PreviewScreen(pick, {}, {}) } }
        compose.waitUntil(30_000) { there("preview-icon") }
        assertFalse(there("preview-picture"))
        compose.onNodeWithTag("preview-name", useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithTag("preview-close").assertIsDisplayed()
    }

    /** Twelve megapixels on a small heap: the picture comes at the size asked for, not whole. */
    @Test
    fun aVeryLargePhotoIsDecodedSmall() {
        val uri = TestMedia.picture(context, "huge.jpg", 4000, 3000)
        var picture: Bitmap? = null
        runBlocking(Dispatchers.Unconfined) { picture = Previews.load(context, uri, false, 800, 1200) }
        val made = requireNotNull(picture) { "no picture" }
        assertEquals(800, made.width)
        assertEquals(600, made.height)
        // A small picture is not made larger in memory; the screen stretches it.
        assertEquals(320 to 240, Previews.fit(320, 240, 800, 1200))
    }

    /**
     * In the app itself, with a shot from the camera: the preview is there again after the
     * activity was made anew, as a turn of the phone does, and back closes it.
     */
    @Test
    fun aPreviewOfACameraShotIsStillThereAfterTheTurnOfThePhone() {
        val bitmap = Bitmap.createBitmap(640, 480, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(210, 180, 130)) }
        val bytes = ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.JPEG, 90, it) }.toByteArray()
        Shots.camera = { context, uri, _ ->
            context.contentResolver.openOutputStream(uri)!!.use { it.write(bytes) }
            true
        }
        compose.onNodeWithTag("choice-camera").performClick()
        compose.onNodeWithTag("shot-photo").performClick()
        compose.waitUntil(10_000) { Transfers.picks.size == 1 }
        compose.waitUntil(10_000) { there("check-row") }
        compose.onNodeWithTag("check-row").performClick()
        compose.waitUntil(30_000) { there("preview-picture") }
        compose.activityRule.scenario.recreate()
        compose.waitUntil(30_000) { there("preview-picture") }
        val (red, green, _) = colourInThePicture()
        assertTrue("the picture is dark after the turn: $red $green", red > 0.6f && green > 0.5f)
        // Back closes the preview and stays on the check screen.
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        compose.waitUntil(10_000) { there("check-list") && !there("preview") }
        assertEquals(1, Transfers.picks.size)
    }

    @Test
    fun aScreenReaderHearsWhichRowOpensAPreview() {
        val picks = picked(listOf(TestMedia.picture(context, "said.jpg"), TestMedia.pdf(context)))
        compose.runOnUiThread { compose.activity.setContent { CheckScreen(picks, false, {}, {}, {}, {}) } }
        val labels = compose.onAllNodesWithTag("check-row").fetchSemanticsNodes().map { it.config.getOrNull(SemanticsActions.OnClick)?.label }
        assertEquals(listOf(context.getString(R.string.open_preview), context.getString(R.string.open_file)), labels)
        assertNotNull(labels[0])
    }

    @Test
    fun aPdfStillOpensInThePhonesOwnApp() {
        picked(listOf(TestMedia.pdf(context)))
        show()
        compose.onNodeWithTag("check-row").performClick()
        compose.waitForIdle()
        assertEquals(Transfers.picks.single(), opened)
        assertFalse(there("preview"))
    }
}
