package com.lingxia.view;

import android.app.Activity;
import android.graphics.Insets;
import android.view.View;
import android.view.WindowInsets;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.annotation.Config;
import org.robolectric.annotation.Implementation;
import org.robolectric.annotation.Implements;
import org.robolectric.shadows.ShadowViewGroup;
import org.robolectric.shadows.ShadowViewRootImpl;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

@RunWith(RobolectricTestRunner.class)
@Config(manifest = Config.NONE, sdk = 35, qualifiers = "w600dp-h1000dp-mdpi", instrumentedPackages = "com.lingxia.view",
    shadows = {GpuKeyboardTest.Window.class, GpuKeyboardTest.Host.class})
public class GpuKeyboardTest {
    @Implements(className = "android.view.ViewRootImpl")
    public static class Window extends ShadowViewRootImpl {
        static WindowInsets insets = new WindowInsets.Builder().build();
        @Implementation protected WindowInsets getWindowInsets(boolean force) { return insets; }
    }

    @Implements(value = GpuView.class, isInAndroidSdk = false)
    public static class Host extends ShadowViewGroup {
        static int frames;
        @Implementation protected static long nativeHostCreate(GpuPlatform platform, String worker, boolean logic, long owner) {
            return 1;
        }
        @Implementation protected static void nativeRedrawBehind(long host) { frames++; }
    }

    private static JSONObject sample(GpuView page) throws Exception {
        java.lang.reflect.Method method = GpuView.class.getDeclaredMethod("measureFacts");
        method.setAccessible(true);
        return new JSONObject((String) method.invoke(page));
    }

    @Test public void keyboardDismissalReachesAPageThatOnlyGetsGlobalLayout() throws Exception {
        Activity activity = Robolectric.buildActivity(Activity.class).setup().get();
        Window.insets = new WindowInsets.Builder().setInsets(WindowInsets.Type.ime(), Insets.of(0, 0, 0, 323))
                .setVisible(WindowInsets.Type.ime(), true).build();
        GpuView page = new GpuView(activity, null, "test:keyboard", null);
        android.view.ViewGroup root = (android.view.ViewGroup) activity.getWindow().getDecorView();
        root.addView(page, 600, 1000);
        page.resume();
        root.measure(View.MeasureSpec.makeMeasureSpec(600, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(1000, View.MeasureSpec.EXACTLY));
        root.layout(0, 0, 600, 1000);
        page.getViewTreeObserver().dispatchOnGlobalLayout();
        JSONObject opened = sample(page);
        assertEquals(1000, opened.getInt("height"));
        assertEquals(323, opened.getInt("keyboard"));

        int before = Host.frames;
        Window.insets = new WindowInsets.Builder().build();
        page.getViewTreeObserver().dispatchOnGlobalLayout();
        assertTrue("a frame must sample the changed keyboard", Host.frames > before);
        JSONObject closed = sample(page);
        assertEquals(1000, closed.getInt("height"));
        assertEquals(0, closed.getInt("keyboard"));
        int after = Host.frames;
        page.getViewTreeObserver().dispatchOnGlobalLayout();
        assertEquals(after, Host.frames);
        page.dispose();
    }
}
