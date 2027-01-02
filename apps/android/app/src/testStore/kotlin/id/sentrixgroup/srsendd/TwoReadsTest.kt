package id.sentrixgroup.srsendd

import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** Two reads at once, such as a share that arrives while a pick is read: the end of the first is not the end of both. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class TwoReadsTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val work = ArrayList<() -> Unit>()
    private val root = File(context.cacheDir, "send")

    @Before
    fun queued() {
        Transfers.clear()
        Transfers.clearPicks()
        Transfers.sendRoot = root
        Transfers.onWorker = { work += it }
        Transfers.onMain = { it() }
    }

    @After
    fun real() {
        Transfers.dismissUnreadable()
        Transfers.clearPicks()
        root.deleteRecursively()
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        Transfers.onMain = { main.post(it) }
        Transfers.onWorker = { it() }
    }

    @Test
    fun theFirstReadThatEndsLeavesTheCopyOfTheSecondAlone() {
        Transfers.addUris(context, listOf(Uri.parse("content://nobody.example/1")))
        Transfers.addUris(context, listOf(Uri.parse("content://nobody.example/2")))
        // What the second read has copied so far. No pick holds it yet.
        val copy = File(root, "second/f").apply {
            parentFile!!.mkdirs()
            writeText("half")
        }
        work.removeAt(0)()
        assertTrue("the second read still runs", Transfers.reading)
        assertTrue("and its copy is still there", copy.exists())
        work.removeAt(0)()
        assertFalse(Transfers.reading)
    }
}
