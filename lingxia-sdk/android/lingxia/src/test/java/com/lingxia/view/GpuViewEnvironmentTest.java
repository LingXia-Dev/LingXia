package com.lingxia.view;

import android.content.res.Configuration;
import android.view.MotionEvent;
import org.json.JSONObject;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.annotation.Config;
import java.lang.reflect.Method;
import static org.junit.Assert.*;

/** Android mechanics around the shared core: environment sampling, surfaces, gestures and teardown. */
@RunWith(RobolectricTestRunner.class)
@Config(manifest = Config.NONE, sdk = 28)
public class GpuViewEnvironmentTest {
    @Before public void loadCore() { GpuNative.load(); }

    private JSONObject sample(GpuView view) throws Exception {
        Method method = GpuView.class.getDeclaredMethod("measureFacts");
        method.setAccessible(true);
        return new JSONObject((String) method.invoke(view));
    }

    @Test public void retainedPageResamplesFontsWithoutAViewConfigurationCallback() throws Exception {
        android.content.Context base = RuntimeEnvironment.getApplication();
        Configuration normal = new Configuration(base.getResources().getConfiguration());
        normal.fontScale = 1.0f;
        Configuration large = new Configuration(normal); large.fontScale = 2.0f;
        android.content.Context context = base.createConfigurationContext(normal);
        GpuView view = new GpuView(context, "", "test:environment", null);
        JSONObject first = sample(view);
        android.util.DisplayMetrics metrics = new android.util.DisplayMetrics();
        metrics.setTo(context.getResources().getDisplayMetrics());
        metrics.scaledDensity = metrics.density * large.fontScale;
        context.getResources().updateConfiguration(large, metrics);
        JSONObject enlarged = sample(view);
        assertEquals(14.0, first.getJSONArray("text_scale").getJSONArray(14).getDouble(1), 0.01);
        assertEquals(28.0, enlarged.getJSONArray("text_scale").getJSONArray(14).getDouble(1), 0.01);
        view.dispose();
    }

    @Test public void surfaceKeepsFullColorForCpuFrames() throws Exception {
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
        java.lang.reflect.Field field = GpuView.class.getDeclaredField("surface");
        field.setAccessible(true);
        android.view.SurfaceView surface = (android.view.SurfaceView) field.get(view);
        org.robolectric.shadows.ShadowSurfaceView.FakeSurfaceHolder holder =
                org.robolectric.Shadows.shadowOf(surface).getFakeSurfaceHolder();
        // 8888 rows, not the holder's RGB_565 default; a CPU-only page is opaque.
        assertEquals(view.drawsOnCpu() ? android.graphics.PixelFormat.RGBX_8888 : android.graphics.PixelFormat.RGBA_8888,
            holder.getRequestedFormat());
        view.dispose();
    }

    @Test public void interruptedRefreshGestureIsCanceledOnce() throws Exception {
        for (int interruption = 0; interruption < 3; interruption++) {
            GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
            view.resume();
            android.view.View surface = view.getChildAt(1);
            java.util.ArrayList<Integer> events = new java.util.ArrayList<>();
            view.setPullToRefresh(event -> {
                events.add(event.getActionMasked());
                return true;
            });
            android.view.MotionEvent move = android.view.MotionEvent.obtain(0, 1, android.view.MotionEvent.ACTION_MOVE, 10, 200, 0);
            try { assertTrue(surface.onTouchEvent(move)); } finally { move.recycle(); }
            if (interruption == 0) view.onWindowFocusChanged(false);
            else if (interruption == 1) view.pause();
            else view.surfaceDestroyed(((android.view.SurfaceView)surface).getHolder());
            view.onWindowFocusChanged(false);
            assertEquals(java.util.Arrays.asList(android.view.MotionEvent.ACTION_MOVE, android.view.MotionEvent.ACTION_CANCEL), events);
            view.dispose();
        }
    }

