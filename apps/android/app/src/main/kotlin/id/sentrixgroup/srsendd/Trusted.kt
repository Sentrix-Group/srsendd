package id.sentrixgroup.srsendd

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.util.UUID

/**
 * A device the person chose to trust. [name] is what it called itself and
 * proves nothing: only [secret] does. Not a data class, because that would
 * print the secret.
 */
class TrustedDevice(
    val id: String,
    /** Cleaned; "" when it gave no name. */
    val name: String,
    internal val secret: ByteArray,
    val added: Long,
    val autoAccept: Boolean = false,
)

/** The trusted devices, oldest first, in a file of the app's private storage that is in no backup. */
object Trusted {
    /** The engine takes no more. */
    const val LIMIT = 32
    const val SECRET = 32
    private const val VERSION = 1

    var devices by mutableStateOf<List<TrustedDevice>>(emptyList())
        private set

    /** The question on the screen of the transfer after a code was compared. Closing it stores nothing. */
    var offer by mutableStateOf<TrustOffer?>(null)

    val full: Boolean get() = devices.size >= LIMIT

    private var file: File? = null

    fun init(dir: File) = use(File(dir, "trusted.bin"))

    internal fun use(target: File) {
        file = target
        devices = read(target)
    }

    fun get(id: String?): TrustedDevice? = devices.firstOrNull { it.id == id }

    /** The oldest device with this name. For a note or a question only, never to trust one. */
    fun named(name: String): TrustedDevice? =
        if (name.isEmpty()) null else devices.firstOrNull { it.name.equals(name, ignoreCase = true) }

    /** Stores a device, in place of the one with the id [replace] if that is set. False when it was not stored. */
    fun add(name: String, secret: ByteArray, replace: String? = null): Boolean {
        val rest = devices.filter { it.id != replace }
        if (secret.size != SECRET || rest.size >= LIMIT) return false
        val next = rest + TrustedDevice(UUID.randomUUID().toString(), DeviceName.clean(name).orEmpty(), secret, System.currentTimeMillis())
        if (!write(next)) return false
        devices = next
        Nearby.listChanged()
        return true
    }

    fun remove(id: String) {
        keep(devices.filter { it.id != id })
        Nearby.listChanged()
    }

    fun autoAccept(id: String, on: Boolean) = change(id) { TrustedDevice(it.id, it.name, it.secret, it.added, on) }

    fun rename(id: String, name: String) =
        change(id) { TrustedDevice(it.id, DeviceName.clean(name).orEmpty(), it.secret, it.added, it.autoAccept) }

    private fun change(id: String, to: (TrustedDevice) -> TrustedDevice) = keep(devices.map { if (it.id == id) to(it) else it })

    private fun keep(next: List<TrustedDevice>) {
        devices = next
        // A removed device must not come back at the next start: rather no list than the old one.
        if (!write(next)) file?.delete()
    }

    // ---- File ------------------------------------------------------------

    private fun write(list: List<TrustedDevice>): Boolean {
        val target = file ?: return false
        val temp = File(target.parentFile, target.name + ".tmp")
        return try {
            temp.outputStream().use { raw ->
                val out = DataOutputStream(raw.buffered())
                out.writeInt(VERSION)
                out.writeInt(list.size)
                for (d in list) {
                    out.writeUTF(d.id)
                    out.writeUTF(d.name)
                    out.write(d.secret)
                    out.writeLong(d.added)
                    out.writeBoolean(d.autoAccept)
                }
                out.flush()
                raw.fd.sync()
            }
            temp.renameTo(target)
        } catch (_: Exception) {
            temp.delete()
            false
        }
    }

    /** Anything that does not fit gives an empty list: then the codes are compared again. */
    private fun read(source: File): List<TrustedDevice> {
        if (!source.exists()) return emptyList()
        return try {
            DataInputStream(source.inputStream().buffered()).use { input ->
                if (input.readInt() != VERSION) return emptyList()
                val count = input.readInt()
                if (count !in 0..LIMIT) return emptyList()
                val list = List(count) {
                    val id = input.readUTF()
                    val name = DeviceName.clean(input.readUTF()).orEmpty()
                    val secret = ByteArray(SECRET).also { input.readFully(it) }
                    TrustedDevice(id, name, secret, input.readLong(), input.readBoolean())
                }
                if (input.read() != -1 || list.distinctBy { it.id }.size != count) emptyList() else list
            }
        } catch (_: Exception) {
            emptyList()
        }
    }
}

/**
 * "Trust this device", offered with the transfer that followed a compared
 * code. With [code] this is the receiver: the library only has the sender's
 * word that the codes were the same, so its own person is asked first.
 */
class TrustOffer(val session: Session, private var secret: ByteArray?, private val picked: String?, val code: String?) {
    enum class Step { Offer, Compare, SameName, Full, Differed, Stored, NotStored }

    var step by mutableStateOf(Step.Offer)
        private set

    /** What the sender tapped, or what the sender of this transfer calls itself. "" when it has no name. */
    val name: String get() = DeviceName.clean(picked ?: session.peer.orEmpty()).orEmpty()

    fun trust() {
        if (code != null) step = Step.Compare else next()
    }

    /** The receiver's answer. Not the same, or not sure: the secret is dropped. */
    fun compared(same: Boolean) {
        if (same) {
            next()
        } else {
            secret = null
            step = Step.Differed
        }
    }

    private fun next() {
        when {
            Trusted.named(name) != null -> step = Step.SameName
            Trusted.full -> step = Step.Full
            else -> store(null)
        }
    }

    /** [replace] is the id of the entry that goes, or null to keep all. */
    fun store(replace: String?) {
        val fresh = secret
        step = if (fresh != null && Trusted.add(name, fresh, replace)) Step.Stored else Step.NotStored
        secret = null
    }
}
