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
