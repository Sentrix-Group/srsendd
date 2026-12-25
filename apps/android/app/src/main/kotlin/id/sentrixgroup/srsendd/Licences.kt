package id.sentrixgroup.srsendd

import java.util.Locale
import org.json.JSONObject

/**
 * One package of the licence list, as `licenses.py` wrote it to
 * `assets/licenses/index.json`. [text] names its licence text in
 * `assets/licenses/texts/`, or is empty when the package ships no file.
 */
data class LicencePackage(
    val name: String,
    val version: String,
    val license: String,
    val repository: String,
    val text: String,
)

/** The packages of an `index.json`, in its order. */
fun readLicenceIndex(json: String): List<LicencePackage> {
    val packages = JSONObject(json).getJSONArray("packages")
    return List(packages.length()) { i ->
        val p = packages.getJSONObject(i)
        LicencePackage(p.getString("name"), p.getString("version"), p.getString("license"), p.getString("repository"), p.getString("text"))
    }
}

/** The packages whose name or licence has [query] in it, whatever its case. All of them for an empty query. */
fun matchingPackages(all: List<LicencePackage>, query: String): List<LicencePackage> {
    val wanted = query.trim().lowercase(Locale.ROOT)
    if (wanted.isEmpty()) return all
    return all.filter {
        it.name.lowercase(Locale.ROOT).contains(wanted) || it.license.lowercase(Locale.ROOT).contains(wanted)
    }
}

private val listItem = Regex("""^(\s*)(\(?[0-9A-Za-z]{1,3}[.)]|[-*•])\s+""")
private val ownLine = Regex("""^\s*(\[|(Copyright|COPYRIGHT)\b|\(c\)|©|https?://)""")
private val wordy = Regex("[0-9A-Za-z]")

private fun indentOf(line: String) = line.length - line.trimStart(' ', '\t').length

/**
 * The lines of a licence text for a narrow screen. The texts are wrapped at
 * about 75 characters, and a phone wraps them again, which leaves single words
 * on a line. So the lines of one paragraph become one line.
 *
 * A line is joined to the one before only when that one is long enough to have
 * been wrapped (50 characters) and the line continues it: indented the same,
 * or under the text of a list item. Blank lines, headings, list items, centred
 * lines, ruled lines, addresses and copyright lines stay as they are. In doubt nothing is joined. No
 * word is lost or moved.
 */
fun joinParagraphs(lines: List<String>): List<String> {
    val out = ArrayList<String>(lines.size)
    var before: String? = null
    var wanted = 0
    for (line in lines) {
        val last = before
        if (last != null && line.isNotBlank() && last.trimEnd().length >= 50 &&
            wordy.containsMatchIn(last) && wordy.containsMatchIn(line) &&
            !listItem.containsMatchIn(line) && !ownLine.containsMatchIn(line) && indentOf(line) == wanted
        ) {
            out[out.size - 1] = out[out.size - 1].trimEnd() + " " + line.trim()
            before = line
            continue
        }
        out.add(line)
        if (line.isBlank()) {
            before = null
        } else {
            before = line
            wanted = listItem.find(line)?.value?.length ?: indentOf(line)
        }
    }
    return out
}
