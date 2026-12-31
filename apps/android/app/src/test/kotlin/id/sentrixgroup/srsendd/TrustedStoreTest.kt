package id.sentrixgroup.srsendd

import java.io.DataOutputStream
import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class TrustedStoreTest {
    private lateinit var dir: File
    private lateinit var file: File

    // Made up: the secret of nobody.
    private fun secret(n: Int) = ByteArray(Trusted.SECRET) { n.toByte() }

    @Before
    fun setUp() {
        dir = Files.createTempDirectory("srsendd-trusted").toFile()
        file = File(dir, "trusted-store.bin")
        Trusted.use(file)
        Trusted.offer = null
    }

    @After
    fun tearDown() {
        dir.deleteRecursively()
        Trusted.use(file)
    }

    private fun names() = Trusted.devices.map { it.name }

    @Test
    fun aDeviceComesBackAfterARestartWithAutomaticAcceptOff() {
        assertTrue(Trusted.add("Budi\u202e's\nphone", secret(1)))
        Trusted.use(file)
        val device = Trusted.devices.single()
        assertEquals("Budi's phone", device.name)
        assertArrayEquals(secret(1), device.secret)
        assertFalse(device.autoAccept)
        Trusted.autoAccept(device.id, true)
        Trusted.use(file)
        assertTrue(Trusted.get(device.id)!!.autoAccept)
        assertFalse("no half written file is left", File(dir, file.name + ".tmp").exists())
    }

    @Test
    fun aNameIsCutAndMayBeMissing() {
        Trusted.add("x".repeat(500), secret(1))
        Trusted.add("\u200b", secret(2))
        assertEquals(listOf("x".repeat(DeviceName.MAX), ""), names())
        assertNull("no name matches no name", Trusted.named(""))
    }

    @Test
    fun removingIsKeptAfterARestart() {
        Trusted.add("A", secret(1))
        Trusted.add("B", secret(2))
        Trusted.remove(Trusted.devices[0].id)
        assertEquals(listOf("B"), names())
        Trusted.use(file)
        assertEquals(listOf("B"), names())
    }

    @Test
    fun aRemovedDeviceDoesNotComeBackWhenTheFileCannotBeWritten() {
        Trusted.add("A", secret(1))
        // A folder in the place of the temporary file: nothing can be written.
        File(dir, file.name + ".tmp/x").mkdirs()
        Trusted.remove(Trusted.devices[0].id)
        assertTrue(Trusted.devices.isEmpty())
        Trusted.use(file)
        assertTrue(Trusted.devices.isEmpty())
        assertFalse("and a new one is not said to be stored", Trusted.add("B", secret(2)))
        assertTrue(Trusted.devices.isEmpty())
    }

    @Test
    fun thereAreAtMost32AndAFullListCanStillReplace() {
        repeat(Trusted.LIMIT) { assertTrue(Trusted.add("d$it", secret(it))) }
        assertTrue(Trusted.full)
        assertFalse(Trusted.add("one more", secret(99)))
        val old = Trusted.devices[3]
        assertTrue(Trusted.add("d3", secret(99), replace = old.id))
        assertEquals(Trusted.LIMIT, Trusted.devices.size)
        assertNull(Trusted.get(old.id))
        Trusted.use(file)
        assertEquals(Trusted.LIMIT, Trusted.devices.size)
        assertArrayEquals(secret(99), Trusted.devices.last().secret)
    }

    @Test
    fun aReplacedDeviceStartsWithAutomaticAcceptOff() {
        Trusted.add("A", secret(1))
        val old = Trusted.devices.single().id
        Trusted.autoAccept(old, true)
        Trusted.add("A", secret(2), replace = old)
        assertFalse(Trusted.devices.single().autoAccept)
        assertNotEquals(old, Trusted.devices.single().id)
    }

    @Test
    fun aSecretOfAnotherLengthIsNotStored() {
        assertFalse(Trusted.add("A", ByteArray(31)))
        assertTrue(Trusted.devices.isEmpty())
    }

    @Test
    fun damagedDataIsAnEmptyList() {
        Trusted.add("A", secret(1))
        Trusted.add("B", secret(2))
        val good = file.readBytes()
        val bad = listOf(
            byteArrayOf(),
            byteArrayOf(1, 2, 3),
            good + 0,
            ByteArray(200) { -1 },
            byteArrayOf(0, 0, 0, 9) + good.drop(4),
        ) + (1 until good.size).map { good.copyOf(it) }
        for (bytes in bad) {
            file.writeBytes(bytes)
            Trusted.use(file)
            assertTrue("${bytes.size} bytes", Trusted.devices.isEmpty())
        }
        // More than the engine takes.
        DataOutputStream(file.outputStream()).use { out ->
            out.writeInt(1)
            out.writeInt(33)
            repeat(33) {
                out.writeUTF("id$it")
                out.writeUTF("n")
                out.write(secret(it))
                out.writeLong(1)
                out.writeBoolean(true)
            }
        }
        Trusted.use(file)
        assertTrue(Trusted.devices.isEmpty())
        // And it can be used again.
        assertTrue(Trusted.add("C", secret(3)))
        Trusted.use(file)
        assertEquals(listOf("C"), names())
    }

    @Test
    fun printingADeviceOrAnOfferDoesNotShowTheSecret() {
        val s = ByteArray(Trusted.SECRET) { 0x5A }
        Trusted.add("A", s)
        val offer = TrustOffer(Session(sending = false), s, "A", "0421")
        for (text in listOf(Trusted.devices.toString(), Trusted.devices.single().toString(), offer.toString())) {
            assertFalse(text, "90, 90" in text || "5a5a" in text.lowercase())
        }
    }

    // ---- The offer -------------------------------------------------------

    @Test
    fun theSenderIsNotAskedAboutTheCodeAgain() {
        val offer = TrustOffer(Session(sending = true), secret(1), "Budi", null)
        assertTrue("nothing is stored by itself", Trusted.devices.isEmpty())
        offer.trust()
        assertEquals(TrustOffer.Step.Stored, offer.step)
        assertEquals(listOf("Budi"), names())
        // A second tap that was on its way stores nothing more.
        offer.store(null)
        assertEquals(1, Trusted.devices.size)
    }

    @Test
    fun theReceiverStoresOnlyAfterItsPersonSaidTheCodesWereTheSame() {
        val session = Session(sending = false).apply { peer = "Budi" }
        val no = TrustOffer(session, secret(1), null, "0421")
        no.trust()
        assertEquals(TrustOffer.Step.Compare, no.step)
        assertTrue(Trusted.devices.isEmpty())
        no.compared(false)
        assertEquals(TrustOffer.Step.Differed, no.step)
        // The secret is gone: nothing can store it any more.
        no.store(null)
        assertTrue(Trusted.devices.isEmpty())

        val yes = TrustOffer(session, secret(1), null, "0421")
        yes.trust()
        yes.compared(true)
        assertEquals(TrustOffer.Step.Stored, yes.step)
        assertEquals(listOf("Budi"), names())
    }

    @Test
    fun aNameThatIsThereAlreadyIsReplacedOrKeptTwice() {
        Trusted.add("Budi", secret(1))
        val first = TrustOffer(Session(sending = true), secret(2), "budi", null)
        first.trust()
        assertEquals(TrustOffer.Step.SameName, first.step)
        assertEquals(1, Trusted.devices.size)
        first.store(null)
        assertEquals(2, Trusted.devices.size)
        val second = TrustOffer(Session(sending = true), secret(3), "Budi", null)
        second.trust()
        second.store(assertThere(Trusted.named("Budi")).id)
        assertEquals(listOf(2, 3), Trusted.devices.map { it.secret[0].toInt() })
    }

    private fun assertThere(device: TrustedDevice?): TrustedDevice {
        assertNotNull(device)
        return device!!
    }

    @Test
    fun aFullListSaysSo() {
        repeat(Trusted.LIMIT) { Trusted.add("d$it", secret(it)) }
        val offer = TrustOffer(Session(sending = true), secret(99), "Budi", null)
        offer.trust()
        assertEquals(TrustOffer.Step.Full, offer.step)
        assertNull(Trusted.named("Budi"))
    }
}
