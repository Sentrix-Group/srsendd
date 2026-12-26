package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DeviceNameTest {
    @Test
    fun theDefaultIsTheMakerAndTheModel() {
        assertEquals("Google Pixel 8", DeviceName.default("Google", "Pixel 8"))
        assertEquals("Samsung SM-G991B", DeviceName.default("samsung", "SM-G991B"))
    }

    @Test
    fun aModelThatStartsWithTheMakerStandsAlone() {
        assertEquals("Xiaomi 13T", DeviceName.default("Xiaomi", "Xiaomi 13T"))
        assertEquals("OnePlus 12", DeviceName.default("oneplus", "OnePlus 12"))
    }

    @Test
    fun aPhoneThatSaysNothingIsAndroid() {
        assertEquals("Android", DeviceName.default("", ""))
        assertEquals("Android", DeviceName.default(null, null))
        assertEquals("Pixel 8", DeviceName.default("", "Pixel 8"))
    }

    @Test
    fun aNameIsOneLineWithoutControlOrDirectionCharacters() {
        assertEquals("My phone", DeviceName.clean("  My\n\tphone  "))
        assertEquals("ab", DeviceName.clean("a\u0000\u001b\u202e\u2066b"))
        assertEquals("a b", DeviceName.clean("a\u2028b"))
        assertNull(DeviceName.clean(" \n\u200f "))
        assertNull(DeviceName.clean(""))
    }

    @Test
    fun aNameIsCutAtThirtyTwoCharacters() {
        assertEquals("x".repeat(32), DeviceName.clean("x".repeat(40)))
        // Counted in characters, not in halves of one.
        val faces = "\ud83d\ude00".repeat(40)
        assertEquals("\ud83d\ude00".repeat(32), DeviceName.clean(faces))
        // A cut never leaves a space at the end.
        assertEquals("y".repeat(31), DeviceName.clean("y".repeat(31) + " zzz"))
    }
}
