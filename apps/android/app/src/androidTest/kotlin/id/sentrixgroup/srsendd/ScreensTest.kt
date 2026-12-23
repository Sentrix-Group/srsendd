package id.sentrixgroup.srsendd

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.res.stringResource
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import java.util.Locale
import org.junit.Rule
import org.junit.Test

/**
 * Takes a picture of every screen, with sample data, in Indonesian (the copy of
 * the design) and in English. The CI job pulls them from the device and keeps
 * them next to the design.
 */
class ScreensTest {
    @get:Rule val compose = createComposeRule()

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
    private val link = "https://srsendd.sentrixgroup.id/r/#srs1endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)

    private fun shots(lang: String, tag: String) {
        val locale = Locale.forLanguageTag(tag)
        val config = Configuration(context.resources.configuration).apply { setLocale(locale) }
        val localized = context.createConfigurationContext(config)
        Locale.setDefault(locale)
        val dir = File(context.filesDir, "out/screens/$lang").apply { mkdirs() }
        var n = 0
        fun shot(name: String, content: @Composable () -> Unit) {
            current.value = {
                CompositionLocalProvider(LocalContext provides localized, LocalConfiguration provides config) { content() }
            }
            compose.waitForIdle()
            Thread.sleep(400)
            n++
            device.takeScreenshot(File(dir, "%02d-%s.png".format(n, name)))
        }
        val lines = listOf(
            Line(localized.getString(R.string.log_connecting), localized.getString(R.string.log_ok), Colors.Green),
            Line(localized.getString(R.string.log_via), localized.getString(R.string.route_wifi), Colors.Text),
            Line("IMG_2041.jpg", localized.getString(R.string.log_ok), Colors.Green),
            Line("3 files", "62%", Colors.Gold),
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
        compose.setContent { current.value() }
        shot("home") { HomeScreen({}, {}, {}, {}, {}) }
        shot("check") { CheckScreen(photos, false, {}, {}, {}, {}) }
        shot("text") { TextScreen({}, {}) }
        shot("waiting") { WaitingScreen("3 files", "14.2 MB", link, false, {}, {}, {}) }
        shot("scan") { ScanScreen("", false, false, {}, {}) {} }
        shot("offer") { OfferScreen(offer, Storage.SHOWN_FOLDER, {}, {}) }
        shot("moving") { MovingScreen(localized.getString(R.string.receiving), 62, "2.0 MB/s", "3 s left", lines, {}, {}) }
        shot("lost") { LostScreen(62, 2, {}, {}) }
        shot("done-received") {
            DoneScreen(
                true,
                3,
                listOf("Contents" to "3 files", "Size" to "14.2 MB", "Location" to Storage.SHOWN_FOLDER),
                null,
                true,
                {},
                {},
                {},
            )
        }
        shot("done-text") { DoneScreen(true, 0, listOf("Contents" to "1 text", "Size" to "21 B", "Location" to Storage.SHOWN_FOLDER), "a text from the phone", false, {}, {}, {}) }
        shot("done-sent") { DoneScreen(false, 3, listOf("Contents" to "3 files", "Size" to "14.2 MB", "Via" to "WiFi"), null, false, {}, {}, {}) }
        problem(Problem.Expired, "expired")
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
            MovingScreen(localized.getString(R.string.receiving), 62, "2.0 MB/s", "3 s left", lines, {}, {})
            CancelDialog(62, {}, {})
        }
    }

    @Test
    fun indonesian() = shots("id", "id")

    @Test
    fun english() = shots("en", "en")
}
