package com.lingxia.view;

import static android.view.MotionEvent.*;

/** Android can report the first and last button twice, as touch and as generic motion. */
final class GpuMouse {
    enum Route { NORMAL, IGNORE, PRIMARY_UP, DOWN, MOVE, UP, CANCEL }
    // `ignored`: what is still down no longer drags anything, until the last button lifts.
    private boolean primary, middle, ignored;

    boolean middle() { return middle; }
    /** The page dropped its pointers. Another button's drag may be a selection handle's or a refresh's by now. */
    void cancelMiddle() { if (middle) endMiddle(); }
    private void endMiddle() { middle = false; ignored = true; }
    private void reset() { primary = middle = ignored = false; }

    Route route(int action, int changed, int buttons) {
        if (action == ACTION_SCROLL) return Route.NORMAL;
        if (middle) {
            if (action == ACTION_CANCEL || action == ACTION_UP) {
                reset();
                return action == ACTION_CANCEL ? Route.CANCEL : Route.UP;
            }
            if (action == ACTION_BUTTON_RELEASE && changed == BUTTON_TERTIARY) {
                endMiddle();
                return Route.UP;
            }
            return action == ACTION_MOVE || action == ACTION_HOVER_MOVE ? Route.MOVE : Route.IGNORE;
        }
        if (action == ACTION_CANCEL || action == ACTION_UP) {
            boolean wasIgnored = ignored;
            reset();
            return wasIgnored ? Route.IGNORE : Route.NORMAL;
        }
        // ACTION_UP comes only when the last button lifts.
        if (primary && action == ACTION_BUTTON_RELEASE && changed == BUTTON_PRIMARY
                && (buttons & BUTTON_TERTIARY) != 0) {
            primary = false;
            ignored = true;
            return Route.PRIMARY_UP;
        }
        if (action == ACTION_DOWN) reset();
        if (action == ACTION_DOWN && (buttons & BUTTON_TERTIARY) == 0) {
            primary = true;
            return Route.NORMAL;
        }
        if (action == ACTION_DOWN || (action == ACTION_BUTTON_PRESS && changed == BUTTON_TERTIARY)) {
            if (primary || (buttons & BUTTON_PRIMARY) != 0) {
                ignored |= action == ACTION_DOWN;
                return Route.IGNORE;
            }
            middle = true;
            return Route.DOWN;
        }
        if (action == ACTION_BUTTON_RELEASE && changed == BUTTON_TERTIARY) return Route.IGNORE;
        return action == ACTION_MOVE && ignored ? Route.IGNORE : Route.NORMAL;
    }
}
