package com.lingxia.view;

/**
 * Android mechanics the shared Rust host drives. Every method runs on the main thread
 * except {@link #post}, which the View worker also calls.
 */
interface GpuPlatform {
    /** Run {@code GpuView.nativeRunTask(task)} on the main thread after the delay, exactly once. */
    void post(long task, long delayMillis);
    /** Call {@code nativeVsync} on the next display frame. */
    void requestVsync();
    /** {@code {width, height, scale, env}} for the next frame, or null while unmeasured. */
    String environment();
    /** The user's accessibility timeout for content that goes away by itself, in ms; 0 when unset. */
    int readingTimeMs();
    /** CPU pages: layer player {@code layers[i]} shows at {@code rects[4i..4i+4]} ({@code x, y,
     *  width, height} in surface pixels), under the page; layers not named go. Any thread. */
    void videoLayers(long[] layers, int[] rects);
    /** CPU pages: capture each web view of {@code ids} (newline-separated) now; the pictures
     *  arrive as every capture does. Any thread. */
    void pictureWebViews(String ids, float scale);
    /** Raster thread: the surface a CPU frame is written into directly, or null while it shows nothing. */
    android.view.Surface cpuSurface();
    /** Raster thread: draw a CPU frame of premultiplied RGBA rows, readable only during the call,
     *  when the surface's format cannot take them directly; false when the surface refused it. */
    boolean presentPixels(java.nio.ByteBuffer rgba, int width, int height);
    void gpuAttached(boolean attached);
    /** The window refused a GPU surface for now; nothing presents until an attach succeeds. */
    void gpuRefused();

    /** 0 focused, 1 focus cleared, 2 input focused, 3 hover enter, 4 hover exit, 5 value changed, 6 content changed. */
    void announce(int event, int id);
    void announceText(int id, boolean secure, String before, String after);
    void announceSelection(int id, boolean secure, String text, int start, int end);
    void announceClicked();
    /** A live region's text changed; assertive interrupts speech. */
    void announceLive(int id, String text, boolean assertive);

    /** A frame was presented, before its effects run: its focused editor's node, if any, and whether it shows a text selection. */
    void frame(long generation, String editor, boolean selection, float scale);
    void imeFocus(int node, long commit, boolean touch, float x, float y, boolean word);
    /** The page's last autofillable field left, before the {@link #frame} without it: a save may be offered. */
    void autofillEnded();
    void imeActivation();
    /** Input typed behind a key waits (0), goes on (1) or is dropped (2). */
    void imeHold(int state);
    /** The page let the editor key it took pass, and the core has no use for it. */
    void imeKeyLeft();
    void imeReset();
    void inputReply(long callback, String reply);

    void press(int node);
    void clearPress();
    void focusRing(int node);
    void clearFocusRing();
    void claim(boolean exclusive);
    void armLongPress();
    void cancelLongPress();
    void fling(String region, boolean horizontal, float velocity);
    void stopFling();
    void clicked();
    /** A haptic pulse: "selection", "short" or "long". */
    void haptic(String pulse);
    /** A top-layer dialog opened or closed: while one is open the page covers the host's bars. */
    void topLayer(boolean modal);
    /** A player is shown full screen, or no longer is: the page takes the whole window meanwhile. */
    void videoFullscreen(boolean on);
    /** The presented frame draws the host's bar snapshots up to {@code generation}; 0 when none. */
    void chromeSnapshot(long generation);
    /** Apply an accessibility edit: {@link GpuIme#EDIT_APPLIED}, {@code EDIT_NOT_READY} (the core resends) or {@code EDIT_FAILED}. */
    int editText(int node, String text, int start, int end);

    void loaded();
    /** A frame reached the screen and its effects ran. */
    void presented();
    boolean restart(long connection);
    /** Show recovery chrome; {@code message} -1 clears it, {@code action} -1 offers none;
     *  {@code detail}, when not empty, is the error shown under the message (dev builds). */
    void recovery(int message, int action, boolean retained, String error, String detail);
    /** Show the page from {@code GpuView.nativeReveal}; a held surface stays hidden until a later {@code revealed(false)}. */
    void revealed(boolean holdSurface);
    /** After {@code GpuView.nativeCover}, a frame in the current size and appearance reached the screen. */
    void uncover();
    /** Colours for the host chrome around this page (ARGB), from the palette it renders with. */
    void hostChrome(int canvas, int bar, int barLine, int content, int contentMuted, int accent, boolean dark);
    /** Whether the clipboard holds something, without reading it: a read is shown to the person. */
    boolean canPaste();
    /** Show or update the floating text menu ({@code {target, anchor, actions}} JSON), or close it for null. */
    void textMenu(String menu);
    /** Put text on the clipboard, with HTML (or null) for apps that take formatting; answered once
     *  through {@code GpuView.nativeCopied(done, written)}. Any thread. */
    void copy(String text, String html, long done);
    /** The mouse or stylus cursor over the page ({@code cursor} wire name), or null to leave it. */
    void cursor(String name);
}
