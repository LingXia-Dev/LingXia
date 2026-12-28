package com.lingxia.webview;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertThrows;
import static org.junit.Assert.assertTrue;

import android.app.Activity;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.util.Base64;
import android.view.View;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.widget.FrameLayout;
import com.lingxia.lxapp.R;

import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.Shadows;
import org.robolectric.android.controller.ActivityController;
import org.robolectric.shadows.ShadowAlertDialog;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

@RunWith(RobolectricTestRunner.class)
public final class CreateOptionsTokenTest {
    private static final String[] RULES = {
        "bridge_transport",
        "embed_mailbox",
        "native_component_bridge",
        "native_console",
        "new_windows_without_handler",
        "scripted_windows",
        "downloads",
        "reports_blocked_downloads",
        "persistent_data",
        "site_storage",
        "proxy",
        "scrollbars",
        "proven_document_binding",
        "browser",
        "white_ground",
    };

    private static JSONObject rules(boolean value) throws Exception {
        JSONObject rules = new JSONObject();
        for (String name : RULES) {
            rules.put(name, value);
        }
        return rules;
    }

    private static JSONObject options(String profile, JSONObject rules) throws Exception {
        return new JSONObject().put("profile", profile).put("rules", rules);
    }

    private static String token(String json) {
        return Base64.encodeToString(
                json.getBytes(StandardCharsets.UTF_8),
                Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
    }

    private static LingXiaWebView.CreateOptions decode(JSONObject options) {
        return LingXiaWebView.CreateOptions.fromToken(token(options.toString()));
    }

    @Test
    public void reads_each_rule_from_the_token_whatever_the_profile_is_called() throws Exception {
        JSONObject rules = rules(false).put("native_console", true).put("downloads", true);
        LingXiaWebView.CreateOptions options = decode(
                options("a_profile_this_side_never_heard_of", rules)
                        .put("data_mode", "ephemeral")
                        .put("has_download_handler", true));

        assertEquals("ephemeral", options.dataMode);
        assertTrue(options.hasDownloadHandler);
        assertTrue(options.rules.nativeConsole);
        assertTrue(options.rules.downloads);
        assertFalse(options.rules.newWindowsWithoutHandler);
        assertFalse(options.rules.siteStorage);
        assertFalse(options.rules.proxy);
        assertFalse(options.rules.scrollbars);
        assertFalse(options.rules.provenDocumentBinding);
        assertFalse(options.rules.nativeComponentBridge);
        assertFalse(options.rules.bridgeTransport);
        assertFalse(options.rules.embedMailbox);
        assertFalse(options.rules.reportsBlockedDownloads);
        assertFalse(options.rules.persistentData);
        assertFalse(options.rules.browser);
        assertFalse(options.rules.whiteGround);
    }

    @Test
    public void page_addresses_in_logs_stop_at_the_host() {
        TestWebView view = new TestWebView(false);
        assertEquals("https://example.com", view.loggable("https://u:pw@example.com:8443/p?q=s#f"));
        assertEquals("lingxia://app/a.png", view.loggable("lingxia://app/a.png?v=1#f"));
        assertEquals("file:", view.loggable("FILE://share/private"));
        assertEquals("blob:", view.loggable("blob:https://example.com/private"));
        assertEquals("data:", view.loggable("data:text/plain,private"));
        assertEquals("tel:", view.loggable("tel:123"));
        assertEquals("?", view.loggable("not an address"));
    }

    @Test
    public void rejects_a_token_that_lacks_any_rule() throws Exception {
        for (String name : RULES) {
            JSONObject rules = rules(true);
            rules.remove(name);
            assertThrows(name, IllegalArgumentException.class,
                    () -> decode(options("app_page", rules)));
        }
        assertThrows(IllegalArgumentException.class,
                () -> decode(options("app_page", rules(true).put("downloads", "true"))));
        assertThrows(IllegalArgumentException.class,
                () -> decode(new JSONObject().put("profile", "app_page")));
    }

    @Test
    public void rejects_a_token_that_names_no_profile() throws Exception {
        assertThrows(IllegalArgumentException.class,
                () -> decode(new JSONObject().put("rules", rules(true))));
    }

    @Test
    public void rejects_an_unknown_data_mode_instead_of_the_persistent_default() throws Exception {
        assertThrows(IllegalArgumentException.class,
                () -> decode(options("browser_tab", rules(true)).put("data_mode", "partitioned")));
    }

    @Test
    public void rejects_a_missing_or_undecodable_token() {
        assertThrows(IllegalArgumentException.class, () -> LingXiaWebView.CreateOptions.fromToken(null));
        assertThrows(IllegalArgumentException.class, () -> LingXiaWebView.CreateOptions.fromToken(""));
        assertThrows(IllegalArgumentException.class, () -> LingXiaWebView.CreateOptions.fromToken("!!!"));
        assertThrows(IllegalArgumentException.class, () -> LingXiaWebView.CreateOptions.fromToken(token("[1]")));
    }

    @Test
    public void permits_nothing_before_a_token_is_applied() {
        ProfileRules none = LingXiaWebView.CreateOptions.unconfigured().rules;
        assertFalse(none.nativeConsole || none.newWindowsWithoutHandler || none.scriptedWindows
                || none.downloads || none.persistentData || none.siteStorage || none.proxy
                || none.scrollbars || none.provenDocumentBinding || none.nativeComponentBridge
                || none.bridgeTransport || none.embedMailbox || none.reportsBlockedDownloads
                || none.browser || none.whiteGround);
    }

    @Test
    public void main_frame_post_navigation_is_checked_and_blocked_before_network_or_proxy() {
        TestWebView blockedView = new TestWebView(true);
        blockedView.forceSkipRustIntercept = true;
        LingXiaWebViewClient client = new LingXiaWebViewClient(blockedView);

        WebResourceResponse blocked = client.shouldInterceptRequest(
                blockedView, request("https://untrusted.example/post", "POST", true));
        assertNotNull(blocked);
        assertEquals(204, blocked.getStatusCode());
        assertEquals(1, blockedView.navigationChecks);
        assertEquals("the form is the act of the person", 1, blockedView.acts);
        assertEquals(0, blockedView.schemeChecks);

        // Allowed main-frame POST proceeds (respecting proxy skip).
        TestWebView allowedView = new TestWebView(false);
        allowedView.forceSkipRustIntercept = true;
        LingXiaWebViewClient allowedClient = new LingXiaWebViewClient(allowedView);
        assertNull(allowedClient.shouldInterceptRequest(
                allowedView, request("https://trusted.example/post", "POST", true)));
        assertEquals(1, allowedView.navigationChecks);
        assertTrue(allowedView.lastSentForm);
        assertEquals(0, allowedView.schemeChecks);

        // A main-frame GET was asked about already, and a POST in a frame may be a script's.
        TestWebView getAndSubframe = new TestWebView(true);
        getAndSubframe.forceSkipRustIntercept = true;
        LingXiaWebViewClient otherClient = new LingXiaWebViewClient(getAndSubframe);
        assertNull(otherClient.shouldInterceptRequest(
                getAndSubframe, request("https://trusted.example/get", "GET", true)));
        assertNull(otherClient.shouldInterceptRequest(
                getAndSubframe, request("https://untrusted.example/sub", "POST", false)));
        assertEquals(0, getAndSubframe.navigationChecks);
    }

    @Test
    public void a_frame_that_goes_to_another_page_is_checked_and_what_it_loads_there_is_not() {
        TestWebView blockedView = new TestWebView(true);
        LingXiaWebViewClient client = new LingXiaWebViewClient(blockedView);
        String callback = "https://app.example/done?code=c";
        Map<String, String> navigates = Collections.singletonMap("Upgrade-Insecure-Requests", "1");
        for (String method : new String[] {"GET", "POST"}) {
            WebResourceResponse blocked = client.shouldInterceptRequest(
                    blockedView, request(callback, method, false, navigates));
            assertNotNull(method, blocked);
            assertEquals(204, blocked.getStatusCode());
        }
        assertEquals(2, blockedView.navigationChecks);
        assertEquals("a frame is no act of the person", 0, blockedView.acts);

        assertNull(client.shouldInterceptRequest(
                blockedView, request(callback, "GET", false, Collections.emptyMap())));
        assertEquals(2, blockedView.navigationChecks);
    }

    private static WebResourceRequest request(String url, String method, boolean mainFrame) {
        return request(url, method, mainFrame, Collections.emptyMap());
    }

    private static WebResourceRequest request(
            final String url,
            final String method,
            final boolean mainFrame,
            final Map<String, String> headers) {
        return new WebResourceRequest() {
            @Override public Uri getUrl() { return Uri.parse(url); }
            @Override public boolean isForMainFrame() { return mainFrame; }
            @Override public boolean isRedirect() { return false; }
            @Override public boolean hasGesture() { return true; }
            @Override public String getMethod() { return method; }
            @Override public Map<String, String> getRequestHeaders() {
                return headers;
            }
        };
    }

    @Test
    public void a_form_is_not_sent_again_and_its_load_ends() {
        TestWebView view = new TestWebView(false);
        List<String> answers = new ArrayList<>();
        Handler handler = new Handler(Looper.getMainLooper(), message -> {
            answers.add((String) message.obj);
            return true;
        });
        new LingXiaWebViewClient(view).onFormResubmission(
                view, handler.obtainMessage(0, "keep"), handler.obtainMessage(0, "send"));
        Shadows.shadowOf(Looper.getMainLooper()).idle();
        assertEquals(Collections.singletonList("keep"), answers);
        assertEquals(1, view.loadingEnds);
    }

    @Test
    public void only_the_browser_zooms_and_without_buttons() throws Exception {
        TestWebView view = new TestWebView(false);
        for (boolean browser : new boolean[] {true, false}) {
            LingXiaWebView.applyWebViewSettings(
                    view.getSettings(),
                    decode(options("a_profile", rules(false).put("browser", browser))));
            assertEquals(browser, view.getSettings().supportZoom());
            assertEquals(browser, view.getSettings().getBuiltInZoomControls());
            assertFalse(view.getSettings().getDisplayZoomControls());
        }
    }

    @Test
    public void a_page_that_may_not_fill_the_screen_is_told_so_once() {
        TestWebView view = new TestWebView(false);
        LingXiaWebChromeClient client = new LingXiaWebChromeClient(view, null);
        int[] hidden = {0};
        client.onShowCustomView(new View(view.getContext()), () -> hidden[0]++);
        assertEquals("not inside the engine's own call", 0, hidden[0]);
        Shadows.shadowOf(Looper.getMainLooper()).idle();
        client.onHideCustomView();
        assertEquals(1, hidden[0]);
    }

    @Test
    public void back_passes_an_address_that_failed_whoever_asks() {
        TestWebView view = new TestWebView(false);
        for (String url : new String[] {"https://a.test/", "https://dead.test/", "about:blank"}) {
            Shadows.shadowOf(view).pushEntryToHistory(url);
        }
        assertEquals("nothing failed", -1, view.stepBack());
        new LingXiaWebViewClient(view).onReceivedError(view, -2, "no host", "https://dead.test/");
        view.goBack();
        assertEquals(0, view.copyBackForwardList().getCurrentIndex());
        view.goBack();
        assertEquals("nothing before", 0, view.copyBackForwardList().getCurrentIndex());
    }

    @Test
    public void a_question_goes_when_its_float_is_hidden() {
        ActivityController<Activity> controller = Robolectric.buildActivity(Activity.class).setup();
        FrameLayout surface = new FrameLayout(controller.get());
        TestWebView view = new TestWebView(false);
        surface.addView(view);
        controller.get().setContentView(surface);
        Shadows.shadowOf(Looper.getMainLooper()).idle();
        List<Boolean> answers = new ArrayList<>();
        view.jsDialogs.permission("https://a.test/", R.string.lx_browser_ask_camera,
                (yes, byPerson) -> answers.add(byPerson));
        assertTrue(answers.isEmpty());
        surface.setVisibility(View.GONE);
        assertEquals("no answer of the person", Collections.singletonList(false), answers);
        assertFalse(ShadowAlertDialog.getLatestAlertDialog().isShowing());
        controller.pause().stop().destroy();
    }

    private static final class TestWebView extends LingXiaWebView {
        private final boolean blockNavigation;
        boolean forceSkipRustIntercept;
        int navigationChecks;
        int schemeChecks;
        boolean lastSentForm;
        int acts;
        int loadingEnds;

        TestWebView(boolean blockNavigation) {
            super(RuntimeEnvironment.getApplication());
            this.blockNavigation = blockNavigation;
        }

        @Override
        public boolean shouldSkipRustIntercept(String url) {
            return forceSkipRustIntercept;
        }

        @Override
        void reportPersonActed(boolean byEngine) {
            acts++;
        }

        @Override
        boolean checkNavigationPolicy(
                String url, boolean hasUserGesture, boolean isMainFrame, boolean sendsForm) {
            navigationChecks++;
            lastSentForm = sendsForm;
            return blockNavigation;
        }

        @Override
        void onLoadError(
                String appId, String path, long sessionId, long nativeViewId, long loadToken,
                String url, int errorCode, String description) { }

        @Override
        String admitJsDialog(
                String appId, String path, long sessionId, long nativeViewId, String frameUrl) {
            return "a.test";
        }

        @Override
        void onJsDialogClosed(String appId, String path, long sessionId, long nativeViewId) { }

        @Override
        void loadingEnded() {
            loadingEnds++;
        }

        @Override
        WebResourceResponseData interceptSchemeRequest(
                String url, String method, String[] headers, boolean isMainFrame) {
            schemeChecks++;
            return null;
        }
    }
}
