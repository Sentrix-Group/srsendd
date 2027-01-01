package id.sentrixgroup.srsendd

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The lost connection screen says which of three things is wrong, and every tap answers. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class LostTest {
    @get:Rule val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private fun text(id: Int, vararg args: Any) = context.getString(id, *args)

    @Test
    fun eachStateHasItsOwnTitleAndButton() {
        var kind by mutableStateOf(Lost.NoNetwork)
        compose.setContent { LostScreen(40, 1, kind, 0, {}, {}) }
        compose.onNodeWithText(text(R.string.lost_title_no_network)).assertExists()
        compose.onNodeWithText(text(R.string.lost_open_wifi)).assertExists()
        kind = Lost.Reconnecting
        compose.onNodeWithText(text(R.string.lost_title)).assertExists()
        compose.onNodeWithText(text(R.string.reconnect_now)).assertExists()
        kind = Lost.NoAnswer
        compose.onNodeWithText(text(R.string.lost_title_no_answer)).assertExists()
        compose.onNodeWithText(text(R.string.lost_try_again)).assertExists()
    }

    @Test
    fun everyTapShowsSomethingEvenWhenTheEngineHasNothingNew() {
        var taps by mutableIntStateOf(0)
        var pressed = 0
        compose.setContent {
            LostScreen(40, 5, Lost.NoAnswer, taps, {}, {
                pressed++
                taps++
            })
        }
        compose.onNodeWithText(text(R.string.lost_no_answer_attempts, 5)).assertExists()
        compose.onNodeWithTag("reconnect").performClick()
        compose.onNodeWithText(text(R.string.lost_trying_now)).assertExists()
        check(pressed == 1) { "the button did not reach the handler" }
        // A second tap while the first answer is still shown answers again, and stays shown.
        compose.onNodeWithTag("reconnect").performClick()
        compose.onNodeWithText(text(R.string.lost_trying_now)).assertExists()
        check(pressed == 2)
    }

    @Test
    fun withoutANetworkTheTapSaysThatTheSettingsOpened() {
        var taps by mutableIntStateOf(0)
        compose.setContent { LostScreen(40, 1, Lost.NoNetwork, taps, {}, { taps++ }) }
        compose.onNodeWithText(text(R.string.lost_waiting_network)).assertExists()
        compose.onNodeWithTag("reconnect").performClick()
        compose.onNodeWithText(text(R.string.lost_opened_settings)).assertExists()
    }

    @Test
    fun theNotificationSaysWhatIsWrongWhileTheConnectionIsLost() {
        val session = Session(sending = false)
        session.apply(Native.PROGRESS, null, null, 1_000, 10_000)
        session.apply(Native.RECONNECTING, null, null, 1, 0)
        fun shown(): String =
            TransferService.build(context, session).extras.getCharSequence(android.app.Notification.EXTRA_TEXT).toString()
        val real = Link.addresses
        Link.online = false
        Link.addresses = { emptySet() }
        check(shown().startsWith(text(R.string.notification_no_network)) || text(R.string.notification_no_network) in shown()) { shown() }
        // A network without internet, such as this phone's own hotspot.
        Link.addresses = { setOf("192.0.2.1") }
        check(text(R.string.notification_looking) in shown()) { shown() }
        Link.addresses = real
        Link.online = true
        check(text(R.string.notification_reconnecting) in shown()) { shown() }
        session.apply(Native.RECONNECTING, null, null, Link.ATTEMPTS_BEFORE_NO_ANSWER.toLong(), 0)
        check(text(R.string.notification_no_answer) in shown()) { shown() }
        // Back to normal when data flows again.
        session.apply(Native.PROGRESS, null, null, 2_000, 10_000)
        check(text(R.string.notification_no_answer) !in shown())
    }

    @Test
    fun contactingTheSenderShowsNoPercentAndAdmitsItAfterAWhile() {
        compose.mainClock.autoAdvance = false
        compose.setContent { ContactingScreen({}, {}) }
        compose.onNodeWithText(text(R.string.contacting_title)).assertExists()
        compose.onNodeWithTag("progress").assertDoesNotExist()
        compose.mainClock.advanceTimeBy((SLOW_CONTACT_SECONDS + 1) * 1000L)
        compose.waitForIdle()
        compose.onNodeWithText(text(R.string.contacting_slow_title)).assertExists()
    }
}
