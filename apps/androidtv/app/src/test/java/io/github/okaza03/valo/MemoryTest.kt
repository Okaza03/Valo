package io.github.okaza03.valo

import io.github.okaza03.valo.ui.bufferBytes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MemoryTest {
    private val mb = 1L shl 20

    /** ExoPlayer's own buffer (144 MB) is more than some TVs let the whole app use. */
    @Test
    fun theVideoBufferLeavesRoomForTheApp() {
        for (max in listOf(96, 128, 192, 256, 512)) assertTrue("$max MB", bufferBytes(max * mb) <= max * mb / 4)
        assertEquals(64 * mb, bufferBytes(512 * mb).toLong())
        assertEquals(32 * mb, bufferBytes(512 * mb, potato = true).toLong())
    }

    /** Lists crash on a repeated id. */
    @Test
    fun aTitleSentTwiceShowsOnce() {
        val twice = List(2) { Item(id = "7", title = "Twice", stream = "/media/7.mp4") }
        assertEquals(1, Library(movies = twice).finish("http://server").movies.size)
    }
}
