package com.lingxia.lxapp.APIs.media.player

import com.lingxia.app.media.UrlPlayerOutputKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class UrlOutputPlannerTest {
    @Test
    fun textureViewIsNotEager() {
        val resolved = UrlOutputPlanner.resolve(
            UrlPlayerOutputKind.TEXTURE_VIEW,
            sdkInt = 30,
        )
        assertEquals(UrlPlayerOutputKind.TEXTURE_VIEW, resolved.kind)
        assertNull(resolved.forceReason)
        assertFalse(UrlOutputPlanner.shouldEagerCreate(resolved.kind))
    }

    @Test
    fun surfaceViewOnApi24IsEager() {
        val resolved = UrlOutputPlanner.resolve(
            UrlPlayerOutputKind.SURFACE_VIEW,
            sdkInt = 24,
        )
        assertEquals(UrlPlayerOutputKind.SURFACE_VIEW, resolved.kind)
        assertNull(resolved.forceReason)
        assertTrue(UrlOutputPlanner.shouldEagerCreate(resolved.kind))
    }

    @Test
    fun surfaceViewBelowApi24ForcesTextureView() {
        val resolved = UrlOutputPlanner.resolve(
            UrlPlayerOutputKind.SURFACE_VIEW,
            sdkInt = 21,
        )
        assertEquals(UrlPlayerOutputKind.TEXTURE_VIEW, resolved.kind)
        assertEquals("api-lt-24", resolved.forceReason)
        assertFalse(UrlOutputPlanner.shouldEagerCreate(resolved.kind))
    }
}
