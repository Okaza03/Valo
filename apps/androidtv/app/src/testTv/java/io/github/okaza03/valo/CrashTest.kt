package io.github.okaza03.valo

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CrashTest {
    /** The popup shows the first cause, and fits the screen. */
    @Test
    fun aCrashIsDescribedByItsCause() {
        val text = Crash.describe(RuntimeException("outer", IllegalStateException("the real one")))
        assertTrue(text, text.startsWith("java.lang.IllegalStateException: the real one\nat "))
        assertEquals(9, text.lines().size)
    }
}
