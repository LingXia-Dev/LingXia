package com.lingxia.lxapp.chrome

import org.junit.Assert.assertEquals
import org.junit.Test

class TabBarInsetsTest {

    @Test
    fun transparentThreeButtonNavLiftsByTheFullStrip() {
        // Transparent and translucent bars have no root bottom padding.
        for (inset in listOf(140, 200)) {
            assertEquals(
                inset,
                TabBarInsets.extraBottomPx(inset, navHasBottomInset = true, density = 3f, transparent = true),
            )
        }
    }

    @Test
    fun transparentGestureNavKeepsTheOverlapAndCap() {
        assertEquals(102, TabBarInsets.extraBottomPx(120, navHasBottomInset = false, density = 3f, transparent = true))
        assertEquals(144, TabBarInsets.extraBottomPx(400, navHasBottomInset = false, density = 3f, transparent = true))
    }

    @Test
    fun threeButtonNavUsesTheVisibleStrip() {
        assertEquals(
            140,
            TabBarInsets.contentBottomPx(
                navVisible = true,
                navBottom = 140,
                systemBarsBottom = 140,
                mandatoryGesturesBottom = 0,
            ),
        )
        assertEquals(0, TabBarInsets.extraBottomPx(140, navHasBottomInset = true, density = 3f, transparent = false))
    }

    @Test
    fun gestureNavUsesMandatoryZoneNotZero() {
        // Huawei TFY-AN00: nav bar frame is 0-height, mandatory gestures are 120px.
        assertEquals(
            120,
            TabBarInsets.contentBottomPx(
                navVisible = false,
                navBottom = 0,
                systemBarsBottom = 0,
                mandatoryGesturesBottom = 120,
                systemGesturesBottom = 120,
            ),
        )
        assertEquals(102, TabBarInsets.extraBottomPx(120, navHasBottomInset = false, density = 3f, transparent = false))
    }

    @Test
    fun gestureNavFallsBackToSystemGesturesWhenMandatoryIsMissing() {
        assertEquals(
            80,
            TabBarInsets.contentBottomPx(
                navVisible = false,
                navBottom = 0,
                systemBarsBottom = 0,
                mandatoryGesturesBottom = 0,
                systemGesturesBottom = 80,
            ),
        )
    }

    @Test
    fun extraCapsAHugeGestureFallback() {
        assertEquals(144, TabBarInsets.extraBottomPx(400, navHasBottomInset = false, density = 3f, transparent = false))
    }

    @Test
    fun extraIsZeroWhenTheInsetIsOnlyTheOverlap() {
        assertEquals(0, TabBarInsets.extraBottomPx(18, navHasBottomInset = false, density = 3f, transparent = false))
    }

    @Test
    fun visibleNavWinsOverAStaleGestureZone() {
        assertEquals(
            96,
            TabBarInsets.contentBottomPx(
                navVisible = true,
                navBottom = 96,
                systemBarsBottom = 96,
                mandatoryGesturesBottom = 120,
            ),
        )
    }

    @Test
    fun aStandingCapsuleIsCentredOnTheWindowAndClearsItsEnds() {
        assertEquals(104 to 104, TabBarInsets.standingEndsPx(window = 600, capsule = 392, top = 76, bottom = 8))
        assertEquals("as near the middle as it fits", 76 to 24,
            TabBarInsets.standingEndsPx(window = 600, capsule = 500, top = 76, bottom = 8))
        assertEquals("no room", 76 to 8, TabBarInsets.standingEndsPx(window = 100, capsule = 60, top = 76, bottom = 8))
    }

    @Test
    fun aCapsuleClearsTheGestureHandleAndStandsAboveButtons() {
        // Gesture navigation, 24 dp area: the handle's top is 14 dp up, the pill 8 dp above it.
        assertEquals(66, TabBarInsets.capsuleBottomGapPx(72, 0, marginPx = 48, density = 3f))
        // A thin gesture area never brings the capsule below its own margin.
        assertEquals(48, TabBarInsets.capsuleBottomGapPx(24, 0, marginPx = 48, density = 3f))
        assertEquals(48, TabBarInsets.capsuleBottomGapPx(0, 0, marginPx = 48, density = 3f))
        // Three buttons are tapped, not swiped: the capsule clears them by the same 8 dp.
        assertEquals(168, TabBarInsets.capsuleBottomGapPx(144, 144, marginPx = 48, density = 3f))
    }

