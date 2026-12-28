package com.lingxia.webview;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.robolectric.util.ReflectionHelpers.ClassParameter.from;

import android.app.Activity;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import com.lingxia.lxapp.APIs.LxAppSurface;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.Shadows;
import org.robolectric.annotation.Config;
import org.robolectric.annotation.Implementation;
import org.robolectric.annotation.Implements;
import org.robolectric.util.ReflectionHelpers;

/** The window of a sign-in in a host without the browser, whose web view is the SDK's own. */
@RunWith(RobolectricTestRunner.class)
@Config(shadows = SignInWindowTest.Runtime.class, instrumentedPackages = "com.lingxia.app")
public final class SignInWindowTest {
    private static final String CALLBACK = "https://app.example/done?code=c";
    private static final Map<String, String> NAVIGATES =
            Collections.singletonMap("Upgrade-Insecure-Requests", "1");

    /** Takes the callback and lets everything else load. */
    @Implements(className = "com.lingxia.app.NativeApi")
    public static final class Runtime {
        static final List<String> asked = new ArrayList<>();
        static int acts;

        @Implementation
        protected static boolean urlSurfaceLoads(
                String surfaceId, String url, boolean mainFrame, boolean newWindow) {
            asked.add(surfaceId + (mainFrame ? " page " : " frame ") + url);
            return !url.equals(CALLBACK);
        }

        @Implementation
        protected static void urlSurfacePersonActed(String surfaceId, boolean byEngine) {
            acts++;
        }
    }

    @Before
    public void nothingAskedYet() {
        Runtime.asked.clear();
        Runtime.acts = 0;
    }

    private static WebResourceResponse answer(
            boolean signIn, String url, String method, boolean mainFrame, Map<String, String> headers) {
        WebView view = ReflectionHelpers.callInstanceMethod(
                LxAppSurface.INSTANCE, "createExternalWebView",
                from(Activity.class, Robolectric.buildActivity(Activity.class).get()),
                from(String.class, "sign-in"),
                from(String.class, "https://id.example/"),
                from(boolean.class, false),
                from(boolean.class, signIn));
        return Shadows.shadowOf(view).getWebViewClient().shouldInterceptRequest(
                view, CreateOptionsTokenTest.request(url, method, mainFrame, headers));
    }

    @Test
    public void a_form_and_a_frame_that_reach_the_callback_are_taken_before_the_network() {
        assertEquals(204, answer(true, CALLBACK, "POST", true, NAVIGATES).getStatusCode());
        assertEquals("the form is the act of the person", 1, Runtime.acts);
        assertEquals(204, answer(true, CALLBACK, "GET", false, NAVIGATES).getStatusCode());
        assertEquals(204, answer(true, CALLBACK, "POST", false, NAVIGATES).getStatusCode());
        assertEquals("a frame is no act of the person", 1, Runtime.acts);
        assertEquals(
                Arrays.asList(
                        "sign-in page " + CALLBACK,
                        "sign-in frame " + CALLBACK,
                        "sign-in frame " + CALLBACK),
                Runtime.asked);
    }

    @Test
    public void the_site_itself_loads() {
        String site = "https://id.example/next";
        assertNull(answer(true, site, "POST", true, NAVIGATES));
        assertNull(answer(true, site, "GET", false, NAVIGATES));
        assertEquals(2, Runtime.asked.size());
        // A page was asked about before; a frame's picture or script is no navigation.
        assertNull(answer(true, site, "GET", true, NAVIGATES));
        assertNull(answer(true, CALLBACK, "GET", false, Collections.emptyMap()));
        assertEquals(2, Runtime.asked.size());
    }

    @Test
    public void a_web_page_that_waits_for_no_callback_is_not_asked_about() {
        assertNull(answer(false, CALLBACK, "POST", true, NAVIGATES));
        assertNull(answer(false, CALLBACK, "GET", false, NAVIGATES));
        assertEquals(Collections.emptyList(), Runtime.asked);
    }
}
