package com.lingxia.lxapp

import com.lingxia.lxapp.chrome.TabBarState
import org.junit.Assert.assertEquals
import org.junit.Test

class KeptPageGeometryTest {
    /** Three tab pages: a navbar page between two immersive ones. */
    private val chrome = listOf(
        KeptPageGeometry.Chrome(navigationBar = false, tabBar = true, fullscreen = false),
        KeptPageGeometry.Chrome(navigationBar = true, tabBar = true, fullscreen = false),
        KeptPageGeometry.Chrome(navigationBar = false, tabBar = true, fullscreen = false),
    )

    private fun bars(navigationBar: Int, tabBar: Int) = KeptPageGeometry.Bars(
        navigationBar = navigationBar, tabBarHeight = tabBar, tabBarWidth = 0,
        tabBarTransparent = false, position = TabBarState.Position.BOTTOM, systemBottom = 0,
    )

    /** Where a page is placed (x, y, width, height) under the parent's current margins. */
    private fun placed(w: Int, h: Int, bars: KeptPageGeometry.Bars, page: Int, current: Int): List<Float> {
        val margins = KeptPageGeometry.margins(chrome[current], bars)
        if (page == current) return listOf(
            margins.left.toFloat(), margins.top.toFloat(),
            (w - margins.left - margins.right).toFloat(), (h - margins.top - margins.bottom).toFloat(),
        )
        val frame = KeptPageGeometry.frame(w, h, KeptPageGeometry.margins(chrome[page], bars), margins)
        return listOf(
            margins.left + frame.translationX, margins.top + frame.translationY,
            frame.width.toFloat(), frame.height.toFloat(),
        )
    }

    @Test
    fun keptPagesSitWhereTheyWillBeShownUnderTheCurrentConfigurationsBars() {
        // Portrait with a bottom navigation bar inside the tab bar; landscape moves it aside.
        for ((size, bars) in listOf((1080 to 2160) to bars(308, 308), (2160 to 1080) to bars(198, 176))) {
            val (width, height) = size
            for (page in chrome.indices) {
                val shown = placed(width, height, bars, page, page)
                for (current in chrome.indices) {
                    assertEquals("page $page under page $current at ${width}x$height",
                        shown, placed(width, height, bars, page, current))
                }
            }
        }
    }

    @Test
    fun pagesWithoutTheTabBarStayAboveTheSystemBarAndTheKeyboard() {
        val bars = bars(300, 200).copy(systemBottom = 132)
        val pushed = KeptPageGeometry.Chrome(navigationBar = true, tabBar = false, fullscreen = false)
        assertEquals(KeptPageGeometry.Margins(300, 132, 0, 0), KeptPageGeometry.margins(pushed, bars))
        assertEquals(800, KeptPageGeometry.margins(pushed, bars, ime = 800).bottom)
        assertEquals(0, KeptPageGeometry.margins(pushed.copy(fullscreen = true, navigationBar = false), bars).bottom)
    }

    @Test
    fun aGpuPageReachesTheBottomEdgeOnEveryPathThatShowsIt() {
        val bars = bars(300, 0).copy(systemBottom = 132)
        val bottom = { current: String?, incoming: String? ->
            val page = KeptPageGeometry.framedPage(current, incoming)
            KeptPageGeometry.margins(
                KeptPageGeometry.Chrome(navigationBar = true, tabBar = false, fullscreen = false, gpu = page == "gpu"),
                bars,
            ).bottom
        }
        // First screen and a reload measure with the GPU page already current.
        assertEquals("first screen", 0, bottom("gpu", null))
        // A transition measures before the incoming page becomes current: after an app switch
        // emptied the pane, from a WebView page, and between two GPU pages.
        assertEquals("after an app switch", 0, bottom(null, "gpu"))
        assertEquals("from a WebView page", 0, bottom("web", "gpu"))
        assertEquals("between GPU pages", 0, bottom("gpu", "gpu"))
        // A WebView page keeps the band above the system bar, arriving from a GPU page too.
        assertEquals("to a WebView page", 132, bottom("gpu", "web"))
    }

