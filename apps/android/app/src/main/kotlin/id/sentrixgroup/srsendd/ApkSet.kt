package id.sentrixgroup.srsendd

import java.io.EOFException
import java.io.File
import java.io.InputStream
import java.io.InterruptedIOException
import java.util.zip.CRC32
import java.util.zip.ZipEntry
import java.util.zip.ZipException
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/** An app made of several APKs as one file: a zip without compression, base.apk and the parts side by side. */
object ApkSet {
    const val BASE = "base.apk"
    const val LIMIT = 200

    /** The most bytes the end of a zip takes: its record and the longest comment. */
    const val TAIL = 22 + 65535

    /** The file is not such a set. */
    class NotAnApp : Exception()

    /** How many entries the end of a zip says it has, from the last bytes of the file. Null when the end is not there. */
    fun entries(tail: ByteArray): Int? {
        fun u16(at: Int) = (tail[at].toInt() and 0xff) or ((tail[at + 1].toInt() and 0xff) shl 8)
        for (i in tail.size - 22 downTo 0) {
            val record = tail[i] == 0x50.toByte() && tail[i + 1] == 0x4b.toByte() && tail[i + 2] == 5.toByte() && tail[i + 3] == 6.toByte()
            if (record && i + 22 + u16(i + 20) == tail.size) return u16(i + 10)
        }
        return null
    }

    /**
     * Reads a file from another device and gives every APK in it to [each].
     * [expected] is what [entries] said, so a file cut short is seen. A name
     * with a path, a name twice, more than [LIMIT] entries or no base.apk
     * throw [NotAnApp]; an entry that is not an APK is passed over.
     */
    fun read(input: InputStream, expected: Int, each: (String, InputStream) -> Unit) {
        if (expected > LIMIT) throw NotAnApp()
        val seen = HashSet<String>()
        try {
            ZipInputStream(input).use { zip ->
                while (true) {
                    val name = (zip.nextEntry ?: break).name
                    if (seen.size == expected || name.contains('/') || name.contains('\\') || !seen.add(name)) throw NotAnApp()
                    if (name.endsWith(".apk")) each(name, zip)
                }
            }
        } catch (_: ZipException) {
            throw NotAnApp()
        } catch (_: EOFException) {
            throw NotAnApp()
        }
        if (seen.size != expected || BASE !in seen) throw NotAnApp()
    }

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
