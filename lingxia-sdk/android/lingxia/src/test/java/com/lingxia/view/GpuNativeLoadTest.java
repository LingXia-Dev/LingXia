package com.lingxia.view;

import java.util.ArrayList;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;
import static org.junit.Assert.*;

/** The JNI adapter drives the real shared host: frames, input, semantics and images. */
@RunWith(RobolectricTestRunner.class)
@Config(manifest = Config.NONE, sdk = 28)
public class GpuNativeLoadTest {
    @Before public void loadCore() { GpuNative.load(); }

    /** A platform whose "main thread" is the test thread. */
    static final class Fake implements GpuPlatform {
        final LinkedBlockingQueue<Long> tasks = new LinkedBlockingQueue<>();
        final ArrayList<Long> delayed = new ArrayList<>();
        final ArrayList<String> frames = new ArrayList<>(), events = new ArrayList<>();
        // CPU frames are drawn from the raster pool, not the host's thread.
        final java.util.List<byte[]> pixels = java.util.Collections.synchronizedList(new ArrayList<>());
        boolean vsync, dark;
        int loaded, presented;
        public void post(long task, long delay) { if (delay == 0) tasks.add(task); else synchronized (delayed) { delayed.add(task); } }
        public void requestVsync() { vsync = true; }
        public String environment() {
            return "{\"width\":200,\"height\":300,\"scale\":2,\"dark\":" + dark + ",\"system_insets\":[0,0,0,0],\"chrome_insets\":[0,0,0,0],"
                + "\"keyboard\":0,\"locale\":\"en\",\"fine_pointer\":false,\"animation_scale\":1,\"reduce_motion\":false,\"runner\":false}";
        }
        public int readingTimeMs() { return 0; }
        public void videoLayers(long[] layers, int[] rects) { }
        public void pictureWebViews(String ids, float scale) { }
        public android.view.Surface cpuSurface() { return null; }
        public boolean presentPixels(java.nio.ByteBuffer rgba, int width, int height) { assertEquals(rgba.capacity(), width * height * 4); byte[] copy = new byte[rgba.capacity()]; rgba.get(copy); pixels.add(copy); return true; }
        public void gpuAttached(boolean attached) { }
        public void gpuRefused() { }
        public void announce(int event, int id) { events.add("announce " + event); }
        public void announceText(int id, boolean secure, String before, String after) { }
        public void announceSelection(int id, boolean secure, String text, int start, int end) { }
        public void announceClicked() { events.add("announce-clicked"); }
        public void announceLive(int id, String text, boolean assertive) { events.add("live:" + (assertive ? "assertive:" : "polite:") + text); }
        // Frames are pulled as the view does; the last host pumped presented this one.
        long host;
        public void frame(long generation, String editor, boolean selection, float scale) { frames.add(GpuView.nativeFrame(host)); }
        public void imeFocus(int node, long commit, boolean touch, float x, float y, boolean word) { }
        public void autofillEnded() { events.add("autofill-ended"); }
        public void imeActivation() { }
        public void imeReset() { }
        public void imeHold(int state) { }
        public void imeKeyLeft() { }
        public void inputReply(long callback, String reply) { events.add("reply:" + reply); }
        public void press(int node) { events.add("press"); }
        public void clearPress() { events.add("clear-press"); }
        public void focusRing(int node) { }
        public void clearFocusRing() { }
        public void claim(boolean exclusive) { }
        public void armLongPress() { }
        public void cancelLongPress() { }
        public void fling(String region, boolean horizontal, float velocity) { }
        public void stopFling() { }
        public void clicked() { events.add("clicked"); }
        public void haptic(String pulse) { }
        public void topLayer(boolean modal) { }
        public void videoFullscreen(boolean on) { }
        public void chromeSnapshot(long generation) { }
        public int editText(int node, String text, int start, int end) { events.add("edit:" + text); return 0; }
        public void loaded() { loaded++; }
        public void presented() { presented++; }
        public boolean restart(long connection) { return false; }
        // A throw inside a JNI callback never reaches the test; pump reports it instead.
        volatile String failure;
        public void recovery(int message, int action, boolean retained, String error, String detail) { if (message >= 0) failure = error; }
        final ArrayList<String> copied = new ArrayList<>();
        public void copy(String text, String html, long done) { copied.add(text); GpuView.nativeCopied(done, true); }
        public void revealed(boolean hold) { }
        /** Frames presented when each cover came off. */
        final ArrayList<Integer> uncovered = new ArrayList<>();
        public void uncover() { uncovered.add(presented); }
        /** Host chrome pushes: frames presented before each, then its canvas. */
        final ArrayList<int[]> chromes = new ArrayList<>();
        public void hostChrome(int canvas, int bar, int barLine, int content, int contentMuted, int accent, boolean dark) {
            chromes.add(new int[] {presented, canvas});
        }
        final ArrayList<String> menus = new ArrayList<>();
        public boolean canPaste() { return true; }
        public void textMenu(String menu) { menus.add(menu); }
        public void cursor(String name) {}

