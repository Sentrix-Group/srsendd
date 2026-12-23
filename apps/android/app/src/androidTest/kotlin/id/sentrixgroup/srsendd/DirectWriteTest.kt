package id.sentrixgroup.srsendd

import android.os.Build
import android.os.Environment
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Test

/**
 * Records, per Android version, whether the File API can create a file in
 * Download without a storage permission. It does not assert: it is the
 * evidence for why received files go through MediaStore. The CI log prints it.
 */
class DirectWriteTest {
    @Test
    fun recordWhetherDownloadCanBeWrittenDirectly() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val dir = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "srsendd-direct")
        val result = try {
            dir.mkdirs()
            val file = File(dir, "probe.txt")
            file.writeText("probe")
            file.renameTo(File(dir, "probe-renamed.txt"))
            val ok = File(dir, "probe-renamed.txt").exists()
            File(dir, "probe-renamed.txt").delete()
            file.delete()
            dir.delete()
            if (ok) "allowed" else "created but not renamed"
        } catch (e: Exception) {
            "refused: ${e.javaClass.simpleName}"
        }
        val line = "DIRECT-WRITE api=${Build.VERSION.SDK_INT} download=$result"
        File(File(context.filesDir, "out").apply { mkdirs() }, "directwrite.txt").writeText(line + "\n")
        println(line)
        android.util.Log.i("srsendd-test", line)
    }
}
