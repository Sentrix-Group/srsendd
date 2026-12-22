package id.sentrixgroup.srsendd

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.IntentCompat
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

class MainActivity : ComponentActivity() {
    /** A ticket that came in as a link, to show in the receive field. */
    private var incoming by mutableStateOf("")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // A share is handled once, not again after a rotation.
        if (savedInstanceState == null) handle(intent)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Screen(incoming)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent?) {
        intent ?: return
        when (intent.action) {
            Intent.ACTION_VIEW -> incoming = intent.data?.toString().orEmpty()
            Intent.ACTION_SEND -> {
                val uri = intent.streamUri()
                if (uri != null) {
                    Transfers.sendUris(this, listOf(uri))
                } else {
                    intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.let { Transfers.sendText(it.toString()) }
                }
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                if (uris != null) Transfers.sendUris(this, uris)
            }
        }
        // Not changed here: the test runner finds its activity by this intent.
    }

    private fun Intent.streamUri(): Uri? = IntentCompat.getParcelableExtra(this, Intent.EXTRA_STREAM, Uri::class.java)
}

@Composable
private fun Screen(incoming: String) {
    val session = Transfers.current
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("srsendd " + (runCatching { Native.version() }.getOrNull() ?: ""))
        if (session == null) {
            Home(incoming)
        } else {
            Running(session)
        }
        if (session != null) {
            Text("Log", Modifier.testTag("log-title"))
            for (line in session.log) Text(line)
        }
    }
}

@Composable
private fun Home(incoming: String) {
    val context = LocalContext.current
    var text by remember { mutableStateOf("") }
    var ticket by remember(incoming) { mutableStateOf(incoming) }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) {
        Transfers.sendUris(context, it)
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) Transfers.sendTree(context, it)
    }
    Text("Send")
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button({ pickFiles.launch(arrayOf("*/*")) }, Modifier.testTag("pick-files")) { Text("Files") }
        Button({ pickFolder.launch(null) }, Modifier.testTag("pick-folder")) { Text("Folder") }
    }
    OutlinedTextField(
        text,
        { text = it },
        Modifier.fillMaxWidth().testTag("text-input"),
        label = { Text("Text to send") },
    )
    Button({ Transfers.sendText(text) }, Modifier.testTag("send-text")) { Text("Send text") }
    Text("Receive")
    OutlinedTextField(
        ticket,
        { ticket = it },
        Modifier.fillMaxWidth().testTag("ticket-input"),
        label = { Text("Link or ticket") },
    )
    Button({ Transfers.receive(context, ticket) }, Modifier.testTag("receive")) { Text("Receive") }
}

@Composable
private fun Running(session: Session) {
    val context = LocalContext.current
    Text(
        "state: ${session.phase}",
        Modifier.testTag("phase"),
    )
    session.route?.let { Text("via $it", Modifier.testTag("route")) }
    session.ticket?.let { ticket ->
        Text(Transfers.link(ticket), Modifier.testTag("ticket"))
        Button({
            val clip = ClipData.newPlainText("srsendd link", Transfers.link(ticket))
            clip.description.extras = android.os.PersistableBundle().apply {
                putBoolean("android.content.extra.IS_SENSITIVE", true)
            }
            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
        }) { Text("Copy link") }
    }
    session.offer?.let { offer ->
        Text(
            if (offer.text) "a text" else "${offer.files} files, ${offer.bytes} bytes",
            Modifier.testTag("offer"),
        )
        for (entry in offer.top) Text(safe(entry.name) + if (entry.folder) "/" else "")
    }
    if (session.phase == Phase.Offered) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button({ Transfers.answer(true) }, Modifier.testTag("accept")) { Text("Accept") }
            Button({ Transfers.answer(false) }, Modifier.testTag("decline")) { Text("Decline") }
        }
    }
    if (session.phase == Phase.Running) {
        Text("${session.done} / ${session.total}", Modifier.testTag("progress"))
    }
    session.receivedText?.let { Text(safe(it), Modifier.testTag("received-text")) }
    for (path in session.received) Text(safe(path))
    if (session.phase == Phase.Done) {
        Text("done: ${session.files} files, ${session.bytes} bytes", Modifier.testTag("done"))
    }
    if (session.phase == Phase.Failed) {
        Text("failed (${session.failure}): ${session.message}", Modifier.testTag("failed"))
    }
    if (session.phase == Phase.Done || session.phase == Phase.Failed) {
        Button({ Transfers.clear() }, Modifier.testTag("close")) { Text("Close") }
    } else {
        Button({ Transfers.stop() }, Modifier.testTag("stop")) { Text("Stop") }
    }
}

/** Text from a peer, with direction and control characters made visible. */
fun safe(text: String): String = buildString {
    for (ch in text) {
        val bad = Character.isISOControl(ch) ||
            Character.getType(ch) == Character.FORMAT.toInt() ||
            ch in '\u2028'..'\u2029'
        if (bad && ch != '\n') append("<U+%04X>".format(ch.code)) else append(ch)
    }
}
