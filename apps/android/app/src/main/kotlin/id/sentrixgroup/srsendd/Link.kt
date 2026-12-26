package id.sentrixgroup.srsendd

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Why a transfer in progress lost its connection, as the person should be told. */
enum class Lost {
    /** The phone has no network at all: only the phone's settings can help. */
    NoNetwork,

    /** There is a network and the engine is dialling again. */
    Reconnecting,

    /** There is a network and several attempts got no answer: the other side is gone or not listening. */
    NoAnswer,
}

/** What the phone knows about its own network, kept by [SrsenddApp]. */
object Link {
    /** Whether the phone has a default network (Wi-Fi, mobile data, a hotspot), validated or not. */
    var online by mutableStateOf(true)

    /** Whether the default network is mobile data: what a transfer would use, and pay for. */
    var cellular by mutableStateOf(false)

    /** Attempts without an answer after which the other side is the likelier cause. */
    const val ATTEMPTS_BEFORE_NO_ANSWER = 3

    fun lost(online: Boolean = this.online, attempt: Int): Lost = when {
        !online -> Lost.NoNetwork
        attempt >= ATTEMPTS_BEFORE_NO_ANSWER -> Lost.NoAnswer
        else -> Lost.Reconnecting
    }
}
