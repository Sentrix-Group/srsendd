package id.sentrixgroup.srsendd

/** What a file is, for the icon of its row on the check screen. */
enum class Kind { Photo, Video, Audio, Pdf, Document, Archive, Other }

private val documentTypes = setOf(
    "application/msword",
    "application/rtf",
    "application/epub+zip",
    "application/json",
    "application/xml",
)

private val archiveTypes = setOf(
    "application/zip",
    "application/gzip",
    "application/x-gzip",
    "application/x-tar",
    "application/x-7z-compressed",
    "application/x-rar-compressed",
    "application/vnd.rar",
    "application/x-bzip2",
    "application/x-xz",
    "application/zstd",
    "application/java-archive",
    "application/vnd.android.package-archive",
)

private val byExtension: Map<String, Kind> = buildMap {
    for (e in listOf("jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "avif", "svg", "dng")) put(e, Kind.Photo)
    for (e in listOf("mp4", "m4v", "mkv", "mov", "webm", "avi", "3gp", "mpg", "mpeg")) put(e, Kind.Video)
    for (e in listOf("mp3", "m4a", "aac", "flac", "ogg", "oga", "opus", "wav", "mid", "amr")) put(e, Kind.Audio)
    put("pdf", Kind.Pdf)
    for (e in listOf("txt", "md", "rtf", "doc", "docx", "odt", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "epub", "html", "htm", "json", "xml")) put(e, Kind.Document)
    for (e in listOf("zip", "gz", "tgz", "tar", "7z", "rar", "bz2", "xz", "zst", "jar", "apk")) put(e, Kind.Archive)
}

private fun byType(type: String): Kind? = when {
    type.startsWith("image/") -> Kind.Photo
    type.startsWith("video/") -> Kind.Video
    type.startsWith("audio/") || type == "application/ogg" -> Kind.Audio
    type == "application/pdf" -> Kind.Pdf
    type.startsWith("text/") || type in documentTypes ||
        type.startsWith("application/vnd.openxmlformats-officedocument") ||
        type.startsWith("application/vnd.oasis.opendocument") ||
        type.startsWith("application/vnd.ms-") -> Kind.Document
    type in archiveTypes -> Kind.Archive
    // "application/octet-stream", a type nobody knows or none at all say nothing.
    else -> null
}

/** The kind the MIME type names; when the type says nothing, the kind the end of the name does. */
fun kindOf(mime: String?, name: String): Kind {
    val type = mime.orEmpty().substringBefore(';').trim().lowercase()
    byType(type)?.let { return it }
    val last = name.substringAfterLast('/')
    val extension = last.substringAfterLast('.', "").lowercase()
    return byExtension[extension] ?: Kind.Other
}
