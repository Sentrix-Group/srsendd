package id.sentrixgroup.srsendd

import id.sentrixgroup.srsendd.UpdatePolicy.Failed
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.fail
import org.junit.Test

/** Why an update did not work, and when a request is made again. */
class UpdateFailureTest {
    private fun status(code: Int) = Failed(UpdatePolicy.failureOfStatus(code), "HTTP $code")

    /** Runs [block] with the retries, without waiting; returns what it threw, the calls and the waits asked for. */
    private fun attempt(block: (Int) -> Unit): Triple<Exception?, Int, List<Long>> {
        var calls = 0
        val waits = ArrayList<Long>()
        val thrown = try {
            UpdatePolicy.retrying(sleep = { waits += it }) { block(++calls) }
            null
        } catch (e: Exception) {
            e
        }
        return Triple(thrown, calls, waits)
    }

    @Test
    fun aNetworkErrorOfAnyKindIsNoConnection() {
        for (e in listOf(UnknownHostException("api.github.com"), ConnectException("refused"), SocketTimeoutException("timeout"), IOException("reset"))) {
            assertEquals(e.toString(), UpdateFailure.NoConnection, UpdatePolicy.failureOf(e))
        }
    }

    @Test
    fun anErrorOfTheServerIsNoAnswer() {
        for (code in listOf(500, 502, 503, 504, 599)) assertEquals("$code", UpdateFailure.NoAnswer, UpdatePolicy.failureOfStatus(code))
    }

    @Test
    fun forbiddenAndTooManyRequestsAreTooMany() {
        assertEquals(UpdateFailure.TooMany, UpdatePolicy.failureOfStatus(403))
        assertEquals(UpdateFailure.TooMany, UpdatePolicy.failureOfStatus(429))
    }

    @Test
    fun anyOtherStatusAndAnyOtherErrorHaveNoReasonOfTheirOwn() {
        for (code in listOf(301, 400, 401, 404, 410, 499, 600)) assertEquals("$code", UpdateFailure.Other, UpdatePolicy.failureOfStatus(code))
        assertEquals(UpdateFailure.Other, UpdatePolicy.failureOf(IllegalStateException("too large")))
    }

    @Test
    fun aCheckThatEndedKeepsItsReason() {
        assertEquals(UpdateFailure.NoMatch, UpdatePolicy.failureOf(Failed(UpdateFailure.NoMatch, "the hash of the download does not match")))
        assertEquals(UpdateFailure.TooMany, UpdatePolicy.failureOf(status(429)))
    }

    @Test
    fun aConnectionErrorIsTriedAgainThreeTimesThenItFails() {
        val (thrown, calls, waits) = attempt { throw ConnectException("refused") }
        assertEquals(4, calls)
        assertEquals(listOf(2_000L, 4_000L, 8_000L), waits)
        assertEquals(UpdateFailure.NoConnection, UpdatePolicy.failureOf(thrown!!))
    }

    @Test
    fun anErrorOfTheServerIsTriedAgainThreeTimesThenItFails() {
        val (thrown, calls, waits) = attempt { throw status(503) }
        assertEquals(4, calls)
        assertEquals(3, waits.size)
        assertEquals(UpdateFailure.NoAnswer, UpdatePolicy.failureOf(thrown!!))
    }

    @Test
    fun itGoesOnAsSoonAsATryWorks() {
        val (thrown, calls, waits) = attempt { n -> if (n < 3) throw status(500) }
        assertEquals(null, thrown)
        assertEquals(3, calls)
        assertEquals(listOf(2_000L, 4_000L), waits)
    }

    @Test
    fun tooManyRequestsAFileThatDoesNotMatchAndAnythingElseAreNotTriedAgain() {
        for (e in listOf(status(403), status(429), status(404), Failed(UpdateFailure.NoMatch, "refused: OtherSigner"), IllegalStateException("not https"))) {
            val (thrown, calls, waits) = attempt { throw e }
            assertSame(e, thrown)
            assertEquals(e.toString(), 1, calls)
            assertEquals(emptyList<Long>(), waits)
        }
    }

