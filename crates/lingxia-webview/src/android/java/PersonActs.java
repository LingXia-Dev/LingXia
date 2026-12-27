package com.lingxia.webview;

import android.os.Build;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.webkit.WebResourceRequest;

/** Tells a tap or a key in a web view from a scroll, and from the keys that belong to the phone. */
public final class PersonActs {
    private final int slop;
    private float downX;
    private float downY;
    private boolean mayBeTap;

    public PersonActs(View view) {
        slop = ViewConfiguration.get(view.getContext()).getScaledTouchSlop();
    }

    /** Whether this event ends a tap. Every touch event of the view goes through here. */
    public boolean isTap(MotionEvent event) {
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downX = event.getX();
                downY = event.getY();
                mayBeTap = true;
                return false;
            case MotionEvent.ACTION_MOVE:
                mayBeTap = mayBeTap && !hasMoved(event);
                return false;
            case MotionEvent.ACTION_UP:
                boolean tap = mayBeTap && !hasMoved(event);
                mayBeTap = false;
                return tap;
            default:
                mayBeTap = false;
                return false;
        }
    }

    /** Whether this event is a key pressed in the document. */
    public static boolean isKey(KeyEvent event) {
        return event.getAction() == KeyEvent.ACTION_DOWN
                && !event.isSystem()
                && !KeyEvent.isModifierKey(event.getKeyCode());
    }

    /**
     * Whether an act of the person started this navigation, by the engine's word. A redirect of it
     * carries that word on and tells of no other act.
     */
    public static boolean started(WebResourceRequest request) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.N
                && request.hasGesture()
                && !request.isRedirect();
    }

    private boolean hasMoved(MotionEvent event) {
        return Math.hypot(event.getX() - downX, event.getY() - downY) > slop;
    }
}
