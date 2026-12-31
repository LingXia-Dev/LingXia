package com.lingxia.view;

import static android.view.MotionEvent.*;
import static com.lingxia.view.GpuMouse.Route.*;
import static org.junit.Assert.assertEquals;
import org.junit.Test;

public class GpuMouseTest {
    private final GpuMouse mouse = new GpuMouse();

    @Test public void pairedTouchAndButtonEventsGiveJustOneMiddleDrag() {
        assertEquals(DOWN, mouse.route(ACTION_DOWN, 0, BUTTON_TERTIARY));
        assertEquals(IGNORE, mouse.route(ACTION_BUTTON_PRESS, BUTTON_TERTIARY, BUTTON_TERTIARY));
        assertEquals(MOVE, mouse.route(ACTION_MOVE, 0, BUTTON_TERTIARY));
        assertEquals(UP, mouse.route(ACTION_BUTTON_RELEASE, BUTTON_TERTIARY, 0));
        assertEquals(IGNORE, mouse.route(ACTION_UP, 0, 0));
    }

    @Test public void genericPressKeepsMovesUntilCancelAndLeavesWheelAlone() {
        assertEquals(DOWN, mouse.route(ACTION_BUTTON_PRESS, BUTTON_TERTIARY, BUTTON_TERTIARY));
        assertEquals(NORMAL, mouse.route(ACTION_SCROLL, 0, BUTTON_TERTIARY));
        assertEquals(MOVE, mouse.route(ACTION_HOVER_MOVE, 0, BUTTON_TERTIARY));
        assertEquals(CANCEL, mouse.route(ACTION_CANCEL, 0, 0));
        assertEquals(IGNORE, mouse.route(ACTION_BUTTON_RELEASE, BUTTON_TERTIARY, 0));
    }

    @Test public void liftingPrimaryFirstEndsItsDragWithoutStartingMiddle() {
        mouse.route(ACTION_DOWN, 0, BUTTON_PRIMARY);
        mouse.route(ACTION_BUTTON_PRESS, BUTTON_TERTIARY, BUTTON_PRIMARY | BUTTON_TERTIARY);
        assertEquals(PRIMARY_UP, mouse.route(ACTION_BUTTON_RELEASE, BUTTON_PRIMARY, BUTTON_TERTIARY));
        assertEquals(IGNORE, mouse.route(ACTION_MOVE, 0, BUTTON_TERTIARY));
        assertEquals(IGNORE, mouse.route(ACTION_UP, 0, 0));
    }

    @Test public void droppingThePagesPointersEndsOnlyAMiddleDrag() {
        mouse.route(ACTION_DOWN, 0, BUTTON_PRIMARY);
        mouse.cancelMiddle();
        assertEquals(NORMAL, mouse.route(ACTION_MOVE, 0, BUTTON_PRIMARY));
        assertEquals(NORMAL, mouse.route(ACTION_UP, 0, 0));
        mouse.route(ACTION_DOWN, 0, BUTTON_TERTIARY);
        mouse.cancelMiddle();
        assertEquals(IGNORE, mouse.route(ACTION_MOVE, 0, BUTTON_TERTIARY));
        assertEquals(IGNORE, mouse.route(ACTION_UP, 0, 0));
        assertEquals(NORMAL, mouse.route(ACTION_DOWN, 0, BUTTON_PRIMARY));
        assertEquals(NORMAL, mouse.route(ACTION_MOVE, 0, BUTTON_PRIMARY));
    }

    @Test public void anotherButtonCannotStealOrReleaseTheFirst() {
        int both = BUTTON_PRIMARY | BUTTON_TERTIARY;
        assertEquals(NORMAL, mouse.route(ACTION_DOWN, 0, BUTTON_PRIMARY));
        assertEquals(IGNORE, mouse.route(ACTION_BUTTON_PRESS, BUTTON_TERTIARY, both));
        assertEquals(NORMAL, mouse.route(ACTION_MOVE, 0, both));
        assertEquals(NORMAL, mouse.route(ACTION_UP, 0, 0));
        assertEquals(DOWN, mouse.route(ACTION_DOWN, 0, BUTTON_TERTIARY));
        assertEquals(IGNORE, mouse.route(ACTION_BUTTON_PRESS, BUTTON_PRIMARY, both));
        assertEquals(IGNORE, mouse.route(ACTION_BUTTON_RELEASE, BUTTON_PRIMARY, BUTTON_TERTIARY));
        assertEquals(UP, mouse.route(ACTION_UP, 0, 0));
    }
}