    @Test
    fun aFullStorageHasItsOwnReasonAndIsNotTriedAgain() {
        assertEquals(true, UpdatePolicy.isNoSpace(IOException("write failed: ENOSPC (No space left on device)")))
        assertEquals(true, UpdatePolicy.isNoSpace(IOException("wrapped", IOException("No space left on device"))))
        assertEquals(false, UpdatePolicy.isNoSpace(IOException("unexpected end of stream")))
        assertEquals(false, UpdatePolicy.isNoSpace(IOException()))
        val full = Failed(UpdateFailure.NoSpace, "the storage is full")
        assertEquals(UpdateFailure.NoSpace, UpdatePolicy.failureOf(full))
        val (thrown, calls, waits) = attempt { throw full }
        assertSame(full, thrown)
        assertEquals(1, calls)
        assertEquals(emptyList<Long>(), waits)
    }

    @Test
    fun aDownloadWithNothingKeptTakesTheWholeFile() {
        assertEquals(UpdatePolicy.Resume.Append, UpdatePolicy.resumeOf(0, 200, null))
        assertEquals(UpdatePolicy.Resume.Fail, UpdatePolicy.resumeOf(0, 206, "bytes 0-9/10"))
        for (code in listOf(403, 404, 416, 500)) assertEquals("$code", UpdatePolicy.Resume.Fail, UpdatePolicy.resumeOf(0, code, null))
    }

    @Test
    fun aDownloadThatWasCutShortContinuesWhereItWas() {
        assertEquals(UpdatePolicy.Resume.Append, UpdatePolicy.resumeOf(1000, 206, "bytes 1000-4999/5000"))
        assertEquals(UpdatePolicy.Resume.Append, UpdatePolicy.resumeOf(1000, 206, " bytes 1000-4999/* "))
    }

    @Test
    fun anAnswerThatIsNotTheRestIsNeverWrittenAfterWhatWasKept() {
        // The whole file again: start over with this answer.
        assertEquals(UpdatePolicy.Resume.Restart, UpdatePolicy.resumeOf(1000, 200, null))
        // Another part of the file, no word about which part, or more kept than the file has: from zero, with a new request.
        assertEquals(UpdatePolicy.Resume.Again, UpdatePolicy.resumeOf(1000, 206, "bytes 0-4999/5000"))
        assertEquals(UpdatePolicy.Resume.Again, UpdatePolicy.resumeOf(1000, 206, "bytes 10000-10999/20000"))
        assertEquals(UpdatePolicy.Resume.Again, UpdatePolicy.resumeOf(1000, 206, null))
        assertEquals(UpdatePolicy.Resume.Again, UpdatePolicy.resumeOf(1000, 416, "bytes */500"))
        for (code in listOf(403, 404, 500)) assertEquals("$code", UpdatePolicy.Resume.Fail, UpdatePolicy.resumeOf(1000, code, null))
    }

    @Test
    fun aCheckIsOverdueAfterADayAndAHalf() {
        val hour = 60L * 60 * 1000
        val now = 1_000 * hour
        assertEquals(true, UpdatePolicy.overdue(0, now))
        assertEquals(false, UpdatePolicy.overdue(now - 1 * hour, now))
        assertEquals(false, UpdatePolicy.overdue(now - 35 * hour, now))
        assertEquals(true, UpdatePolicy.overdue(now - 36 * hour, now))
        // The clock went back: the time of the last check says nothing.
        assertEquals(true, UpdatePolicy.overdue(now + hour, now))
    }

    @Test
    fun retryingGivesBackWhatTheBlockGives() {
        assertEquals("ok", UpdatePolicy.retrying(sleep = { fail("no wait when it works") }) { "ok" })
    }
}
