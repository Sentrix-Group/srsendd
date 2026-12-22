package id.sentrixgroup.srsendd

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File

/** Serves files of the test's own cache, as a file manager would. */
class TestProvider : ContentProvider() {
    companion object {
        const val AUTHORITY = "id.sentrixgroup.srsendd.testfiles"

        fun dir(context: android.content.Context) = File(context.cacheDir, "provided").apply { mkdirs() }

        fun uri(name: String): Uri = Uri.parse("content://$AUTHORITY/${Uri.encode(name)}")
    }

    override fun onCreate() = true

    private fun file(uri: Uri) = File(dir(context!!), uri.lastPathSegment ?: "")

    override fun query(
        uri: Uri,
        projection: Array<String>?,
        selection: String?,
        selectionArgs: Array<String>?,
        sortOrder: String?,
    ): Cursor {
        val f = file(uri)
        val cursor = MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE))
        cursor.addRow(arrayOf(f.name, f.length()))
        return cursor
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY)

    override fun getType(uri: Uri): String = "application/octet-stream"

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<String>?) = 0

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<String>?) = 0
}