    private java.util.List<Integer> pullSequence(int first, int second, int... actions) {
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
        view.resume();
        android.view.View surface = view.getChildAt(1);
        java.util.ArrayList<Integer> events = new java.util.ArrayList<>();
        view.setPullToRefresh(event -> {
            events.add(event.getActionMasked());
            return event.getActionMasked() == MotionEvent.ACTION_MOVE;
        });
        MotionEvent.PointerProperties one = new MotionEvent.PointerProperties();
        one.id = 0;
        one.toolType = first;
        MotionEvent.PointerProperties two = new MotionEvent.PointerProperties();
        two.id = 1;
        two.toolType = second;
        long time = 0;
        try {
            for (int action : actions) {
                boolean pair = action == MotionEvent.ACTION_POINTER_DOWN || action == MotionEvent.ACTION_POINTER_UP;
                int indexed = pair ? action | (1 << MotionEvent.ACTION_POINTER_INDEX_SHIFT) : action;
                MotionEvent event = MotionEvent.obtain(0, ++time, indexed, pair ? 2 : 1,
                        new MotionEvent.PointerProperties[]{one, two},
                        new MotionEvent.PointerCoords[]{new MotionEvent.PointerCoords(), new MotionEvent.PointerCoords()},
                        0, 0, 1, 1, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0);
                try { surface.onTouchEvent(event); } finally { event.recycle(); }
            }
            return events;
        } finally { view.dispose(); }
    }

    @Test public void aLonePenOrEraserCanPullToRefresh() {
        for (int tool : new int[]{MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER}) {
            assertEquals(java.util.Arrays.asList(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP),
                    pullSequence(tool, MotionEvent.TOOL_TYPE_UNKNOWN,
                            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP));
        }
    }

    @Test public void aPenCancelsAFingerPullAndOverlapCannotStartANewPull() {
        assertEquals(java.util.Arrays.asList(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE,
                        MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_DOWN),
                pullSequence(MotionEvent.TOOL_TYPE_FINGER, MotionEvent.TOOL_TYPE_ERASER,
                        MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_POINTER_DOWN,
                        MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP, MotionEvent.ACTION_DOWN));
        for (int first : new int[]{MotionEvent.TOOL_TYPE_FINGER, MotionEvent.TOOL_TYPE_STYLUS}) {
            int second = first == MotionEvent.TOOL_TYPE_FINGER ? MotionEvent.TOOL_TYPE_ERASER : MotionEvent.TOOL_TYPE_FINGER;
            assertEquals(java.util.Collections.singletonList(MotionEvent.ACTION_DOWN),
                    pullSequence(first, second, MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN,
                            MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP));
        }
    }

    @Test public void aPenPullFollowsItsIdThroughAPalmAndEndsOnlyOnPenUp() {
        for (boolean penFirst : new boolean[]{true, false}) {
            GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
            view.resume();
            android.view.View surface = view.getChildAt(1);
            java.util.ArrayList<String> events = new java.util.ArrayList<>();
            view.setPullToRefresh(event -> {
                assertEquals(1, event.getPointerCount());
                assertEquals(7, event.getPointerId(0));
                events.add(event.getActionMasked() + "@" + Math.round(event.getRawY()));
                return event.getActionMasked() == MotionEvent.ACTION_MOVE;
            });
            MotionEvent.PointerProperties pen = new MotionEvent.PointerProperties();
            pen.id = 7;
            pen.toolType = MotionEvent.TOOL_TYPE_STYLUS;
            MotionEvent.PointerProperties palm = new MotionEvent.PointerProperties();
            palm.id = 3;
            palm.toolType = MotionEvent.TOOL_TYPE_FINGER;
            MotionEvent.PointerCoords tip = new MotionEvent.PointerCoords();
            MotionEvent.PointerCoords hand = new MotionEvent.PointerCoords();
            hand.y = 500;
            int second = 1 << MotionEvent.ACTION_POINTER_INDEX_SHIFT;
            int[] actions = {MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_POINTER_DOWN | second,
                    MotionEvent.ACTION_MOVE, MotionEvent.ACTION_POINTER_UP | (penFirst ? second : 0),
                    MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP};
            try {
                for (int i = 0; i < actions.length; i++) {
                    tip.y = 20 * i;
                    boolean palmAtZero = i == 3 || i == 4 || (i > 4 && penFirst);
                    MotionEvent event = MotionEvent.obtain(0, i, actions[i], i >= 2 && i <= 4 ? 2 : 1,
                            new MotionEvent.PointerProperties[]{palmAtZero ? palm : pen, palmAtZero ? pen : palm},
                            new MotionEvent.PointerCoords[]{palmAtZero ? hand : tip, palmAtZero ? tip : hand},
                            0, 0, 1, 1, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0);
                    event.offsetLocation(0, -10);
                    try { surface.onTouchEvent(event); } finally { event.recycle(); }
                }
                assertEquals(penFirst ? java.util.Arrays.asList("0@0", "2@20", "2@60", "1@80")
                        : java.util.Arrays.asList("0@0", "2@20", "2@60", "2@100", "1@120"), events);
            } finally { view.dispose(); }
        }
    }

