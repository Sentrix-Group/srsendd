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