        /** Run posted work and vsyncs until {@code done} holds. */
        void pump(long host, java.util.function.BooleanSupplier done) throws InterruptedException {
            this.host = host;
            long deadline = System.currentTimeMillis() + 20000;
            while (!done.getAsBoolean()) {
                if (failure != null) fail(failure);
                assertTrue("host deadline", System.currentTimeMillis() < deadline);
                Long task = tasks.poll(20, TimeUnit.MILLISECONDS);
                if (task != null) GpuView.nativeRunTask(task);
                else if (vsync) { vsync = false; GpuView.nativeVsync(host); }
            }
        }
        void release() {
            // Every posted task runs exactly once so its native box is freed.
            for (Long task; (task = tasks.poll()) != null;) GpuView.nativeRunTask(task);
            // A task may post another (a retry timer), so drain until none is left.
            while (true) {
                ArrayList<Long> due;
                synchronized (delayed) { if (delayed.isEmpty()) break; due = new ArrayList<>(delayed); delayed.clear(); }
                for (long task : due) GpuView.nativeRunTask(task);
                for (Long task; (task = tasks.poll()) != null;) GpuView.nativeRunTask(task);
            }
        }
    }

    private static JSONObject last(Fake fake) throws Exception { return new JSONObject(fake.frames.get(fake.frames.size() - 1)); }
    private static String text(JSONObject frame, String id) {
        JSONArray nodes = frame.optJSONArray("nodes");
        for (int i = 0; i < nodes.length(); i++) if (id.equals(nodes.optJSONObject(i).optString("testId"))) return nodes.optJSONObject(i).optString("text");
        return null;
    }

    /** Images load in Rust; without an image owner the host settles them as failed, with no Java call. */
    @Test public void hostPushesReachTheViewEnvironment() throws Exception {
        Fake fake = new Fake();
        long host = GpuView.nativeHostCreate(fake, "test:jvm", false, 0);
        try {
            GpuView.nativeLoad(host, GpuNative.module(
                "function render(){const e=useEnv();return h('text',{'data-testid':'env'},e.canDock+' '+e.sizeClass+' '+e.language)}"));
            GpuView.nativeSetVisible(host, true);
            fake.pump(host, () -> fake.presented >= 1);
            assertEquals("false compact en", text(last(fake), "env"));
            GpuView.nativeUpdateEnvironment(host, "{\"kind\":\"surface\",\"revision\":2,\"context\":{\"sizeClass\":\"regular\",\"canDock\":true,\"width\":800,\"height\":600}}");
            GpuView.nativeUpdateEnvironment(host, "{\"kind\":\"language\",\"revision\":3,\"language\":\"zh-Hans-CN\"}");
            GpuView.nativeUpdateEnvironment(host, "{\"kind\":\"surface\",\"revision\":1,\"context\":{\"sizeClass\":\"compact\",\"canDock\":false,\"width\":1,\"height\":1}}");
            fake.pump(host, () -> { try { return "true regular zh-Hans-CN".equals(text(last(fake), "env")); } catch (Exception e) { throw new AssertionError(e); } });
        } finally { GpuView.nativeHostRelease(host); }
    }

    /** A scheme change's picture stays until a frame in the new scheme is on screen. */
    @Test public void aCoverComesOffWithTheFirstFrameInTheNewScheme() throws Exception {
        Fake fake = new Fake();
        long host = GpuView.nativeHostCreate(fake, "test:jvm-cover", false, 0);
        try {
            GpuView.nativeLoad(host, GpuNative.module(
                "function render(){return h('text',{'data-testid':'scheme'},useEnv().appearance)}"));
            GpuView.nativeSetVisible(host, true);
            fake.pump(host, () -> fake.presented >= 1);
            int before = fake.presented;
            fake.dark = true;
            GpuView.nativeCover(host);
            GpuView.nativeEnvironmentChanged(host);
            fake.pump(host, () -> !fake.uncovered.isEmpty());
            assertTrue("after a new frame", fake.uncovered.get(0) > before);
            assertEquals("dark", text(last(fake), "scheme"));
            assertEquals("once", 1, fake.uncovered.size());
        } finally { GpuView.nativeHostRelease(host); }
    }

    @Test public void hostChromeArrivesBeforeTheFirstFrameItColours() throws Exception {
        Fake fake = new Fake();
        long host = GpuView.nativeHostCreate(fake, "test:jvm-chrome", false, 0);
        try {
            GpuView.nativeLoad(host, GpuNative.module("function render(){return h('text',{},'page')}"));
            GpuView.nativeSetVisible(host, true);
            fake.pump(host, () -> fake.presented >= 1);
            assertEquals("one push", 1, fake.chromes.size());
            assertEquals("before the first frame", 0, fake.chromes.get(0)[0]);
            assertEquals("an opaque canvas", 0xff, fake.chromes.get(0)[1] >>> 24);
        } finally { GpuView.nativeHostRelease(host); }
    }