    @Test
    fun windowChoosesTheAxisAndTheAvailableSpanChoosesTheFold() {
        val bottom = TabBarState.Position.BOTTOM
        val left = TabBarState.Position.LEFT
        val right = TabBarState.Position.RIGHT
        data class Case(
            val width: Int, val height: Int, val count: Int,
            val edge: TabBarState.Position, val cell: Int, val fold: Int = -1,
            val font: Float = 1f, val rtl: Boolean = false, val pane: Int = width,
            val free: Int = height, val smallest: Int = 600, val regular: Boolean = false,
            val immersive: Boolean = false, val strip: Boolean = false,
        )
        assertEquals(left, TabBarInsets.fit(600.5f, 600f, 600, false, 6, 1f, false).position)
        for (case in listOf(
            Case(600, 1000, 6, bottom, 93),
            Case(600, 600, 10, bottom, 56),
            Case(1000, 600, 6, left, 64),
            Case(1366, 1024, 10, left, 64, pane = 683),
            Case(1024, 1366, 10, bottom, 92, pane = 968),
            Case(784, 820, 6, bottom, 58, pane = 392),
            Case(820, 784, 6, left, 64, pane = 410),
            Case(1000, 600, 10, left, 57),
            // Two 8 dp end gaps and two 4 dp pads leave exactly ten minimum pitches.
            Case(1000, 600, 10, left, 52, free = 544),
            Case(1000, 600, 10, left, 57, 8, free = 543),
            Case(1000, 600, 10, left, 52, 8, free = 500),
            Case(1000, 600, 10, left, 64, 0, free = 96),
            Case(1000, 600, 10, right, 52, 7, rtl = true, free = 440),
            Case(600, 1000, 10, bottom, 93, 5, font = 1.5f),
            Case(600, 1000, 6, bottom, 96, 4, font = 2f),
            Case(580, 450, 6, bottom, 96, strip = true),
            Case(576, 450, 6, left, 64, regular = true),
            Case(575, 450, 6, bottom, 96, regular = true, strip = true),
            Case(852, 393, 6, bottom, 96, 4, smallest = 393, strip = true),
            Case(852, 393, 6, bottom, 96, 4, smallest = 393, immersive = true),
        )) {
            val fit = TabBarInsets.fit(
                case.width.toFloat(), case.height.toFloat(), case.smallest, case.regular, case.count, case.font, case.rtl,
                case.pane, case.free, case.immersive, overflowStart = if (case.smallest < 600 && case.count > 5) 4 else -1,
            )
            val shape = if (case.strip) TabBarShape.STRIP else TabBarShape.FLOATING
            val expectedRegular = case.width >= 600 || (case.regular && case.width >= 576)
            assertEquals(case.toString(), TabBarInsets.Fit(shape, case.edge, case.cell, case.fold, expectedRegular), fit)
        }
    }

    @Test
    fun phoneCapsulesRespectTheRuntimeFoldAndLargeText() {
        fun cells(width: Int, count: Int, fold: Int = -1, scale: Float = 1f): Pair<Int, Int> {
            val fit = TabBarInsets.fit(width.toFloat(), 800f, 360, false, count, scale, false,
                immersive = true, overflowStart = fold)
            return fit.cellDp to fit.overflowStart
        }
        assertEquals(96 to 2, cells(360, 5, -1, 1.5f))
        assertEquals(96 to 4, cells(640, 10, 4, 2f))
        assertEquals(96 to -1, cells(360, 3))
        assertEquals(64 to -1, cells(360, 5))
        assertEquals(64 to 4, cells(360, 7, 4))
        assertEquals(56 to -1, cells(320, 5))
        assertEquals(65 to 3, cells(300, 5))
        assertEquals(66 to 2, cells(240, 7, 4))
        assertEquals(93 to -1, cells(412, 4))
        assertEquals(96 to -1, cells(480, 2))
        assertEquals(96 to -1, cells(600, 5))
        assertEquals(96 to -1, cells(1024, 5))
    }
}