    @Test public void retainedPageVisibilityHidesItsSurfaceAndResumeRestoresIt() throws Exception {
        android.app.Activity activity = org.robolectric.Robolectric.buildActivity(android.app.Activity.class).setup().get();
        android.widget.FrameLayout parent = new android.widget.FrameLayout(activity);
        GpuView view = new GpuView(activity, "", "test:environment", null);
        parent.addView(view); activity.setContentView(parent);
        android.view.View surface = view.getChildAt(1);
        view.resume(); assertEquals(android.view.View.VISIBLE, surface.getVisibility());
        parent.setVisibility(android.view.View.GONE);
        assertEquals(android.view.View.INVISIBLE, surface.getVisibility());
        parent.setVisibility(android.view.View.VISIBLE);
        assertEquals(android.view.View.VISIBLE, surface.getVisibility());
        view.pause(); assertEquals(android.view.View.INVISIBLE, surface.getVisibility());
        parent.setVisibility(android.view.View.GONE); parent.setVisibility(android.view.View.VISIBLE);
        assertEquals(android.view.View.INVISIBLE, surface.getVisibility());
        view.resume(); assertEquals(android.view.View.VISIBLE, surface.getVisibility());
        view.dispose();
    }

    @Test @Config(sdk = 31) public void aPullOrSlideMovesTheShownPageNotItsInsets() throws Exception {
        android.app.Activity activity = org.robolectric.Robolectric.buildActivity(android.app.Activity.class).setup().get();
        android.widget.FrameLayout root = new android.widget.FrameLayout(activity);
        android.widget.FrameLayout wrapper = new android.widget.FrameLayout(activity);
        GpuView view = new GpuView(activity, "", "test:environment", null);
        wrapper.addView(view); root.addView(wrapper); activity.setContentView(root);
        int w = android.view.View.MeasureSpec.makeMeasureSpec(1080, android.view.View.MeasureSpec.EXACTLY);
        int h = android.view.View.MeasureSpec.makeMeasureSpec(1830, android.view.View.MeasureSpec.EXACTLY);
        root.measure(w, h); root.layout(0, 0, 1080, 1830);
        view.resume();
        JSONObject laidOut = sample(view);
        wrapper.setTranslationY(420); wrapper.setTranslationX(-300);
        JSONObject moved = sample(view);
        assertEquals("system insets", laidOut.get("system_insets").toString(), moved.get("system_insets").toString());
        assertEquals("keyboard", laidOut.getInt("keyboard"), moved.getInt("keyboard"));
        view.pause();
        assertNotEquals("a kept page is framed by its translation",
            laidOut.get("system_insets").toString(), sample(view).get("system_insets").toString());
        view.dispose();
    }

