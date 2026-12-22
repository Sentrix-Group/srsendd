package id.sentrixgroup.srsendd

import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import java.io.File
import java.security.MessageDigest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/**
 * The app against the Linux command line. apps/android/scripts/interop.sh starts the
 * other side and hands over tickets in files, never in arguments or logs.
 */
class InteropTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** The camera dialog would cover the screen; the scanner itself is not what these tests are about. */
    @get:Rule val camera: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val shared = File("/data/local/tmp")
    /** The app's own files dir: the script reads it with run-as, which works on every Android version. */
    private val mine: File = File(context.filesDir, "out").apply { mkdirs() }

    @Before fun fresh() = Transfers.clear()

    private fun wait(tag: String, seconds: Long = 120) {
        compose.waitUntil(seconds * 1000) {
            compose.onAllNodes(androidx.compose.ui.test.hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()
        }
    }

    /** The link is not text on the screen (a QR is), so read it from the transfer. */
    private fun waitForTicket(seconds: Long = 120): String {
        compose.waitUntil(seconds * 1000) { Transfers.current?.ticket != null }
        return Transfers.link(Transfers.current!!.ticket!!)
    }

    private fun sha256(f: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        f.inputStream().use { input ->
            val buffer = ByteArray(1 shl 16)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    /** The CLI offers; this app accepts and the bytes arrive intact. */
    @Test
    fun receivesFromTheCommandLine() {
        val ticket = File(shared, "srsendd-ticket")
        assumeTrue("no ticket handed over", ticket.exists())
        val expected = File(shared, "srsendd-expect").readLines().filter { it.isNotBlank() }
            .associate { it.substringBefore("  ") to it.substringAfter("  ") }
        File(context.getExternalFilesDir(android.os.Environment.DIRECTORY_DOWNLOADS), "srsendd").deleteRecursively()
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithTag("tab-receive").performClick()
            compose.onNodeWithTag("ticket-input").performTextInput(ticket.readText().trim())
            compose.onNodeWithTag("receive").performClick()
            wait("accept")
            compose.onNodeWithTag("accept").performClick()
            wait("done", 300)
            val out = File(context.getExternalFilesDir(android.os.Environment.DIRECTORY_DOWNLOADS), "srsendd")
            val got = out.walkTopDown().filter { it.isFile }.associate { sha256(it) to it.name }
            assertEquals(expected.keys, got.keys)
            for ((hash, name) in expected) assertEquals(name, got[hash])
        }
    }

    /** This app offers files through a share; the CLI receives them intact. */
    @Test
    fun sendsToTheCommandLine() {
        assumeTrue("not run by the interop script", File(shared, "srsendd-send").exists())
        // Files in the system's download collection, shared by their media
        // URIs: what a gallery or a file manager hands over.
        val names = listOf("small.txt", "bigger.bin", "ünï cödé.txt")
        val uris = ArrayList<Uri>()
        val sums = ArrayList<String>()
        for (name in names) {
            val digest = MessageDigest.getInstance("SHA-256")
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, name)
                put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream")
                put(MediaStore.Downloads.RELATIVE_PATH, "Download/srsendd-test")
            }
            val uri = requireNotNull(context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values))
            context.contentResolver.openOutputStream(uri)!!.use { out ->
                fun put(bytes: ByteArray) {
                    digest.update(bytes)
                    out.write(bytes)
                }
                when (name) {
                    "small.txt" -> put("hello from the phone\n".toByteArray())
                    "bigger.bin" -> {
                        val chunk = ByteArray(1 shl 20) { (it * 31 + 7).toByte() }
                        repeat(64) { put(chunk) }
                    }
                    else -> put("non-ascii name".toByteArray())
                }
            }
            uris += uri
            sums += digest.digest().joinToString("") { "%02x".format(it) } + "  " + name
        }
        File(mine, "sent.sha256").writeText(sums.joinToString("\n") + "\n")
        val intent = Intent(context, MainActivity::class.java).apply {
            action = Intent.ACTION_SEND_MULTIPLE
            type = "*/*"
            putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
        }
        ActivityScenario.launch<MainActivity>(intent).use {
            val link = waitForTicket()
            assertTrue("a link", link.isNotEmpty())
            File(mine, "ticket").writeText(link)
            wait("done", 300)
            compose.onNodeWithTag("done").assertExists()
            assertEquals(Phase.Done, Transfers.current?.phase)
            assertEquals(3L, Transfers.current?.files)
        }
        for (uri in uris) context.contentResolver.delete(uri, null, null)
    }

    /** A text goes out as a text. */
    @Test
    fun sendsATextToTheCommandLine() {
        assumeTrue("not run by the interop script", File(shared, "srsendd-send-text").exists())
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithTag("choice-text").performClick()
            compose.onNodeWithTag("text-input").performTextInput("a text from the phone")
            compose.onNodeWithTag("make-link").performClick()
            File(mine, "ticket").writeText(waitForTicket())
            wait("done", 120)
        }
    }

    @Test
    fun onlyOtherAppsContentUrisAreAccepted() {
        val own = Uri.parse("content://${context.packageName}.files/x")
        assertEquals(false, Transfers.allowed(context, own))
        assertEquals(false, Transfers.allowed(context, Uri.parse("file:///etc/hosts")))
        assertEquals(false, Transfers.allowed(context, Uri.parse("content://${context.packageName}.debug.files/x")))
        assertEquals(true, Transfers.allowed(context, Uri.parse("content://media/external/downloads/1")))
    }
}
