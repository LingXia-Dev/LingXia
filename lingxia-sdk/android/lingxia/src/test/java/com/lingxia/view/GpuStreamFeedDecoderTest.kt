package com.lingxia.view

import android.media.MediaFormat
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], manifest = Config.NONE)
class GpuStreamFeedDecoderTest {
    private fun output(width: Int, height: Int, vararg crop: Pair<String, Int>) =
        MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
            .apply { for ((key, value) in crop) setInteger(key, value) }

    @Test
    fun aPaddedBufferIsAsLargeAsThePictureInIt() {
        val padded = output(640, 368, "crop-left" to 0, "crop-top" to 0, "crop-right" to 639, "crop-bottom" to 359)
        assertEquals(640 to 360, GpuStreamFeedDecoder.pictureSize(padded))
        val inset = output(1920, 1088, "crop-left" to 8, "crop-top" to 4, "crop-right" to 1887, "crop-bottom" to 1083)
        assertEquals(1880 to 1080, GpuStreamFeedDecoder.pictureSize(inset))
    }

    @Test
    fun aFormatWithoutAUsableCropIsItsOwnSize() {
        assertEquals(1280 to 720, GpuStreamFeedDecoder.pictureSize(output(1280, 720)))
        val empty = output(1280, 720, "crop-left" to 0, "crop-top" to 0, "crop-right" to -1, "crop-bottom" to -1)
        assertEquals(1280 to 720, GpuStreamFeedDecoder.pictureSize(empty))
    }
}
