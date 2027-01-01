package io.github.okaza03.valo.ui

import io.github.okaza03.valo.Markers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PromptsTest {
    private val m = Markers(intro = listOf(60.0, 90.0), credits = listOf(1200.0, 1260.0))

    @Test
    fun offersWhatFits() {
        assertNull(promptAt(30.0, 1300.0, m, true))
        assertEquals(Prompt.Skip("Skip intro", 90_000), promptAt(60.0, 1300.0, m, true))
        assertNull(promptAt(90.0, 1300.0, m, true))
        assertEquals(Prompt.UpNext(100), promptAt(1200.0, 1300.0, m, true))
        // after the credits there's more to see
        assertNull(promptAt(1280.0, 1300.0, m, true))
    }

    @Test
    fun withoutMarkersTheLastSecondsCount() {
        assertNull(promptAt(1200.0, 1300.0, null, true))
        assertEquals(Prompt.UpNext(10), promptAt(1290.0, 1300.0, null, true))
        assertNull(promptAt(1290.0, 1300.0, null, false))
        assertNull(promptAt(0.0, 20.0, null, true))
    }

    @Test
    fun skipsTheSameWayAddUp() {
        val s = Skips()
        s.add(10)
        s.add(10)
        assertEquals(20, s.seconds)
        s.add(-10)
        assertEquals(-10, s.seconds)
        s.shown = false
        s.add(-10)
        assertEquals(-10, s.seconds)
    }
}
