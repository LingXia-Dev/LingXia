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
    fun aLinkToAnotherAppIsLoggedByItsSchemeAlone() {
        ShadowLog.clear()
        assertEquals("", Lingxia.launchWithUrl("example-bank://confirm?token=secret"))
        val lines = ShadowLog.getLogs().map { it.msg }
        assertTrue("$lines", lines.any { "example-bank:" in it })
        assertTrue("$lines", lines.none { "secret" in it || "confirm" in it })
    }
}