    @Test public void presentedFramesDriveTapsAndSemanticsThroughTheHost() throws Exception {
        Fake fake = new Fake();
        long host = GpuView.nativeHostCreate(fake, "test:jvm", false, 0);
        GpuView.nativeLoad(host, GpuNative.module(
            "function render(){const n=useLocal(0);return h('view',{},h('button',{'data-testid':'add',onClick:()=>n.set(n.value+1),style:{height:60}},'Count '+n.value),h('image',{src:'lx://pic.png',style:{width:20,height:20}}))}"));
        fake.pump(host, () -> fake.loaded == 1);
        GpuView.nativeSetVisible(host, true);
        fake.pump(host, () -> fake.presented == 1 && !fake.pixels.isEmpty());
        assertEquals("Count 0", text(last(fake), "add"));
        assertEquals("device pixels", 200 * 300 * 4, fake.pixels.get(0).length);
        assertTrue(fake.events.contains("announce 6"));
        JSONObject roots = new JSONObject(GpuView.nativeSemanticRoots(host));
        int button = roots.getJSONArray("roots").getInt(0);
        JSONObject node = new JSONObject(GpuView.nativeSemanticNode(host, button));
        assertEquals("button", node.getString("role"));
        assertEquals("Count 0", node.getString("name"));
        assertFalse("a button does not request middle", GpuView.nativePointer(host, 0, -1, 2, true, 40, 40, -1, 0, 8, 0, 0, 50, -1));
        assertFalse(GpuView.nativePointer(host, 2, -1, 2, true, 40, 40, -1, 0, 8, 0, 0, 50, -1));
        assertTrue(GpuView.nativePointer(host, 0, 0, 0, false, 40, 40, -1, 0, 8, 0, 0, 50, -1));
        GpuView.nativePointer(host, 2, 0, 0, false, 40, 40, -1, 0, 8, 0, 0, 50, -1);
        assertTrue(fake.events.contains("clicked"));
        fake.pump(host, () -> { try { return "Count 1".equals(text(last(fake), "add")); } catch (Exception e) { throw new AssertionError(e); } });
        assertTrue(fake.events.contains("announce-clicked"));
        assertEquals("Count 1", new JSONObject(GpuView.nativeSemanticNode(host, button)).getString("name"));
        GpuView.nativeHostRelease(host);
        fake.release();
    }

    /** Core routes Select and Copy on static text; Java only writes the clipboard. */
    @Test public void accessibilityCopiesStaticTextThroughTheCore() throws Exception {
        Fake fake = new Fake();
        long host = GpuView.nativeHostCreate(fake, "test:jvm", false, 0);
        try {
            GpuView.nativeLoad(host, GpuNative.module(
                "function render(){return h('text',{'data-testid':'p',style:{userSelect:'text'}},'hello brave world')}"));
            GpuView.nativeSetVisible(host, true);
            fake.pump(host, () -> fake.presented >= 1);
            int id = new JSONObject(GpuView.nativeSemanticRoots(host)).getJSONArray("roots").getInt(0);
            assertFalse("nothing selected", GpuView.nativeAccessibility(host, id, GpuAccessibility.COPY, 0, ""));
            assertTrue(GpuView.nativeAccessibility(host, id, GpuAccessibility.SET_SELECTION, 6, "11"));
            fake.pump(host, () -> { try { return !new JSONObject(GpuView.nativeSemanticNode(host, id)).isNull("textSelection"); } catch (Exception e) { throw new AssertionError(e); } });
            String menu = fake.menus.get(fake.menus.size() - 1);
            assertTrue("the core shows the static-text menu: " + menu, menu.contains("\"copy\"") && menu.contains("\"selectAll\""));
            assertTrue(GpuView.nativeAccessibility(host, id, GpuAccessibility.COPY, 0, ""));
            fake.pump(host, () -> !fake.copied.isEmpty());
            assertEquals("brave", fake.copied.get(0));
            assertEquals(GpuAccessibility.COPY, GpuAccessibility.action(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY));
        } finally { GpuView.nativeHostRelease(host); fake.release(); }
    }

    /** A tapped `<select>` opens the View's own picker; no platform picker is asked for. */
    @Test public void aSelectOpensTheViewsPicker() throws Exception {
        Fake fake = new Fake();
        long host = GpuView.nativeHostCreate(fake, "test:jvm", false, 0);
        try {
            GpuView.nativeLoad(host, GpuNative.module(
                "function render(){const plan=useLocal('m');return h('view',{},h('select',{'data-testid':'s',bind:plan,'aria-label':'Plan',options:[{value:'m',label:'Monthly'},{value:'y',label:'Yearly'}]}),h('text',{'data-testid':'t'},plan.value))}"));
            GpuView.nativeSetVisible(host, true);
            fake.pump(host, () -> fake.presented >= 1);
            int box = new JSONObject(GpuView.nativeSemanticRoots(host)).getJSONArray("roots").getInt(0);
            assertEquals("combo-box", new JSONObject(GpuView.nativeSemanticNode(host, box)).getString("role"));
            assertTrue(GpuView.nativeAccessibility(host, box, GpuAccessibility.CLICK, 0, ""));
            fake.pump(host, () -> { try { return text(last(fake), "lx-picker-option-1") != null; } catch (Exception e) { throw new AssertionError(e); } });
        } finally { GpuView.nativeHostRelease(host); fake.release(); }
    }
}