    @Test
    fun keyboardOccludesTheFullGpuSurfaceEvenOnItsFirstMeasure() {
        val bars = bars(0, 0)
        val gpu = chrome.first().copy(gpu = true)
        val web = KeptPageGeometry.margins(chrome.first(), bars, ime = 323)
        val arriving = KeptPageGeometry.margins(gpu, bars, ime = 323)
        val kept = KeptPageGeometry.frame(600, 1000, KeptPageGeometry.margins(gpu, bars), web)
        assertEquals(677, 1000 - web.bottom)
        assertEquals(1000, kept.height)
        assertEquals(kept.height, 1000 - arriving.bottom)
        assertEquals(arriving, KeptPageGeometry.margins(gpu, bars, ime = 0))
    }

    @Test
    fun aWebViewReservesOnlyAnOpaqueBottomBar() {
        val immersive = bars(0, 230).copy(tabBarTransparent = true, systemBottom = 132)
        val tabPage = chrome[0]
        assertEquals(0, KeptPageGeometry.margins(tabPage, immersive).bottom)
        assertEquals(0, KeptPageGeometry.margins(tabPage.copy(gpu = true), immersive).bottom)
        assertEquals(800, KeptPageGeometry.margins(tabPage, immersive, ime = 800).bottom)
        assertEquals(230, KeptPageGeometry.margins(tabPage, immersive.copy(tabBarTransparent = false)).bottom)
    }

    @Test
    fun aKeptPageReportsTheOverlapOfItsOwnTabBarAsShown() {
        // Transparent bar above a three-button navigation bar: the page runs under both.
        val page = KeptPageGeometry.Box(0, 0, 1080, 2160)
        val bar = KeptPageGeometry.Box(0, 1676, 1080, 1852)
        val tabPage = chrome[0]
        assertEquals(KeptPageGeometry.Overlap(0, 0, 484),
            KeptPageGeometry.overlap(page, bar, tabPage, TabBarState.Position.BOTTOM))
        assertEquals(KeptPageGeometry.Overlap(0, 0, 0),
            KeptPageGeometry.overlap(page, bar, tabPage.copy(tabBar = false), TabBarState.Position.BOTTOM))
        // WebView margins keep an opaque bar off the page.
        assertEquals(KeptPageGeometry.Overlap(0, 0, 0),
            KeptPageGeometry.overlap(KeptPageGeometry.Box(0, 0, 1080, 1676), bar, tabPage, TabBarState.Position.BOTTOM))
    }

    @Test
    fun bothPresentationsInsetTheFullGpuPaneWithoutResizingIt() {
        val gpu = chrome[1].copy(gpu = true)
        val detail = gpu.copy(tabBar = false)
        val page = KeptPageGeometry.Box(0, 0, 1000, 600)
        val zero = KeptPageGeometry.Margins(0, 0, 0, 0)
        for (immersive in listOf(false, true)) {
            val bottom = bars(74, 96).copy(tabBarTransparent = immersive, systemBottom = 18)
            val left = bottom.copy(position = TabBarState.Position.LEFT, tabBarWidth = 108)
            val right = left.copy(position = TabBarState.Position.RIGHT)
            for (bar in listOf(bottom, left, right)) {
                assertEquals(zero, KeptPageGeometry.margins(gpu, bar))
                assertEquals(zero, KeptPageGeometry.margins(gpu, bar, ime = 320))
                assertEquals(zero, KeptPageGeometry.margins(detail, bar))
            }
            assertEquals(KeptPageGeometry.Overlap(108, 0, 0),
                KeptPageGeometry.overlap(page, page.copy(right = 108), gpu, left.position))
            assertEquals(KeptPageGeometry.Overlap(0, 108, 0),
                KeptPageGeometry.overlap(page, page.copy(left = 892), gpu, right.position))
            assertEquals(KeptPageGeometry.Overlap(0, 0, 96),
                KeptPageGeometry.overlap(page, page.copy(top = 504), gpu, bottom.position))
            assertEquals(KeptPageGeometry.Margins(74, 18, 108, 0), KeptPageGeometry.margins(chrome[1], left))
            assertEquals(KeptPageGeometry.Margins(74, 320, 0, 108), KeptPageGeometry.margins(chrome[1], right, ime = 320))
        }
    }
}
