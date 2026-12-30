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
    fun largeTextReservesRoomForLabelsAndMore() {
        assertEquals(96 to 2, TabBarInsets.capsuleCells(360, 5, -1, 1.5f))
        assertEquals(96 to 4, TabBarInsets.capsuleCells(640, 10, 4, 2f))
    }

    @Test
    fun capsuleCellsShareTheRoomThenFoldIntoMore() {
        // 360 dp phone, 320 dp between the margins and padding: three cells stop at 96 dp.
        assertEquals(96 to -1, TabBarInsets.capsuleCells(360, 3, -1))
        assertEquals(64 to -1, TabBarInsets.capsuleCells(360, 5, -1))
        // The runtime's fold (four items and "more") is kept.
        assertEquals(64 to 4, TabBarInsets.capsuleCells(360, 7, 4))
        // Narrow: five cells at the 56 dp floor.
        assertEquals(56 to -1, TabBarInsets.capsuleCells(320, 5, -1))
        // Narrower still: fewer cells show, "more" takes the rest, and the shown cells share the room.
        assertEquals(65 to 3, TabBarInsets.capsuleCells(300, 5, -1))
        assertEquals(66 to 2, TabBarInsets.capsuleCells(240, 7, 4))
        // A wide phone: cells grow up to 96 dp, never past it.
        assertEquals(93 to -1, TabBarInsets.capsuleCells(412, 4, -1))
        assertEquals(96 to -1, TabBarInsets.capsuleCells(480, 2, -1))
        // A large screen's bar uses the same cells: five fit at the 96 dp ceiling.
        assertEquals(96 to -1, TabBarInsets.capsuleCells(600, 5, -1))
        assertEquals(96 to -1, TabBarInsets.capsuleCells(1024, 5, -1))
    }
}
