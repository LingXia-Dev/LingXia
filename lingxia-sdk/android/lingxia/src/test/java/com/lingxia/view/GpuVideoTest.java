package com.lingxia.view;

import androidx.media3.common.C;
import org.junit.Test;
import static org.junit.Assert.assertEquals;

public class GpuVideoTest {
    @Test public void aFileCanHaveAnUnknownLengthWhileItsTimelineChanges() {
        assertEquals(-1, GpuVideo.durationSeconds(C.TIME_UNSET, false, false), 0);
        assertEquals(-1, GpuVideo.durationSeconds(C.TIME_UNSET, false, true), 0);
        assertEquals(12.5, GpuVideo.durationSeconds(12500, false, true), 0);
    }

    @Test public void onlyTheFinalWindowGivesALiveStreamALength() {
        assertEquals(Double.POSITIVE_INFINITY, GpuVideo.durationSeconds(C.TIME_UNSET, true, false), 0);
        assertEquals(Double.POSITIVE_INFINITY, GpuVideo.durationSeconds(30000, true, true), 0);
        assertEquals(30, GpuVideo.durationSeconds(30000, true, false), 0);
    }
}
