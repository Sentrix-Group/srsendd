package id.sentrixgroup.srsendd

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** An app that says the size of a file but hands it over through a pipe. Named in the manifest of the tests. */
class PipeProvider : ContentProvider() {
    override fun onCreate() = true

    override fun query(uri: Uri, projection: Array<String>?, selection: String?, args: Array<String>?, order: String?): Cursor =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply { addRow(arrayOf<Any>("voice.ogg", 5L)) }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val (read, write) = ParcelFileDescriptor.createPipe()
        Thread { runCatching { ParcelFileDescriptor.AutoCloseOutputStream(write).use { it.write("hello".toByteArray()) } } }.start()
        return read
    }

    override fun getType(uri: Uri) = "audio/ogg"

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, selection: String?, args: Array<String>?) = 0

    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<String>?) = 0
}

/**
 * The engine reads a file at any place and checks its length first: a pipe has neither, so it is copied.
 * On a device only: the pipes of the JVM tests are files with a length.
 */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class PipeFileTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Before
    fun direct() {
        Transfers.clear()
        Transfers.clearPicks()
        Transfers.onWorker = { it() }
        Transfers.onMain = { it() }
    }

    @After
    fun real() {
        Transfers.dismissUnreadable()
        Transfers.clearPicks()
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        Transfers.onMain = { main.post(it) }
    }

    @Test
    fun aFileThatComesThroughAPipeIsCopiedFirst() {
        Transfers.addUris(context, listOf(Uri.parse("content://pipes.example/1")))
        val item = Transfers.picks.single().items.single()
        assertEquals("voice.ogg", item.path)
        assertNotNull("a pipe cannot be read at any place: the app keeps a copy to send", item.temp)
        assertEquals(5, item.size)
        assertEquals("hello", File(item.temp, "f").readText())
    }
}
