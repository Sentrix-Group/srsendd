package id.sentrixgroup.srsendd

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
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

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val shared = File("/data/local/tmp")
    private val mine: File = requireNotNull(context.getExternalFilesDir(null))

    @Before fun fresh() = Transfers.clear()

    private fun wait(tag: String, seconds: Long = 120) {
        compose.waitUntil(seconds * 1000) {
            compose.onAllNodes(androidx.compose.ui.test.hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()
        }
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
        // The provider lives in the test package, so it sees that package's cache.
        val provided = TestProvider.dir(InstrumentationRegistry.getInstrumentation().context)
        provided.deleteRecursively()
        provided.mkdirs()
        val names = listOf("small.txt", "bigger.bin", "ünï cödé.txt")
        File(provided, names[0]).writeText("hello from the phone\n")
        File(provided, names[1]).outputStream().use { out ->
            val chunk = ByteArray(1 shl 20) { (it * 31 + 7).toByte() }
            repeat(64) { out.write(chunk) }
        }
        File(provided, names[2]).writeText("non-ascii name")
        File(mine, "sent.sha256").writeText(
            names.joinToString("\n") { sha256(File(provided, it)) + "  " + it } + "\n",
        )
        val uris = ArrayList(names.map { TestProvider.uri(it) })
        val intent = Intent(context, MainActivity::class.java).apply {
            action = Intent.ACTION_SEND_MULTIPLE
            type = "*/*"
            putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ActivityScenario.launch<MainActivity>(intent).use {
            wait("ticket")
            val link = Transfers.current?.ticket?.let { Transfers.link(it) }
            assertTrue("a link", link != null)
            File(mine, "ticket").writeText(link!!)
            wait("done", 300)
            compose.onNodeWithTag("done").assertIsDisplayed()
            assertEquals(Phase.Done, Transfers.current?.phase)
            assertEquals(3L, Transfers.current?.files)
        }
    }

    /** A text goes out as a text. */
    @Test
    fun sendsATextToTheCommandLine() {
        assumeTrue("not run by the interop script", File(shared, "srsendd-send-text").exists())
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithTag("text-input").performTextInput("a text from the phone")
            compose.onNodeWithTag("send-text").performClick()
            wait("ticket")
            File(mine, "ticket").writeText(Transfers.link(requireNotNull(Transfers.current?.ticket)))
            wait("done", 120)
        }
    }

    @Test
    fun aSecondAppUriIsRefusedWhenItIsOurOwn() {
        val own = Uri.parse("content://${context.packageName}.files/x")
        assertEquals(null, Transfers.sendUris(context, listOf(own)))
        assertEquals(null, Transfers.sendUris(context, listOf(Uri.parse("file:///etc/hosts"))))
    }
}
