package com.lingxia.view;

import org.junit.Test;
import static org.junit.Assert.assertEquals;

public class GpuFoldAdapterTest {
    @Test public void regularHoldsUntilBelow576AndReturnsAt600() {
        assertEquals("compact", GpuFoldAdapter.resolveSizeClass(null, 599.9f));
        assertEquals("regular", GpuFoldAdapter.resolveSizeClass(null, 600f));
        assertEquals("regular", GpuFoldAdapter.resolveSizeClass("regular", 576f));
        assertEquals("compact", GpuFoldAdapter.resolveSizeClass("regular", 575.9f));
        assertEquals("compact", GpuFoldAdapter.resolveSizeClass("compact", 599.9f));
        assertEquals("regular", GpuFoldAdapter.resolveSizeClass("compact", 600f));
    }
}
