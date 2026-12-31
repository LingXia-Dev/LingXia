package com.lingxia.view;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import org.junit.Test;

public class GpuSpaceKeyTest {
    private final GpuSpaceKey space = new GpuSpaceKey();

    @Test public void aHoldWhoseReleaseWentElsewhereDoesNotClaimTheNextRelease() {
        space.pressed();
        assertFalse(space.returned(true, 1));
        // The focus left here, and the release with it.
        space.pressed();
        assertFalse("the keyboard app has not handed the press back", space.releasedEarly());
        assertTrue("its hold ends as soon as it begins", space.returned(true, 1));
        assertFalse(space.released());
    }

    @Test public void aHeldSpaceIsThePagesUntilItsRelease() {
        space.pressed();
        assertFalse(space.returned(true, 1));
        assertFalse("a repeat", space.returned(true, 1));
        assertTrue(space.releasedEarly());
        assertTrue(space.released());
        assertFalse(space.releasedEarly());
    }

    @Test public void aRepeatHandedBackAfterTheReleaseIsConsumed() {
        space.pressed();
        space.returned(true, 5);
        assertFalse("held: the page hears its repeats", space.late(5));
        space.released();
        assertTrue(space.late(5));
        space.pressed();
        assertTrue("behind the next press as well", space.late(5));
        assertFalse(space.late(9));
        space.releasedEarly();
        assertTrue("let go before the press came back", space.returned(true, 9));
        assertTrue(space.late(9));
        space.pressed();
        space.returned(false, 12);
        assertFalse("a press the page left types its repeats", space.late(12));
    }
}
