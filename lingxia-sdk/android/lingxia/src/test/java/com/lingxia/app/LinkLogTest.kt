package com.lingxia.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog

/** A sign-in hands a token to another app in such an address. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE)
class LinkLogTest {
    @Test
    fun aWebAddressInALogStopsAtTheHost() {
        ShadowLog.clear()
        Lingxia.launchWithUrl("https://user:pw@example.com:8443/path?key=value#frag")
        val lines = ShadowLog.getLogs().map { it.msg }
        assertTrue("$lines", lines.any { "https://example.com" in it })
        assertTrue("$lines", lines.none { "user:pw" in it || "8443" in it || "/path" in it || "key=" in it || "#frag" in it })
        assertEquals("lx://app/a.png", Lingxia.loggableUrl("lx://app/a.png?v=1#f"))
        assertEquals("file:", Lingxia.loggableUrl("file://share/private"))
        assertEquals("data:", Lingxia.loggableUrl("data:text/plain,secret"))
        assertEquals("blob:", Lingxia.loggableUrl("blob:https://example.com/private"))
        assertEquals("?", Lingxia.loggableUrl("not an address"))
    }

    @Test
    fun aLinkToAnotherAppIsLoggedByItsSchemeAlone() {
        ShadowLog.clear()
        assertEquals("", Lingxia.launchWithUrl("example-bank://confirm?token=secret"))
        val lines = ShadowLog.getLogs().map { it.msg }
        assertTrue("$lines", lines.any { "example-bank:" in it })
        assertTrue("$lines", lines.none { "secret" in it || "confirm" in it })
    }
}
