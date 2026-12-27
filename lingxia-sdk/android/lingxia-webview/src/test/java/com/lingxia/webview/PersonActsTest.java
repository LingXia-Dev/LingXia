package com.lingxia.webview;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;

@RunWith(RobolectricTestRunner.class)
public final class PersonActsTest {
    private final PersonActs acts = new PersonActs(new View(RuntimeEnvironment.getApplication()));

    private boolean touch(int action, float y) {
        return acts.isTap(MotionEvent.obtain(0L, 0L, action, 10f, y, 0));
    }

    @Test
    public void a_tap_counts_as_it_ends() {
        assertFalse(touch(MotionEvent.ACTION_DOWN, 10f));
        assertFalse(touch(MotionEvent.ACTION_MOVE, 11f));
        assertTrue(touch(MotionEvent.ACTION_UP, 11f));
    }

    @Test
    public void a_scroll_does_not_even_if_the_finger_comes_back() {
        touch(MotionEvent.ACTION_DOWN, 10f);
        touch(MotionEvent.ACTION_MOVE, 400f);
        touch(MotionEvent.ACTION_MOVE, 10f);
        assertFalse(touch(MotionEvent.ACTION_UP, 10f));
    }

    @Test
    public void two_fingers_are_no_tap() {
        touch(MotionEvent.ACTION_DOWN, 10f);
        touch(MotionEvent.ACTION_POINTER_DOWN, 10f);
        touch(MotionEvent.ACTION_POINTER_UP, 10f);
        assertFalse(touch(MotionEvent.ACTION_UP, 10f));
    }

    @Test
    public void a_key_counts_unless_it_is_the_phones() {
        assertTrue(PersonActs.isKey(new KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER)));
        assertFalse(PersonActs.isKey(new KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER)));
        assertFalse(PersonActs.isKey(new KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_BACK)));
        assertFalse(
                PersonActs.isKey(new KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_UP)));
    }
}
