package id.sentrixgroup.srsendd

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** All of "No shared Wi-Fi?" can be reached on small screens, upright and turned, with large text, in both languages. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class NoWifiPageTest {
    @get:Rule val compose = createComposeRule()

    private val english = InstrumentationRegistry.getInstrumentation().targetContext
    private val indonesian = english.createConfigurationContext(
        android.content.res.Configuration(english.resources.configuration).apply { setLocale(java.util.Locale("id")) },
    )
    private val shown = mutableStateOf<@Composable () -> Unit>({})
    private val strings = mutableStateOf(english)
    private val fontScale = mutableStateOf(1f)
    private val turned = mutableStateOf(false)

    private fun everywhere(check: () -> Unit) {
        compose.setContent {
            CompositionLocalProvider(LocalContext provides strings.value, LocalDensity provides Density(LocalDensity.current.density, fontScale.value)) {
                Box(if (turned.value) Modifier.size(480.dp, 300.dp) else Modifier.size(300.dp, 480.dp)) { shown.value() }
            }
        }
        for (language in listOf(english, indonesian)) {
            for (scale in listOf(1f, 2f)) {
                for (side in listOf(false, true)) {
                    strings.value = language
                    fontScale.value = scale
                    turned.value = side
                    compose.waitForIdle()
                    check()
                }
            }
        }
    }

    @Test
    fun thePageScrollsToItsEndAndBothButtonsWork() {
        val taps = ArrayList<String>()
        shown.value = { NoWifiScreen({ taps += "hotspot" }, { taps += "wifi" }, {}, visibleAs = "Satya") }
        everywhere {
            taps.clear()
            compose.onNodeWithTag("open-hotspot").performScrollTo().assertIsDisplayed().performClick()
            compose.onNodeWithTag("open-wifi").performScrollTo().assertIsDisplayed().performClick()
            assertEquals(listOf("hotspot", "wifi"), taps)
            compose.onNodeWithTag("visible-as").performScrollTo().assertIsDisplayed()
            compose.onNodeWithTag("no-wifi-off").performScrollTo().assertIsDisplayed()
            compose.onNodeWithText(strings.value.getString(R.string.no_wifi)).assertExists()
        }
    }

    @Test
    fun theEntryOnReceiveCanBeReached() {
        var taps = 0
        shown.value = { ReceiveScreen({}, {}, {}, visibleAs = "Satya", onNoWifi = { taps++ }) }
        everywhere { compose.onNodeWithTag("no-wifi").performScrollTo().assertIsDisplayed().performClick() }
        assertEquals(8, taps)
    }
}
