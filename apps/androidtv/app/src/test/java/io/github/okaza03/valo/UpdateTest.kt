package io.github.okaza03.valo

import org.junit.Assert.assertEquals
import org.junit.Test

class UpdateTest {
    @Test
    fun theVersionIsTheApksNotTheReleases() {
        assertEquals("0.15.2", Updates.apkVersion("valo-v0.15.2-androidtv.apk"))
        assertEquals("0.15.2", Updates.apkVersion("valo-v0.15.2-android.apk"))
        assertEquals(null, Updates.apkVersion("app-tv-release.apk"))
    }
}
