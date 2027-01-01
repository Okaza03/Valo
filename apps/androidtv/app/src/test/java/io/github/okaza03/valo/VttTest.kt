package io.github.okaza03.valo

import org.junit.Assert.assertEquals
import org.junit.Test

class VttTest {
    @Test
    fun writesWebVtt() {
        val out = vtt(listOf(VttCue(1_500, 3_004, "Hello"), VttCue(3_723_004, 3_725_000, "Line one\n\nLine two")))
        assertEquals(
            "WEBVTT\n\n00:00:01.500 --> 00:00:03.004\nHello\n\n" +
                "01:02:03.004 --> 01:02:05.000\nLine one\nLine two\n\n",
            out,
        )
    }

    @Test
    fun startsPartWayIn() = assertEquals(
        "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nSpanning\n\n00:00:05.000 --> 00:00:06.000\nLater\n\n",
        vtt(listOf(VttCue(1_000, 10_000, "Gone"), VttCue(9_000, 11_000, "Spanning"), VttCue(15_000, 16_000, "Later")), fromMs = 10_000),
    )

    @Test
    fun noCuesIsStillAFile() = assertEquals("WEBVTT\n\n", vtt(emptyList()))
}
