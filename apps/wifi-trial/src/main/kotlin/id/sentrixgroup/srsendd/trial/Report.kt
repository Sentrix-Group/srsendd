package id.sentrixgroup.srsendd.trial

import java.util.Locale

/** The network at one moment. [sameWifi]: null when there was no Wi-Fi before. */
data class Look(val wifi: Boolean, val sameWifi: Boolean?, val internet: Boolean, val via: String)

/** What the phone is and how it was set at the start. */
data class Phone(val maker: String, val model: String, val android: String, val api: Int, val location: Boolean, val vpn: Boolean)

/** What was seen in one attempt besides its steps. */
class Seen {
    var during: Look? = null
    var band: String? = null
    var screenOff = false
    var vpn = false
    var otherAddress = false
    var unnamed = false

    /** C: what the search and the waiting saw. Null for the way with the code. */
    var air: Air? = null
}

/** Other Wi-Fi Direct devices seen at once, answers to the search for services, and how often it looked and was searching. */
data class Air(val devices: Int = 0, val answers: Int = 0, val searching: Int = 0, val looks: Int = 0)

/** The result as text. Only words, numbers and what the maker calls the phone go in. */
object Report {
    fun text(phone: Phone, role: Role, rounds: Int, machine: Machine, moved: Map<Int, Moved>, seen: Map<Int, Seen>, before: Look?, after: Look?, back: String?): String = buildString {
        val good = machine.attempts.count { it.fail == null }
        appendLine("srsendd trial 2")
        appendLine("Perangkat: ${phone.maker} ${phone.model}, Android ${phone.android} (API ${phone.api})")
        appendLine("Cara: ${role.words}")
        appendLine("Berhasil: $good dari ${maxOf(rounds, machine.attempts.size)}")
        appendLine("Lokasi: ${on(phone.location)}, VPN: ${on(phone.vpn)}")
        appendLine("Sebelum: ${look(before)}")
        for (a in machine.attempts) {
            appendLine()
            appendLine("Percobaan ${a.number}: ${a.fail?.let { "GAGAL, " + it.words } ?: "berhasil"}${again(a)}")
            if (!role.driver) appendLine("- Putaran di HP pengirim: ${a.round ?: "tidak pernah bertemu"}")
            for (n in machine.notes.filter { it.attempt == a.number }) {
                val tries = if (n.tries > 1) ", diminta ${n.tries} kali" else ""
                appendLine("- ${n.step.words}: ${seconds(n.millis)}$tries${n.fail?.let { ", GAGAL: " + it.words } ?: ""}")
            }
            moved[a.number]?.let {
                appendLine("- Kecepatan kirim ${speed(it.bytes, it.sentMillis)}, terima ${speed(it.bytes, it.receivedMillis)}")
            }
            seen[a.number]?.let { s ->
                s.air?.let { appendLine("- Perangkat Wi-Fi Direct terlihat: ${it.devices}, jawaban layanan: ${it.answers}, sedang mencari: ${it.searching} dari ${it.looks} kali dicek") }
                if (s.unnamed) appendLine("- Sistem tidak menyebut alamat grup, dipakai alamat kartu jaringannya")
                if (s.otherAddress) appendLine("- Alamat grup dari sistem tidak cocok, dipakai yang sebenarnya")
                s.band?.let { appendLine("- Pita: $it") }
                s.during?.let { appendLine("- Selama data: ${look(it)}, VPN ${on(s.vpn)}") }
                if (machine.notes.any { it.attempt == a.number && it.step == Step.Data }) appendLine("- Layar mati selama data: ${if (s.screenOff) "ya" else "tidak"}")
            }
        }
        appendLine()
        appendLine("Sesudah: ${look(after)}")
        if (back != null) appendLine(back)
    }.trimEnd()

    private fun again(a: Attempt) = if (a.redone > 0) ", grup diulang ${a.redone} kali" else ""

    private fun on(value: Boolean) = if (value) "menyala" else "mati"

    private fun look(l: Look?): String {
        if (l == null) return "tidak sempat dicek"
        val wifi = when {
            !l.wifi -> "tidak tersambung"
            l.sameWifi == false -> "tersambung, bukan sambungan yang sama"
            else -> "tersambung"
        }
        return "Wi-Fi biasa $wifi, internet ${if (l.internet) "ada" else "tidak ada"} (jalur ${l.via})"
    }

    fun seconds(millis: Long): String = String.format(Locale.forLanguageTag("id"), "%.1f detik", millis / 1000.0)

    fun speed(bytes: Long, millis: Long): String =
        String.format(Locale.forLanguageTag("id"), "%.1f MB/detik", bytes / 1000.0 / millis.coerceAtLeast(1))
}
