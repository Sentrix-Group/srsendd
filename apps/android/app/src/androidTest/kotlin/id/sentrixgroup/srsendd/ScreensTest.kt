package id.sentrixgroup.srsendd

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.activity.compose.setContent
import androidx.test.core.app.ActivityScenario
import androidx.compose.ui.res.stringResource
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import java.util.Locale
import org.junit.Rule
import org.junit.Test
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp

/**
 * Takes a picture of every screen, with sample data, in Indonesian (the copy of
 * the design) and in English. The CI job pulls them from the device and keeps
 * them next to the design.
 */
class ScreensTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val device = UiDevice.getInstance(instrumentation)
    private val current = mutableStateOf<@Composable () -> Unit>({})

    private fun pick(name: String, bytes: Long) = Pick(name, false, listOf(Item(name, bytes, 0) { -1 }))

    private val photos = listOf(pick("IMG_2041.jpg", 4_800_000), pick("IMG_2042.jpg", 5_100_000), pick("IMG_2045.jpg", 4_300_000))
    private val offer = Summary(
        3,
        14_200_000,
        false,
        listOf(
            TopEntry("IMG_2041.jpg", false, 1, 4_800_000),
            TopEntry("IMG_2042.jpg", false, 1, 5_100_000),
            TopEntry("IMG_2045.jpg", false, 1, 4_300_000),
        ),
    )
    private val link = "https://srsendd.com/r/#srs1endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)

    private val clipped = ArrayList<String>()

    /** Reports text that does not fit its box or sticks out of the screen. */
    private fun checkClipping(name: String) {
        // A dialog is a window of its own, as wide as the device: only its text flags can be checked.
        val dialog = name in setOf("mobile-question", "update-question", "device-name-dialog", "moving-cancel", "language", "history-clear", "history-delete-question", "history-off", "unreadable", "unreadable-none", "camera-choice", "feedback-choice", "feedback-no-mail", "free-ask", "trusted-remove")
        val rootRight = 320f * context.resources.displayMetrics.density
        val nodes = compose.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult)).fetchSemanticsNodes()
        for (n in nodes) {
            val results = ArrayList<TextLayoutResult>()
            n.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(results)
            val r = results.firstOrNull() ?: continue
            val text = r.layoutInput.text.text.take(30)
            // didOverflow* is true for every text here (the layouts are measured loosely), so ask the lines.
            // File names are cut on purpose: two lines at most, then an ellipsis.
            val tag = n.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.TestTag)
            val isName = text.contains(".jpg") || text.startsWith("big-video") || tag in setOf("history-name", "history-delete-name", "file-name")
            if (!isName && (0 until r.lineCount).any { r.isLineEllipsized(it) }) clipped += "$name: \"$text\" ends in an ellipsis"
            if (!dialog && n.boundsInRoot.right > rootRight + 1) clipped += "$name: \"$text\" sticks out of the screen"
        }
    }

    private fun shots(lang: String, tag: String, narrow: Boolean = false, fontScale: Float = 1f) {
        // The app itself runs in the language: its activity is localized from Settings, so dialogs are too.
        Prefs.chooseLanguage(tag)
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        try {
            run(scenario, lang, narrow, fontScale)
        } finally {
            scenario.close()
            Prefs.chooseLanguage("")
        }
    }

    private fun run(scenario: ActivityScenario<MainActivity>, lang: String, narrow: Boolean, fontScale: Float) {
        lateinit var localized: android.content.Context
        scenario.onActivity { localized = it }
        val dir = File(context.filesDir, "out/screens/$lang").apply { mkdirs() }
        val real = androidx.compose.ui.unit.Density(context.resources.displayMetrics.density, fontScale)
        var n = 0
        fun shot(name: String, then: () -> Unit = {}, content: @Composable () -> Unit) {
            current.value = {
                CompositionLocalProvider(androidx.compose.ui.platform.LocalDensity provides real) {
                    if (narrow) {
                        androidx.compose.foundation.layout.Box(
                            androidx.compose.ui.Modifier.width(320.dp).fillMaxHeight(),
                        ) { content() }
                    } else {
                        content()
                    }
                }
            }
            compose.waitForIdle()
            then()
            compose.waitForIdle()
            if (narrow) checkClipping(name)
            Thread.sleep(400)
            n++
            device.takeScreenshot(File(dir, "%02d-%s.png".format(n, name)))
        }
        fun files(n: Int) = localized.resources.getQuantityString(R.plurals.files, n, n)
        // The picture of a screen stands in the middle of the line under it, which has the full width.
        fun centred(picture: String, line: String) {
            // Where they are laid out, also below the fold: the bounds would be cut to what shows.
            val box = compose.onNodeWithTag(picture, useUnmergedTree = true).fetchSemanticsNode()
            val wide = compose.onNodeWithTag(line, useUnmergedTree = true).fetchSemanticsNode()
            val boxMiddle = box.positionInRoot.x + box.size.width / 2f
            val wideMiddle = wide.positionInRoot.x + wide.size.width / 2f
            assertTrue("$picture is at $boxMiddle, the middle of $line is $wideMiddle", kotlin.math.abs(boxMiddle - wideMiddle) <= 2f)
            assertTrue("$line is ${wide.size.width} px wide, $picture ${box.size.width}", wide.size.width > box.size.width)
        }
        // The Done picture has played, or shows its last frame at once when animations are off.
        fun doneShown(line: Boolean = true) {
            compose.waitUntil(5_000) { compose.onAllNodesWithTag("done-open", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
            assertTrue(compose.onAllNodesWithTag("done-closed", useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
            centred("done-open", "done")
            if (line) centred("done-open", "done-line")
        }
        val size = Format.bytes(14_200_000)
        val speed = localized.getString(R.string.speed, Format.bytes(2_000_000))
        val left = localized.getString(R.string.time_left_seconds, 3)
        val lines = listOf(
            Line(localized.getString(R.string.log_connecting), localized.getString(R.string.log_ok), Colors.Green),
            Line(localized.getString(R.string.log_via), localized.getString(R.string.route_wifi), Colors.Text),
            Line("IMG_2041.jpg", localized.getString(R.string.log_ok), Colors.Green),
            Line(files(3), "62%", Colors.Gold),
        )
        val problem = { p: Problem, kind: String ->
            shot("problem-$kind") {
                val s = Session(sending = p == Problem.Declined).apply { neededBytes = 14_200_000; freeBytes = 6_000_000 }
                ProblemScreen(
                    barTitle = stringResource(R.string.receive_title),
                    view = problemViewFor(p, s),
                    detail = if (p == Problem.Failed) "data out of order" else null,
                    onClose = {},
                    onMain = {},
                    onOther = {},
                )
            }
        }
        scenario.onActivity { it.setContent { current.value() } }
        shot("home") { HomeScreen({}, {}, {}, {}, {}) }
        shot("home-update") { HomeScreen({}, {}, {}, {}, {}, onApps = {}, update = "0.2.1") }
        shot("check") { CheckScreen(photos, false, {}, {}, {}, {}) }
        shot("text") { TextScreen({}, {}) }
        shot("waiting") { WaitingScreen(files(3), size, link, false, {}, {}, {}) }
        // After Copy or Share: the line that says to come back.
        shot("waiting-link-out", then = {
            compose.onNodeWithTag("keep-open", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.come_back))
        }) { WaitingScreen(files(3), size, link, true, {}, {}, {}, linkOut = true) }
        shot("scan") { ScanScreen(false, {}) {} }
        shot("offer", then = {
            centred("offer-parcel", "offer")
            centred("offer-parcel", "offer-note")
        }) { OfferScreen(offer, Storage.SHOWN_FOLDER, {}, {}) }
        shot("moving") { MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {}) }
        // Not on one network: the line about the same Wi-Fi, whole, under the progress.
        shot("moving-far", then = {
            compose.onNodeWithTag("nearby-hint", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.nearby_hint))
        }) {
            MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {}, hint = localized.getString(R.string.nearby_hint))
        }
        // The same with a VPN on: the line names it.
        shot("moving-far-vpn", then = {
            compose.onNodeWithTag("nearby-hint", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.vpn_hint))
        }) {
            MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {}, hint = localized.getString(R.string.vpn_hint))
        }
        // A sender before the other device accepted: the line, and no "0%".
        shot("moving-waiting", then = {
            compose.onNodeWithTag("waiting-accept", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.waiting_accept))
            assertEquals(0, compose.onAllNodesWithTag("progress", useUnmergedTree = true).fetchSemanticsNodes().size)
        }) {
            MovingScreen(localized.getString(R.string.sending), 0, null, null, lines, {}, {}, localized.getString(R.string.waiting_accept))
        }
        shot("contacting") { ContactingScreen({}, {}) }
        shot("lost") { LostScreen(62, 2, Lost.Reconnecting, 0, {}, {}) }
        shot("lost-no-network") { LostScreen(62, 2, Lost.NoNetwork, 0, {}, {}) }
        shot("lost-no-answer") { LostScreen(62, 4, Lost.NoAnswer, 0, {}, {}) }
        // Several files: the button opens their folder and says so.
        shot("done-received", then = {
            compose.onNodeWithTag("open-file").assertTextEquals(localized.getString(R.string.open_folder))
            doneShown()
        }) {
            DoneScreen(
                true,
                3,
                listOf(localized.getString(R.string.fact_contents) to files(3), localized.getString(R.string.fact_size) to size, localized.getString(R.string.fact_location) to Storage.SHOWN_FOLDER),
                null,
                true,
                {},
                {},
                {},
            )
        }
        shot("done-text", then = { doneShown(line = false) }) { DoneScreen(true, 0, listOf(localized.getString(R.string.fact_contents) to localized.getString(R.string.one_text), localized.getString(R.string.fact_size) to Format.bytes(21), localized.getString(R.string.fact_location) to Storage.SHOWN_FOLDER), "a text from the phone", false, {}, {}, {}) }
        shot("done-sent", then = { doneShown() }) { DoneScreen(false, 3, listOf(localized.getString(R.string.fact_contents) to files(3), localized.getString(R.string.fact_size) to size, localized.getString(R.string.fact_via) to localized.getString(R.string.route_wifi)), null, false, {}, {}, {}) }
        problem(Problem.Expired, "expired")
        problem(Problem.Stopped, "stopped")
        problem(Problem.Full, "full")
        problem(Problem.Declined, "declined")
        problem(Problem.NotFound, "notfound")
        problem(Problem.Cancelled, "cancelled")
        problem(Problem.Failed, "failed")
        shot("problem-camera") {
            ProblemScreen(
                stringResource(R.string.receive_title),
                ProblemView(
                    Icons.camera,
                    stringResource(R.string.camera_title),
                    stringResource(R.string.camera_text),
                    stringResource(R.string.open_settings),
                    stringResource(R.string.paste_link),
                ),
                null,
                {},
                {},
                {},
            )
        }
        shot("moving-cancel") {
            MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {})
            CancelDialog(62, {}, {})
        }
        // Asked before a running transfer is given to another device: it says
        // that the transfer stops, and each button does its own thing only.
        var kept = 0
        var freed = 0
        shot("free-ask", then = {
            compose.onNodeWithTag("free-text", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.free_text))
            compose.onNodeWithTag("free-keep").assertTextEquals(localized.getString(R.string.free_cancel))
            compose.onNodeWithTag("free-confirm").assertTextEquals(localized.getString(R.string.free_for_other))
            compose.onNodeWithTag("free-keep").performClick()
            compose.waitForIdle()
            check(kept == 1 && freed == 0) { "Cancel: kept $kept, freed $freed" }
            compose.onNodeWithTag("free-confirm").performClick()
            compose.waitForIdle()
            check(kept == 1 && freed == 1) { "Confirm: kept $kept, freed $freed" }
        }) {
            MovingScreen(localized.getString(R.string.sending), 62, speed, left, lines, {}, {}, onFree = {})
            FreeDialog({ kept++ }, { freed++ })
        }
        shot("settings") { SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {}) }
        shot("settings-off") { SettingsScreen(localized.getString(R.string.lang_id), Storage.SHOWN_FOLDER, false, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {}) }
        shot("language") {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {})
            LanguageDialog("", {}, {})
        }
        shot("history") { HistoryScreen(sampleHistory, {}, {}, {}, {}) }
        shot("history-empty") { HistoryScreen(emptyList(), {}, {}, {}, {}) }
        shot("history-delete-question") {
            HistoryScreen(sampleHistory, {}, {}, {}, {})
            DeleteEntryDialog(sampleHistory[0], {}, {})
        }
        shot("history-details") {
            val files = listOf(Listed("IMG_2041.jpg", 4_200_000), Listed("IMG_2042.jpg", 3_900_000), Listed("trip/notes.txt", 1_200))
            HistoryDetailsScreen(
                HistoryEntry(9, false, listOf("IMG_2041.jpg", "IMG_2042.jpg", "trip"), 3, 8_101_200, 1_766_400_000_000L, Outcome.Done, false, listOf("IMG_2041.jpg"), "Google Pixel 8", Session.Route.WiFi, 4_000, files),
                listOf(localized.getString(R.string.fact_size) to "8.1 MB", localized.getString(R.string.fact_device) to "Google Pixel 8", localized.getString(R.string.fact_location) to Storage.SHOWN_FOLDER),
                {}, {}, {},
            )
        }
        shot("history-clear") {
            HistoryScreen(sampleHistory, {}, {}, {}, {})
            ClearHistoryDialog({}, {})
        }
        shot("history-off") {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, false, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {})
            HistoryOffDialog({}, {})
        }
        val packages = readLicenceIndex(context.assets.open("licenses/index.json").bufferedReader().use { it.readText() })
        shot("licenses") { LicensesScreen(packages, "", {}, {}, {}) }
        shot("unreadable") { UnreadableDialog(listOf("IMG_2043.jpg", "trip/<U+202E>gpj.exe", "notes.txt"), true, {}, {}) }
        shot("unreadable-none") { UnreadableDialog(listOf("IMG_2043.jpg"), false, {}, {}) }
        // The end of About, which is below the fold on a phone.
        shot("about-end", then = { compose.onNodeWithTag("made-by").performScrollTo() }) {
            AboutScreen("0.1.0", {}, {}, {}, {}, {}, {})
        }
        // The camera on, as bright as it gets. After the others, so that they keep their numbers.
        shot("scan-camera", then = {
            // The hint stands under the camera box, not on the picture.
            val box = compose.onNodeWithTag("scan-box", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            val hint = compose.onNodeWithTag("scan-hint", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            assertTrue("the hint starts at ${hint.top}, the box ends at ${box.bottom}", hint.top >= box.bottom)
        }) {
            ScanScreen(true, {}) { m -> androidx.compose.foundation.layout.Box(m.background(androidx.compose.ui.graphics.Color.White)) }
        }
        // The licence list while searching, and one text.
        shot("licenses-search") { LicensesScreen(packages, "iroh", {}, {}, {}) }
        val iroh = packages.first { it.name == "iroh" }
        shot("licence-text") {
            LicenceTextScreen(iroh, context.assets.open("licenses/texts/" + iroh.text).bufferedReader().use { it.readLines() }, {})
        }
        // A text with paragraphs: their lines are joined, so no word stands alone on a line.
        val font = packages.first { it.name == "JetBrains Mono (font)" }
        shot("licence-text-font") {
            LicenceTextScreen(font, context.assets.open("licenses/texts/" + font.text).bufferedReader().use { it.readLines() }, {})
        }
        // Settings of the build that updates itself: "Check for updates" checks, and says what it found.
        var checks = 0
        fun updates(on: Boolean, status: Int) = UpdatesRow(on, localized.getString(status, "0.1.1"), {}, { checks++ })
        shot("settings-updates-off", then = {
            compose.onNodeWithTag("set-check").performScrollTo()
            compose.onNodeWithTag("updates-status", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.updates_idle))
            // The daily check is off, and a tap on "Check for updates" still checks.
            compose.onNodeWithTag("set-check").performClick()
            assertEquals(1, checks)
        }) {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {}, updates = updates(false, R.string.updates_idle))
        }
        // A newer version is out: the row says so, with the button and the link under it.
        shot("settings-update-out", then = {
            compose.onNodeWithTag("updates-notes").performScrollTo().assertIsDisplayed()
            compose.onNodeWithTag("updates-update").assertIsDisplayed()
        }) {
            SettingsScreen(
                localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {},
                updates = UpdatesRow(true, localized.getString(R.string.updates_out, "0.2.1"), {}, {}, out = true),
            )
        }
        // A check that did not work says why: the longest of the reasons.
        shot("settings-update-failed", then = {
            compose.onNodeWithTag("set-check").performScrollTo()
            compose.onNodeWithTag("updates-status", useUnmergedTree = true).assertIsDisplayed()
                .assertTextEquals(localized.getString(updateFailureText(UpdateFailure.TooMany)))
        }) {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {}, updates = updates(true, updateFailureText(UpdateFailure.TooMany)))
        }
        // The store build has no updater: no group for it, and the version on About is plain text.
        shot("settings-store", then = {
            for (tag in listOf("group-updates", "set-updates", "set-check", "updates-status")) {
                assertTrue(tag, compose.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
            }
            compose.onNodeWithTag("set-about").performScrollTo().assertIsDisplayed()
        }) {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {})
        }
        shot("whats-new") { WhatsNewScreen {} }
        shot("all-versions") { AllVersionsScreen(apps = true) {} }
        shot("update-question") { UpdateQuestionDialog {} }
        shot("about", then = {
            compose.onNodeWithTag("set-version").assertHasNoClickAction()
            compose.onNodeWithTag("version", useUnmergedTree = true).assertTextEquals("0.1.0")
            // Every row is tall enough to tap, at every text size.
            for (tag in listOf("set-website", "set-source", "set-privacy", "set-licenses")) {
                val height = compose.onNodeWithTag(tag).fetchSemanticsNode().size.height / real.density
                assertTrue("$tag is $height dp high", height >= 48f)
            }
        }) {
            AboutScreen("0.1.0", {}, {}, {}, {}, {}, {})
        }
        // Real files, so that the pictures are the ones the phone makes of them.
        val previews = listOf(
            Triple("IMG_2041.jpg", TestMedia.picture(context, "IMG_2041.jpg"), "image/jpeg"),
            Triple("clip.mp4", TestMedia.video(context), "video/mp4"),
            Triple("report.pdf", TestMedia.pdf(context), "application/pdf"),
        ).map { (name, uri, mime) -> Pick(name, false, listOf(Item(name, 2_400_000, 0, null, uri, mime) { -1 })) } +
            listOf(pick("song.mp3", 5_100_000), pick("backup.zip", 48_000_000), pick("notes.txt", 2_100), pick("data.bin", 900_000)) +
            Pick("Trip 2026", true, listOf(Item("Trip 2026/a.jpg", 311_000_000, 0) { -1 }))
        try {
            shot("check-previews", then = {
                compose.waitUntil(30_000) { compose.onAllNodesWithTag("check-thumb", useUnmergedTree = true).fetchSemanticsNodes().size == 2 }
            }) { CheckScreen(previews, false, {}, {}, {}, {}) }
            // The preview of the photo and of the video, and of a photo that gives no picture.
            fun reachable() {
                compose.onNodeWithTag("preview-close").performScrollTo().assertIsDisplayed()
                compose.onNodeWithTag("preview-remove").performScrollTo().assertIsDisplayed()
            }
            shot("preview-photo", then = {
                compose.waitUntil(30_000) { compose.onAllNodesWithTag("preview-picture", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                reachable()
            }) { PreviewScreen(previews[0], {}, {}) }
            shot("preview-video", then = {
                compose.waitUntil(30_000) { compose.onAllNodesWithTag("preview-play", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                reachable()
            }) { PreviewScreen(previews[1], {}, {}) }
            shot("preview-no-picture", then = {
                compose.waitUntil(30_000) { compose.onAllNodesWithTag("preview-icon", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                reachable()
            }) { PreviewScreen(pick("IMG_2046.jpg", 3_800_000), {}, {}) }
        } finally {
            TestMedia.deleteAll(context)
        }
        shot("camera-choice") {
            HomeScreen({}, {}, {}, {}, {})
            CameraDialog({}, {}, {})
        }
        // "Send feedback": the two choices, and the address on a phone with no mail app.
        shot("feedback-choice", then = {
            compose.onNodeWithTag("feedback-email").assertTextEquals(localized.getString(R.string.feedback_email))
            compose.onNodeWithTag("feedback-github").assertTextEquals(localized.getString(R.string.feedback_github))
        }) {
            HomeScreen({}, {}, {}, {}, {})
            FeedbackDialog({}, {}, {})
        }
        shot("feedback-no-mail", then = {
            compose.onNodeWithTag("feedback-address", useUnmergedTree = true).assertTextEquals(Feedback.ADDRESS)
            compose.onNodeWithTag("feedback-copy").assertTextEquals(localized.getString(R.string.feedback_copy))
        }) {
            HomeScreen({}, {}, {}, {}, {})
            NoMailDialog(Feedback.ADDRESS, {}, {})
        }
        // The names the devices give themselves: on the offer with the note about people you know, on the
        // sender's wait, in Settings and in the history. The longest name there can be must fit.
        val longest = "W".repeat(DeviceName.MAX)
        shot("offer-from", then = {
            compose.onNodeWithTag("offer-from", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.offer_from, "Chrome on Windows"))
            compose.onNodeWithText(localized.getString(R.string.offer_note, Storage.SHOWN_FOLDER), useUnmergedTree = true).assertExists()
        }) { OfferScreen(offer, Storage.SHOWN_FOLDER, {}, {}, from = "Chrome on Windows") }
        shot("offer-from-longest") { OfferScreen(offer, Storage.SHOWN_FOLDER, {}, {}, from = longest) }
        // Trusted devices: the offer in its longest steps, the notes, and the page in Settings.
        fun trusting(sending: Boolean) = TrustOffer(Session(sending), ByteArray(Trusted.SECRET), longest, if (sending) null else "0421")
        shot("trust-offer") { MovingScreen(localized.getString(R.string.sending), 62, speed, left, lines, {}, {}, trust = trusting(true)) }
        val asked = trusting(false).apply { trust() }
        shot("trust-compare") { MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {}, trust = asked) }
        val differed = trusting(false).apply { compared(false) }
        shot("trust-differed") { MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {}, trust = differed) }
        shot("offer-trusted") { OfferScreen(offer, Storage.SHOWN_FOLDER, {}, {}, from = "Google Pixel 8", trusted = true) }
        shot("code-same-name") { CodeScreen("0421", "Google Pixel 8", false, {}, {}, {}, sameName = true) }
        shot("code-renamed") { CodeScreen(null, longest, false, {}, {}, {}, renamed = "Google Pixel 8") }
        val trusted = listOf(
            TrustedDevice("a", "Google Pixel 8", ByteArray(Trusted.SECRET), 1_766_400_000_000L, true),
            TrustedDevice("b", longest, ByteArray(Trusted.SECRET), 1_766_400_000_000L),
        )
        shot("trusted") { TrustedScreen(trusted, {}, { _, _ -> }, {}) }
        shot("trusted-empty") { TrustedScreen(emptyList(), {}, { _, _ -> }, {}) }
        shot("trusted-remove") {
            TrustedScreen(trusted, {}, { _, _ -> }, {})
            RemoveTrustedDialog(trusted[1], {}, {})
        }
        shot("waiting-accept-named") {
            MovingScreen(localized.getString(R.string.sending), 0, null, null, lines, {}, {}, waiting = localized.getString(R.string.waiting_accept_named, "Linux computer"))
        }
        // Several receivers: while they run, at the end, at the limit, and the list for one more.
        fun receiver(name: String, percent: Int?, state: Int, active: Boolean, done: Boolean = false) =
            Receiver(Session(true), name, percent, localized.getString(state), if (done) Colors.Green else Colors.Body, active, done)
        shot("group-moving") {
            GroupScreen(
                listOf(
                    receiver("Google Pixel 8", 62, R.string.sending, true),
                    receiver(longest, 100, R.string.receiver_lost, true),
                    receiver("Ani", null, R.string.receiver_waiting, true),
                    receiver("Budi", null, R.string.done_bar, false, done = true),
                ),
                {}, {}, {}, {}, {},
            )
        }
        val ended = listOf(
            receiver("Google Pixel 8", null, R.string.done_bar, false, done = true),
            receiver(longest, null, R.string.receiver_declined, false),
        )
        shot("group-done") { GroupScreen(ended, {}, {}, {}, {}, {}) }
        shot("group-full") { GroupScreen(List(8) { ended[0] }, {}, null, {}, {}, {}) }
        shot("group-add") {
            ChooseScreen(
                files(3), size, listOf(Nearby.Device("a", "Google Pixel 8"), Nearby.Device("b", longest), Nearby.Device("c", "Ani")), null, true, {}, null, {},
                busyIds = setOf("a"), busyNames = setOf(longest),
            )
        }
        shot("device-name-dialog") {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {})
            DeviceNameDialog("", "Google Pixel 8", {}, {})
        }
        shot("settings-longest-name") {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, longest, {}, {}, {}, {}, {}, {}, {}, {})
        }
        shot("history-names") {
            HistoryScreen(
                listOf(
                    HistoryEntry(2, true, listOf("IMG_2041.jpg"), 1, 4_200_000, 1_766_400_000_000L, Outcome.Done, false, emptyList(), "Chrome on Windows"),
                    HistoryEntry(1, false, listOf("report.pdf"), 1, 2_400_000, 1_766_400_000_000L - 3_600_000, Outcome.Done, false, listOf("report.pdf"), longest),
                ),
                {}, {}, {}, {},
            )
        }
        // The phone fell to mobile data: what is left, and the two answers.
        shot("mobile-question", then = {
            compose.onNodeWithTag("mobile-text", useUnmergedTree = true)
                .assertTextEquals(localized.getString(R.string.mobile_question_text, Format.bytes(600_000_000)))
            compose.onNodeWithTag("mobile-continue").assertTextEquals(localized.getString(R.string.mobile_continue))
            compose.onNodeWithTag("mobile-stop").assertTextEquals(localized.getString(R.string.mobile_stop))
        }) {
            MovingScreen(localized.getString(R.string.receiving), 62, speed, left, lines, {}, {})
            MobileDataDialog(Format.bytes(600_000_000), {}, {})
        }
        // Sounds turned off: the row and its hint, after the others so that they keep their numbers.
        var opened = 0
        shot("settings-sounds-off", then = {
            compose.onNodeWithTag("set-sounds").performScrollTo()
            compose.onNodeWithTag("sounds-hint", useUnmergedTree = true).assertTextEquals(localized.getString(R.string.set_sounds_hint))
        }) {
            SettingsScreen(localized.getString(R.string.lang_system), Storage.SHOWN_FOLDER, true, "Google Pixel 8", {}, {}, {}, {}, {}, {}, {}, {}, sounds = false)
        }
        // The open box tells the app once, which is when the sound is played.
        shot("done-opened", then = {
            doneShown()
            compose.waitUntil(5_000) { opened > 0 }
            compose.waitForIdle()
            assertEquals("the box opened once", 1, opened)
        }) {
            DoneScreen(false, 1, listOf(localized.getString(R.string.fact_contents) to files(1)), null, false, {}, {}, {}, onOpened = { opened++ })
        }
        // The Receive tab and the page with the field. After the others, so that they keep their numbers.
        shot("receive", then = {
            compose.onNodeWithTag("receive-scan").assertIsDisplayed()
            compose.onNodeWithTag("receive-paste").assertIsDisplayed()
        }) { ReceiveScreen({}, {}, {}) }
        shot("paste") { PasteScreen("", false, {}) {} }
        shot("paste-bad-link", then = { compose.onNodeWithTag("bad-link").assertIsDisplayed() }) { PasteScreen("not a link", true, {}) {} }
        // What the Scan page says about a wrong code and about a picture without one.
        shot("scan-wrong-code") { ScanScreen(true, {}, ScanNotes().apply { wrongCode() }) {} }
        shot("scan-no-code") { ScanScreen(true, {}, ScanNotes().apply { noCodeInPicture() }) {} }
    }

    private val sampleHistory: List<HistoryEntry>
        get() {
            val at = 1_766_400_000_000L
            return listOf(
                HistoryEntry(5, true, listOf("IMG_2041.jpg", "IMG_2042.jpg", "IMG_2045.jpg"), 3, 14_200_000, at, Outcome.Done, false, emptyList()),
                HistoryEntry(4, false, listOf("Trip 2026"), 48, 311_000_000, at - 3_600_000, Outcome.Done, false, listOf("Trip 2026")),
                HistoryEntry(3, false, emptyList(), 1, 21, at - 7_200_000, Outcome.Done, true, emptyList()),
                HistoryEntry(2, true, listOf("big-video-with-a-very-long-name-that-goes-on.mp4"), 1, 1_900_000_000, at - 86_400_000, Outcome.Cancelled, false, emptyList()),
                HistoryEntry(1, false, listOf("report.pdf"), 1, 2_400_000, at - 172_800_000, Outcome.Failed, false, emptyList()),
            )
        }

    @Test
    fun indonesian() = shots("id", "id")

    @Test
    fun english() = shots("en", "en")

    /** Every screen at 320 dp wide with the text at 200 %: nothing may be cut off. */
    @Test
    fun narrowAndLarge() {
        shots("id-320dp-200", "id", narrow = true, fontScale = 2f)
        File(File(context.filesDir, "out/screens/id-320dp-200").apply { mkdirs() }, "clipping.txt").writeText(clipped.joinToString("\n"))
        assertTrue("text is clipped at 320 dp and 200 %:\n" + clipped.joinToString("\n"), clipped.isEmpty())
    }
}
