package id.sentrixgroup.srsendd

import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

enum class Phase { Starting, Waiting, Connected, Offered, Running, Done, Failed }

class TopEntry(val name: String, val folder: Boolean, val files: Long, val bytes: Long)

class Summary(val files: Long, val bytes: Long, val text: Boolean, val top: List<TopEntry>) {
    companion object {
        fun parse(json: String?): Summary? {
            if (json == null) return null
            return try {
                val o = JSONObject(json)
                val top = o.getJSONArray("top")
                Summary(
                    o.getLong("files"),
                    o.getLong("bytes"),
                    o.getBoolean("text"),
                    List(top.length()) {
                        val t = top.getJSONObject(it)
                        TopEntry(t.getString("name"), t.getBoolean("folder"), t.getLong("files"), t.getLong("bytes"))
                    },
                )
            } catch (_: Exception) {
                null
            }
        }
    }
}

/**
 * One transfer as the screen sees it. The library calls [onEvent] on a thread
 * of its own; every change goes through the main thread.
 */
class Session(val sending: Boolean, val summary: Summary? = null) : Native.Listener {
    var handle = 0L
    var phase by mutableStateOf(Phase.Starting)
    var ticket by mutableStateOf<String?>(null)
    var offer by mutableStateOf<Summary?>(summary)
    var done by mutableLongStateOf(0)
    var total by mutableLongStateOf(0)
    var viaRelay by mutableStateOf<Boolean?>(null)
    var peerLocal by mutableStateOf<Boolean?>(null)
    var failure by mutableLongStateOf(0)
    var message by mutableStateOf<String?>(null)
    var files by mutableLongStateOf(0)
    var bytes by mutableLongStateOf(0)
    var receivedText by mutableStateOf<String?>(null)
    val received = mutableStateListOf<String>()
    val log = mutableStateListOf<String>()

    /** "WiFi" only when the peer's address is on a local network. */
    val route: String?
        get() = when {
            viaRelay == true -> "relay"
            viaRelay == false && peerLocal == true -> "WiFi"
            viaRelay == false -> "internet"
            else -> null
        }

    private val main = Handler(Looper.getMainLooper())

    override fun onEvent(handle: Long, kind: Int, text: String?, extra: String?, a: Long, b: Long) {
        main.post { apply(kind, text, extra, a, b) }
    }

    private fun apply(kind: Int, text: String?, extra: String?, a: Long, b: Long) {
        when (kind) {
            Native.TICKET -> {
                ticket = text
                offer = Summary.parse(extra)
                phase = Phase.Waiting
            }
            Native.CONNECTED -> {
                phase = Phase.Connected
                log += "connected"
            }
            Native.OFFER -> {
                offer = Summary.parse(extra)
                phase = Phase.Offered
            }
            Native.ACCEPTED -> {
                phase = Phase.Running
                done = a
            }
            Native.PATH -> {
                viaRelay = a == 1L
                log += if (a == 1L) "path: relay" else "path: direct"
            }
            Native.PEER_NETWORK -> {
                peerLocal = a == 1L
                log += "path: " + (if (a == 1L) "WiFi" else "internet")
            }
            Native.PROGRESS -> {
                phase = Phase.Running
                done = a
                total = b
            }
            Native.WAITING -> log += "waiting for the sender ($a)"
            Native.VIA_RELAY -> log += "trying the relay"
            Native.RECONNECTING -> log += "reconnecting ($a)"
            Native.FILE_DONE -> if (text != null) received += text
            Native.TEXT -> receivedText = text
            Native.WARNING -> log += "warning: $text"
            Native.DONE -> {
                files = a
                bytes = b
                phase = Phase.Done
            }
            Native.FAILED -> {
                failure = a
                message = text
                phase = Phase.Failed
            }
        }
    }
}
