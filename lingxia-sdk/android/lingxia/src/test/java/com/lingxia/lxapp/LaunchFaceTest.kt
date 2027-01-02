package com.lingxia.lxapp

import org.junit.Assert.assertEquals
import org.junit.Test

/** The same cases as the CLI's `a_window_chooses_its_face`. */
class LaunchFaceTest {
    private val tall = 1024 to 2048
    private val squarish = 1200 to 1600
    private val none = 0 to 0

    private fun check(
        width: Int, height: Int, scale: Float, image: Pair<Int, Int>, landscape: Boolean,
        face: LaunchFace
    ) = assertEquals(
        "$width x $height @$scale image=$image landscape=$landscape",
        face,
        LaunchFace.choose(width, height, scale, image.first, image.second, landscape)
    )

    @Test
    fun aWindowChoosesItsFace() {
        check(1000, 600, 1f, tall, true, LaunchFace.LANDSCAPE)
        check(1000, 600, 1f, tall, false, LaunchFace.ICON)
        check(600, 1000, 1f, tall, true, LaunchFace.IMAGE)
        check(600, 1000, 1f, tall, false, LaunchFace.IMAGE)
        check(700, 700, 1f, tall, true, LaunchFace.ICON)
        check(1179, 2556, 3f, tall, true, LaunchFace.IMAGE)
        check(2556, 1179, 3f, tall, false, LaunchFace.ICON)
        check(701, 700, 1f, tall, true, LaunchFace.LANDSCAPE)
        // An upright window under 600 points shows any image.
        check(1179, 2556, 3f, squarish, true, LaunchFace.IMAGE)
        check(320, 1024, 1f, tall, true, LaunchFace.IMAGE)
        check(1799, 2400, 3f, tall, false, LaunchFace.IMAGE)
        check(1800, 2400, 3f, tall, false, LaunchFace.ICON)
        check(599, 599, 1f, tall, true, LaunchFace.IMAGE)
        // Exactly 70 %, then just under it, at either side.
        check(1000, 1400, 1f, tall, true, LaunchFace.IMAGE)
        check(2000, 2800, 3f, tall, true, LaunchFace.IMAGE)
        check(1001, 1400, 1f, tall, true, LaunchFace.ICON)
        check(700, 2000, 1f, tall, true, LaunchFace.IMAGE)
        check(699, 2000, 1f, tall, true, LaunchFace.ICON)
        check(1179, 2556, 3f, none, true, LaunchFace.ICON)
        check(2556, 1179, 3f, none, true, LaunchFace.LANDSCAPE)
        check(1179, 2556, 3f, none, false, LaunchFace.ICON)
    }
}
