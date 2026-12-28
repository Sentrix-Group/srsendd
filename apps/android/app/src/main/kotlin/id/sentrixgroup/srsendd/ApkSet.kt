package id.sentrixgroup.srsendd

import java.io.File
import java.io.InterruptedIOException
import java.util.zip.CRC32
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** An app made of several APKs as one file: a zip without compression, base.apk and the parts side by side. */
object ApkSet {
    const val BASE = "base.apk"

    /** Writes [base] and [splits] into [out]. Throws when a file cannot be read, two have one name, or [stop] says so. */
    fun write(out: File, base: File, splits: List<File>, stop: () -> Boolean = { false }) {
        val parts = listOf(BASE to base) + splits.map { it.name to it }
        require(parts.map { it.first }.toSet().size == parts.size) { "a name twice" }
        val buffer = ByteArray(1 shl 16)
        fun read(file: File, each: (Int) -> Unit) = file.inputStream().use { input ->
            while (true) {
                if (stop()) throw InterruptedIOException()
                val n = input.read(buffer)
                if (n < 0) break
                each(n)
            }
        }
        ZipOutputStream(out.outputStream().buffered()).use { zip ->
            zip.setMethod(ZipOutputStream.STORED)
            for ((name, file) in parts) {
                // A stored entry says its size and checksum before its bytes.
                val crc = CRC32()
                var size = 0L
                read(file) {
                    crc.update(buffer, 0, it)
                    size += it
                }
                val entry = ZipEntry(name)
                entry.size = size
                entry.compressedSize = size
                entry.crc = crc.value
                zip.putNextEntry(entry)
                read(file) { zip.write(buffer, 0, it) }
                zip.closeEntry()
            }
        }
    }
}