    @Test @Config(sdk = 31) public void aKeptPageHidesItsSurfaceLayerAndTheCurrentPageShowsIt() throws Exception {
        android.app.Activity activity = org.robolectric.Robolectric.buildActivity(android.app.Activity.class).setup().get();
        android.widget.FrameLayout parent = new android.widget.FrameLayout(activity);
        GpuView view = new GpuView(activity, "", "test:environment", null);
        parent.addView(view); activity.setContentView(parent);
        view.resume(); assertTrue("current: shown", view.layerShown);
        view.pause(); assertFalse("kept: hidden, not only moved", view.layerShown);
        assertEquals("kept: the surface survives", android.view.View.VISIBLE, view.getChildAt(1).getVisibility());
        view.resume(); assertTrue("current again: shown", view.layerShown);
        parent.setVisibility(android.view.View.GONE); assertFalse("not shown: hidden", view.layerShown);
        parent.setVisibility(android.view.View.VISIBLE); assertTrue(view.layerShown);
        view.dispose();
    }

    @Test @Config(sdk = 31) public void hiddenPagesMoveARetainedSurfaceOffScreenAndTakeNoInputOrSemantics() throws Exception {
        android.app.Activity activity = org.robolectric.Robolectric.buildActivity(android.app.Activity.class).setup().get();
        android.widget.FrameLayout parent = new android.widget.FrameLayout(activity);
        GpuView view = new GpuView(activity, "", "test:environment", null);
        parent.addView(view); activity.setContentView(parent);
        android.view.View surface = view.getChildAt(1);
        view.resume();
        assertEquals(0f, surface.getTranslationX(), 0f);
        String shownInsets = sample(view).getJSONArray("system_insets").toString();
        view.pause();
        assertEquals("the off-screen move is not an inset", shownInsets, sample(view).getJSONArray("system_insets").toString());
        assertEquals("retained: the surface survives", android.view.View.VISIBLE, surface.getVisibility());
        assertTrue("moved off screen", surface.getTranslationX() < 0f);
        for (int width : new int[] {1080, 2387, 4096}) {
            int spec = android.view.View.MeasureSpec.makeMeasureSpec(width, android.view.View.MeasureSpec.EXACTLY);
            view.measure(spec, spec); view.layout(0, 0, width, width);
            assertTrue("still fully off screen at width " + width, surface.getTranslationX() + surface.getWidth() <= 0f);
        }
        assertEquals(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS, view.getImportantForAccessibility());
        android.view.MotionEvent down = android.view.MotionEvent.obtain(0, 0, android.view.MotionEvent.ACTION_DOWN, 5, 5, 0);
        try { assertFalse("hidden pages take no input", surface.onTouchEvent(down)); } finally { down.recycle(); }
        view.setSurfaceRetained(false);
        assertEquals("released: the surface goes", android.view.View.INVISIBLE, surface.getVisibility());
        view.setSurfaceRetained(true);
        boolean[] revealed = {false};
        view.revealOnFirstFrame(() -> revealed[0] = true); view.resume();
        assertTrue("unrevealed until its first frame", surface.getTranslationX() < 0f);
        assertFalse(revealed[0]);
        // A page that has never presented waits for its first frame; only the watchdog reveals it.
        GpuView fresh = new GpuView(activity, GpuNative.module("function render(){return h('text',{},'a')}"), "test:environment", null);
        boolean[] freshRevealed = {false};
        fresh.revealOnFirstFrame(() -> freshRevealed[0] = true);
        org.robolectric.shadows.ShadowLooper looper = org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper());
        looper.idleFor(java.time.Duration.ofMillis(400));
        assertFalse("a first visit is not cut short at the returning-page deadline", freshRevealed[0]);
        looper.idleFor(java.time.Duration.ofMillis(2000));
        assertTrue("the watchdog reveals a page that never presents", freshRevealed[0]);
        fresh.dispose();
        assertEquals(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_AUTO, view.getImportantForAccessibility());
        view.dispose();
    }

    @Test public void touchesWithoutAPresentedFrameReachTheHostAndTheFeedbackLayerStaysInert() throws Exception {
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
        android.view.View surface = view.getChildAt(1), feedback = view.getChildAt(2);
        assertFalse(feedback.isClickable());
        assertFalse(feedback.isFocusable());
        assertEquals(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO, feedback.getImportantForAccessibility());
        int spec = android.view.View.MeasureSpec.makeMeasureSpec(200, android.view.View.MeasureSpec.EXACTLY);
        view.measure(spec, spec); view.layout(0, 0, 200, 200);
        android.view.MotionEvent down = android.view.MotionEvent.obtain(0, 0, android.view.MotionEvent.ACTION_DOWN, 50, 50, 0);
        assertFalse("nothing is presented, so the gesture is the host's", surface.onTouchEvent(down));
        down.recycle();
        view.dispose();
        assertFalse("disposal leaves the core inert", view.canScrollVertically(1));
    }

    /** An activity's manager is its own on a device; Robolectric hands every context the same one. */
    public static class OwnAutofillActivity extends android.app.Activity {
        private final Object autofill = org.robolectric.shadow.api.Shadow.newInstanceOf(android.view.autofill.AutofillManager.class);
        @Override public Object getSystemService(String name) {
            Object service = super.getSystemService(name);
            return service instanceof android.view.autofill.AutofillManager ? autofill : service;
        }
    }

    @Test public void autofillGoesThroughTheActivityShowingThePageAndEndsThereOnceItLeft() {
        android.app.Activity activity = org.robolectric.Robolectric.buildActivity(OwnAutofillActivity.class).setup().get();
        android.view.autofill.AutofillManager shown = activity.getSystemService(android.view.autofill.AutofillManager.class);
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
        assertNotSame(shown, view.getContext().getSystemService(android.view.autofill.AutofillManager.class));
        assertNull(view.autofillManager());
        activity.setContentView(view);
        assertSame(shown, view.autofillManager());
        ((android.view.ViewGroup) view.getParent()).removeView(view);
        assertSame(shown, view.autofillManager());
        view.dispose();
    }

    @Test public void activityConfigurationSurvivesModuleReloadAndHostPushesStayInTheCore() throws Exception {
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:environment", null);
        Configuration configuration = new Configuration(view.getResources().getConfiguration());
        configuration.uiMode = Configuration.UI_MODE_NIGHT_YES;
        view.onConfigurationChanged(configuration);
        configuration.uiMode = Configuration.UI_MODE_NIGHT_NO;
        assertTrue(sample(view).getBoolean("dark"));
        view.updateEnvironment("{\"kind\":\"surface\",\"revision\":1,\"context\":{\"sizeClass\":\"regular\",\"canDock\":true,\"width\":800,\"height\":600}}");
        view.reload("new module");
        JSONObject retained = sample(view);
        assertTrue(retained.getBoolean("dark"));
        assertFalse("the core overlays host pushes", retained.has("sizeClass") || retained.has("canDock"));
        view.onConfigurationChanged(configuration);
        assertFalse(sample(view).getBoolean("dark"));
        view.dispose();
    }

    @Test public void inputRepliesFromAReplacedPageNeverReachTheEditor() throws Exception {
        int[] errors = {0};
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), GpuNative.module("function render(){return h('text',{},'a')}"),
            "test:environment", new GpuView.Listener() {
                public void onLoaded() { }
                public void onFrame() { }
                public void onError(Throwable error) { errors[0]++; }
            });
        GpuNative.settle();
        java.lang.reflect.Field input = GpuView.class.getDeclaredField("ime"); input.setAccessible(true);
        GpuIme ime = (GpuIme)input.get(view);
        ime.focus(new JSONObject("{identity:'editor',tag:'input',input:{enabled:true}}"), 1);
        view.reload(GpuNative.module("function render(){return h('text',{},'b')}"));
        GpuNative.settle();
        assertFalse("the replaced page's focus reply was dropped", ime.hasFocus());
        java.lang.reflect.Field replies = GpuView.class.getDeclaredField("inputReplies"); replies.setAccessible(true);
        assertTrue(((java.util.Map<?, ?>)replies.get(view)).isEmpty());
        assertEquals(0, errors[0]);
        view.dispose();
    }
}
