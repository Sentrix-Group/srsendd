package id.sentrixgroup.srsendd

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Test

/** Nearby with the real library: both sides start and stop, whatever network the device has. */
class NearbyStartTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun bothSidesStartAndStop() {
        val context = instrumentation.targetContext
        // With a trusted device, so that a secret goes to the library too.
        val file = java.io.File(context.cacheDir, "trusted-start-${java.util.UUID.randomUUID()}.bin")
        instrumentation.runOnMainSync {
            Trusted.use(file)
            Trusted.add("Budi", ByteArray(Trusted.SECRET) { 1 })
        }
        for (start in listOf<() -> Unit>({ Nearby.show(context) }, { Nearby.find(context) })) {
            instrumentation.runOnMainSync(start)
            // Long enough for the library to open its network, or to say that it cannot.
            Thread.sleep(3000)
            instrumentation.runOnMainSync { Nearby.stop() }
            instrumentation.waitForIdleSync()
            assertEquals(false, Nearby.visible)
        }
        instrumentation.runOnMainSync { Trusted.init(context.noBackupFilesDir) }
        file.delete()
    }
}
