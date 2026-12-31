package com.lingxia.view;

import android.view.KeyEvent;
import org.junit.Test;
import static org.junit.Assert.assertEquals;

/** Hardware keys reach the core as its key codes; Back stays navigation. */
public class GpuKeysTest {
    @Test public void onlyHardwareKeyboardEventsCanHoldSpace() {
        int keyboard = android.view.InputDevice.SOURCE_KEYBOARD;
        org.junit.Assert.assertTrue(GpuView.hardwareKeyboard(5, keyboard, 0));
        org.junit.Assert.assertFalse(GpuView.hardwareKeyboard(5, keyboard, KeyEvent.FLAG_SOFT_KEYBOARD));
        org.junit.Assert.assertFalse(GpuView.hardwareKeyboard(android.view.KeyCharacterMap.VIRTUAL_KEYBOARD, keyboard, 0));
        org.junit.Assert.assertFalse(GpuView.hardwareKeyboard(5, android.view.InputDevice.SOURCE_DPAD, 0));
    }

    @Test public void escapeDismissesAndBackIsNotAViewKey() {
        assertEquals(0, GpuView.key(KeyEvent.KEYCODE_TAB, 0));
        assertEquals(7, GpuView.key(KeyEvent.KEYCODE_ENTER, '\n'));
        assertEquals(8, GpuView.key(KeyEvent.KEYCODE_ESCAPE, 0));
        assertEquals(9, GpuView.key(KeyEvent.KEYCODE_PAGE_UP, 0));
        assertEquals(10, GpuView.key(KeyEvent.KEYCODE_PAGE_DOWN, 0));
        assertEquals(11, GpuView.key(KeyEvent.KEYCODE_SPACE, ' '));
        assertEquals(-1, GpuView.key(KeyEvent.KEYCODE_BACK, 0));
        // A printable character reaches the View's pickers.
        assertEquals(GpuView.CHAR_BASE + 'a', GpuView.key(KeyEvent.KEYCODE_A, 'a'));
    }

    @Test public void aRemotesKeysReachThePageAsTheCoreNumbersThem() {
        assertEquals(14, GpuView.key(KeyEvent.KEYCODE_MENU, 0));
        assertEquals(GpuView.CHAR_BASE + '7', GpuView.key(KeyEvent.KEYCODE_7, '7'));
        assertEquals(24, GpuView.deviceKey(KeyEvent.KEYCODE_PROG_RED));
        assertEquals(28, GpuView.deviceKey(KeyEvent.KEYCODE_CHANNEL_UP));
        assertEquals(33, GpuView.deviceKey(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE));
        assertEquals(GpuView.HEADSET_HOOK, GpuView.deviceKey(KeyEvent.KEYCODE_HEADSETHOOK));
        assertEquals(GpuView.CONFIRM, GpuView.key(KeyEvent.KEYCODE_DPAD_CENTER, 0));
        assertEquals(39, GpuView.deviceKey(KeyEvent.KEYCODE_MEDIA_FAST_FORWARD));
        assertEquals(41, GpuView.deviceKey(KeyEvent.KEYCODE_MEDIA_RECORD));
        assertEquals(-1, GpuView.deviceKey(KeyEvent.KEYCODE_VOLUME_UP));
        assertEquals(-1, GpuView.deviceKey(KeyEvent.KEYCODE_BACK));
    }

    @Test public void anEditorOffersBackspaceTabAndCtrlChordsToThePage() {
        int ctrl = KeyEvent.META_CTRL_ON, shift = KeyEvent.META_SHIFT_ON;
        assertEquals(12, GpuView.editorKey(KeyEvent.KEYCODE_DEL, 0, 0));
        assertEquals(0, GpuView.editorKey(KeyEvent.KEYCODE_TAB, 0, '\t'));
        assertEquals(13, GpuView.editorKey(KeyEvent.KEYCODE_TAB, shift, '\t'));
        assertEquals(GpuView.MOD_BASE + 'B', GpuView.editorKey(KeyEvent.KEYCODE_B, ctrl, 'b'));
        assertEquals(GpuView.MOD_SHIFT_BASE + '/', GpuView.editorKey(KeyEvent.KEYCODE_SLASH, ctrl | shift, '/'));
        assertEquals(-1, GpuView.editorKey(KeyEvent.KEYCODE_DEL, KeyEvent.META_ALT_ON, 0));
        assertEquals(17, GpuView.editorKey(KeyEvent.KEYCODE_DPAD_UP, ctrl | shift, 0));
        assertEquals(18, GpuView.editorKey(KeyEvent.KEYCODE_DPAD_DOWN, ctrl | shift, 0));
        assertEquals(19, GpuView.editorKey(KeyEvent.KEYCODE_DPAD_UP, KeyEvent.META_ALT_ON, 0));
        assertEquals(20, GpuView.editorKey(KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.META_ALT_ON, 0));
        assertEquals(-1, GpuView.editorKey(KeyEvent.KEYCODE_DPAD_UP, ctrl, 0));
        assertEquals(-1, GpuView.chord(ctrl | KeyEvent.META_ALT_ON, 'k'));
    }

    @Test public void enterChordsReachAnEditorAndThePage() {
        int ctrl = KeyEvent.META_CTRL_ON, shift = KeyEvent.META_SHIFT_ON;
        assertEquals(-1, GpuView.editorKey(KeyEvent.KEYCODE_ENTER, 0, '\n'));
        assertEquals(21, GpuView.editorKey(KeyEvent.KEYCODE_ENTER, shift, '\n'));
        assertEquals(22, GpuView.editorKey(KeyEvent.KEYCODE_ENTER, ctrl, '\n'));
        assertEquals(23, GpuView.editorKey(KeyEvent.KEYCODE_NUMPAD_ENTER, ctrl | shift, '\n'));
        assertEquals(-1, GpuView.editorKey(KeyEvent.KEYCODE_ENTER, KeyEvent.META_ALT_ON, '\n'));
        // Without an editor, Shift+Enter stays Enter with Shift held.
        assertEquals(-1, GpuView.enterChord(KeyEvent.KEYCODE_ENTER, shift, false));
        assertEquals(22, GpuView.enterChord(KeyEvent.KEYCODE_ENTER, ctrl, false));
        // The page's key commands hear the arrow chords too.
        assertEquals(17, GpuView.arrowChord(KeyEvent.KEYCODE_DPAD_UP, ctrl | shift));
        assertEquals(20, GpuView.arrowChord(KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.META_ALT_ON));
        assertEquals(-1, GpuView.arrowChord(KeyEvent.KEYCODE_DPAD_UP, shift));
    }
}
