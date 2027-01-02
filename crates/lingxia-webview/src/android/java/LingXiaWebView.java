package com.lingxia.webview;

import android.app.Activity;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.util.Base64;
import android.util.Log;
import android.view.PixelCopy;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.WebChromeClient;
import android.webkit.CookieManager;
import android.webkit.ValueCallback;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import com.lingxia.lxapp.R;
import com.lingxia.lxapp.WebViews;
import java.io.ByteArrayOutputStream;
import androidx.webkit.ProxyConfig;
import androidx.webkit.ProxyController;
import androidx.webkit.Profile;
import androidx.webkit.ScriptHandler;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;
import java.util.Collections;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Executor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONObject;

/**
 * LingXiaWebView provides complete WebView functionality for the LingXia platform.
 * This class contains all WebView logic including callbacks, message handling, and native integration.
 */
public class LingXiaWebView extends WebView {
    private static final String TAG = "LingXiaWebView";
    private static final String MESSAGEPORT_BRIDGE_CLASS = "com.lingxia.webview.AndroidMessagePortBridge";
    // Older Chromium builds expose createWebMessageChannel but its native
    // implementation can SIGSEGV on first call.
    private static final int MIN_CHROMIUM_MAJOR_FOR_MESSAGE_PORT = 60;
    private static final long PROXY_MAIN_THREAD_HOP_TIMEOUT_MS = 5000L;
    private static final long PROXY_CALLBACK_TIMEOUT_MS = 5000L;
    private static final long PROXY_TOTAL_TIMEOUT_MS =
            PROXY_MAIN_THREAD_HOP_TIMEOUT_MS + PROXY_CALLBACK_TIMEOUT_MS + 1000L;
    private static final int NEW_WINDOW_POLICY_CANCEL = 0;
    private static final int NEW_WINDOW_POLICY_LOAD_IN_SELF = 1;
    private static final AtomicLong sProxyRequestRevision = new AtomicLong(0L);
    private static final AtomicLong sFileChooserRequestSeq = new AtomicLong(0L);
    static final int MESSAGE_TRANSPORT_PORT = 1;
    static final int MESSAGE_TRANSPORT_JAVASCRIPT_INTERFACE = 2;

    // MessagePort bridge instance (API 23+ only), accessed via cached reflection
    private Object messagePortBridge;
    private java.lang.reflect.Method createPortMethod;
    private java.lang.reflect.Method sendPortMethod;
    private java.lang.reflect.Method renewPortMethod;
    private java.lang.reflect.Method postMessageMethod;
    private java.lang.reflect.Method cleanupMethod;
    private boolean messagePortCapable;
    // Written on the JavaBridge thread by getPort, read on the UI thread.
    private volatile boolean messagePortRequested;
    private long drawnLoadToken = Long.MIN_VALUE;
    private final PersonActs personActs = new PersonActs(this);
    /** Progress below its end was reported since the host asked for the load. */
    private boolean loadingSeen;
    /** The addresses in the history that failed: Back passes them. */
    private final java.util.Set<String> deadUrls = new java.util.HashSet<>();
    private final AndroidDocumentBridgeState documentBridgeState =
            new AndroidDocumentBridgeState();

    // Read from the JavaBridge thread by the legacy JavascriptInterface path.
    private volatile String appId;
    private volatile String currentPath;
    private volatile long sessionId;
    // Last top-level URL, recorded on the UI thread for off-thread diagnostics.
    private volatile String lastNavigationUrl = "";
    // Assigned by Rust for this concrete native WebView. It is not a page
    // credential and is used only to reject callbacks from a stale instance.
    private final NativeViewIdBinding nativeViewIdBinding = new NativeViewIdBinding();
    private boolean pageLoaded = false;
    private CreateOptions createOptions = CreateOptions.unconfigured();
    /** Null while the view uses the app's store. */
    private OwnStore ownStore;
    private static volatile boolean sHttpProxyEnabled = false;
    private final ConcurrentHashMap<Long, ValueCallback<android.net.Uri[]>> pendingFileChoosers =
            new ConcurrentHashMap<>();
    private static final String EMBED_BRIDGE_NAME = "__LingXiaEmbedBridge";
    private static final int MAX_EMBED_WIRE_CHARS = 1 + 65536;
    /** Makes {@code window.lingxia} from the {@code sendWire} in its scope. */
    private static final String EMBED_INSTALL_SCRIPT =
            "  var p = location.protocol;\n"
            + "  if (p !== 'https:' && p !== 'http:' && p !== 'lx:') return;\n"
            + "  if (Object.prototype.hasOwnProperty.call(window, 'lingxia')) return;\n"
            + "  var enc = typeof TextEncoder === 'function' ? new TextEncoder() : null;\n"
            + "  function utf8Len(s) {\n"
            + "    if (enc) return enc.encode(s).length;\n"
            + "    return unescape(encodeURIComponent(s)).length;\n"
            + "  }\n"
            + "  var api = Object.freeze({\n"
            + "    postMessage: function(data, options) {\n"
            + "      if (options !== undefined && options !== null && typeof options !== 'object') {\n"
            + "        throw new TypeError('window.lingxia.postMessage: options must be an object');\n"
            + "      }\n"
            + "      var queue = !!(options && options.queue === true);\n"
            + "      var raw = JSON.stringify(data);\n"
            + "      if (typeof raw !== 'string') {\n"
            + "        throw new TypeError('window.lingxia.postMessage: data must be JSON-serializable');\n"
            + "      }\n"
            + "      if (utf8Len(raw) > 65536) {\n"
            + "        throw new RangeError('window.lingxia.postMessage: payload exceeds 65536 UTF-8 bytes');\n"
            + "      }\n"
            + "      sendWire((queue ? '1' : '0') + raw);\n"
            + "    }\n"
            + "  });\n"
            + "  try {\n"
            + "    Object.defineProperty(window, 'lingxia', { value: api, configurable: false, enumerable: true, writable: false });\n"
            + "  } catch (_) {}\n";
    private static final String EMBED_BOOTSTRAP_SCRIPT =
            "(function(){\n"
            + "  var b = window.__LingXiaEmbedBridge;\n"
            + "  try { delete window.__LingXiaEmbedBridge; } catch (_) {}\n"
            + "  if (window !== window.top || !b || typeof b.postMessage !== 'function') return;\n"
            + "  var sendWire = b.postMessage.bind(b);\n"
            + EMBED_INSTALL_SCRIPT
            + "})();\n";
    /** Set on a WebView too old for a message listener; read on the network thread too. */
    private volatile KeyedMailbox keyedMailbox;
    private ScriptHandler embedScriptHandler;
    private boolean embedListenerInstalled;
    private WebChromeClient.CustomViewCallback activeCustomViewCallback;
    private View activeCustomView;
    private CustomViewListener customViewListener;
    final JsDialogs jsDialogs = new JsDialogs(this, new JsDialogs.Gate() {
        @Override
        public String admit(String frameUrl) {
            return admitJsDialog(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    frameUrl);
        }

        @Override
        public void closed() {
            onJsDialogClosed(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId());
        }
    });
    private final SitePermissions sitePermissions = new SitePermissions(new SitePermissions.Host() {
        @Override
        public Boolean known(String origin, String question) {
            int answer = siteAnswer(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    origin,
                    question);
            return answer < 0 ? null : answer > 0;
        }

        @Override
        public void keep(String origin, String question, boolean yes) {
            keepSiteAnswer(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    origin,
                    question,
                    yes);
        }

        @Override
        public java.util.Set<String> declared() {
            return WebViews.declaredPermissions(getContext());
        }

        @Override
        public Runnable ask(String origin, String question, SitePermissions.Reply reply) {
            return jsDialogs.permission(origin, siteQuestion(question), reply);
        }

        @Override
        public void system(String[] permissions, ValueCallback<Boolean> granted) {
            if (SitePermissions.isLocation(permissions)) {
                requestLocation(granted);
            } else {
                requestAppPermissions(permissions, granted);
            }
        }
    });
    private final WebGround ground = new WebGround(new WebGround.Page() {
        @Override
        public void evaluate(String script, ValueCallback<String> result) {
            LingXiaWebView.super.evaluateJavascript(script, result);
        }

        @Override
        public void lay(int color) {
            setBackgroundColor(color);
        }
    });
    final RequestedServers requestedServers = new RequestedServers();
    private static volatile WebPermissionDelegate sWebPermissionDelegate;
    private static volatile Runnable sEngineUsedListener;

    public interface CustomViewListener {
        void onShowCustomView(View view);
        void onHideCustomView();
    }

    public interface WebPermissionDelegate {
        void requestPermissions(String[] androidPermissions, ValueCallback<Boolean> callback);
    }

    public static void setWebPermissionDelegate(WebPermissionDelegate delegate) {
        sWebPermissionDelegate = delegate;
    }

    /** {@code listener} runs on the main thread after the engine was used without a page's view. */
    public static void setEngineUsedListener(Runnable listener) {
        sEngineUsedListener = listener;
    }

    private static void engineUsed() {
        Runnable listener = sEngineUsedListener;
        if (listener != null) listener.run();
    }

    public void setCustomViewListener(CustomViewListener listener) {
        this.customViewListener = listener;
        if (listener != null && this.activeCustomView != null) {
            listener.onShowCustomView(this.activeCustomView);
        }
    }

    public static class WebResourceResponseData {
        public final String mimeType;
        public final String encoding;
        public final int statusCode;
        public final String reasonPhrase;
        public final Map<String, String> responseHeaders;
        public final String filePath;
        public final int pipeFd;
        public final byte[] data;
        public final long contentLength;

        public WebResourceResponseData(
                String mimeType,
                String encoding,
                int statusCode,
                String reasonPhrase,
                Map<String, String> responseHeaders,
                String filePath,
                int pipeFd,
                byte[] data,
                long contentLength
        ) {
            this.mimeType = mimeType;
            this.encoding = encoding;
            this.statusCode = statusCode;
            this.reasonPhrase = reasonPhrase;
            this.responseHeaders = responseHeaders;
            this.filePath = filePath;
            this.pipeFd = pipeFd;
            this.data = data;
            this.contentLength = contentLength;
        }
    }

    public static class CreateOptions {
        public String profile;
        public String dataMode;
        public boolean hasNewWindowHandler;
        public boolean hasDownloadHandler;
        public boolean hasFileChooserHandler;
        ProfileRules rules = ProfileRules.NONE;

        /** Placeholder until a token is applied. */
        static CreateOptions unconfigured() {
            CreateOptions options = new CreateOptions();
            options.profile = "";
            options.dataMode = "profile_default";
            return options;
        }

        static CreateOptions fromToken(String optionsToken) {
            if (optionsToken == null || optionsToken.isEmpty()) {
                throw new IllegalArgumentException("create options token is missing");
            }

            JSONObject obj;
            try {
                byte[] decoded = Base64.decode(
                        optionsToken,
                        Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING
                );
                obj = new JSONObject(new String(decoded, java.nio.charset.StandardCharsets.UTF_8));
            } catch (Throwable e) {
                throw new IllegalArgumentException("create options token is not decodable", e);
            }
            CreateOptions options = new CreateOptions();
            // The name is only logged; what the profile permits is in `rules`.
            options.profile = obj.optString("profile", "");
            if (options.profile.isEmpty()) {
                throw new IllegalArgumentException("create options name no security profile");
            }
            options.rules = ProfileRules.fromJson(obj.optJSONObject("rules"));
            String dataMode = obj.optString("data_mode", "profile_default");
            if (!"profile_default".equals(dataMode) && !"ephemeral".equals(dataMode)) {
                throw new IllegalArgumentException("unknown data mode in create options: " + dataMode);
            }
            options.dataMode = dataMode;
            options.hasNewWindowHandler = obj.optBoolean("has_new_window_handler", false);
            options.hasDownloadHandler = obj.optBoolean("has_download_handler", false);
            options.hasFileChooserHandler = obj.optBoolean("has_file_chooser_handler", false);
            return options;
        }
    }

    public LingXiaWebView(Context context) {
        super(context);

        if (context == null) {
            throw new IllegalArgumentException("Context cannot be null");
        }

        this.appId = null;
        this.currentPath = null;
        this.sessionId = 0L;
        this.pageLoaded = false;
        syncTextZoom(getResources().getConfiguration());
    }

    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        syncTextZoom(getResources().getConfiguration());
    }

    @Override protected void onConfigurationChanged(Configuration next) {
        super.onConfigurationChanged(next);
        syncTextZoom(next);
        jsDialogs.refresh(next);
    }

    private void syncTextZoom(Configuration configuration) {
        int zoom = Math.round(configuration.fontScale * 100);
        WebSettings settings = getSettings();
        if (settings != null && zoom > 0 && settings.getTextZoom() != zoom) {
            settings.setTextZoom(zoom);
            if (pageLoaded && allowsNativeComponentBridge()) {
                // A font-only change leaves the viewport the same size. Wake subscribeEnv after layout.
                evaluateJavascript("requestAnimationFrame(()=>window.dispatchEvent(new Event('resize')))", null);
            }
        }
    }

    private static android.content.Context sApplicationContext;

    /**
     * Set the application context for WebView creation.
     * This must be called by the application before creating any WebViews.
     */
    public static void setApplicationContext(android.content.Context context) {
        sApplicationContext = context.getApplicationContext();
        Log.i(TAG, "Application context set for WebView creation");
    }

    /**
     * Request WebView creation for Rust layer
     * Creates WebView asynchronously and answers Rust exactly once, via
     * notifyWebViewReady or notifyWebViewFailed
     */
    public static void requestWebView(final String appId, final String path, final long sessionId, final long requestId, final String optionsToken) {
        // WebView creation must happen on the main thread
        ensureMainThreadStatic(new Runnable() {
            @Override
            public void run() {
                try {
                    if (sApplicationContext == null) {
                        throw new RuntimeException("Application context not set. Call LingXiaWebView.setApplicationContext() first.");
                    }

                    // Decoded before any view exists: a rejected token creates nothing.
                    final CreateOptions createOptions = CreateOptions.fromToken(optionsToken);
                    LingXiaWebView webView;
                    android.content.Context creationContext = creationContextFor(appId);

                    // Try to create com.lingxia.lxapp.WebView (which extends LingXiaWebView)
                    // This allows the SDK to provide a customized WebView subclass
                    try {
                        Class<?> uiWebViewClass = Class.forName("com.lingxia.lxapp.WebView");
                        webView = (LingXiaWebView) uiWebViewClass
                            .getConstructor(android.content.Context.class)
                            .newInstance(creationContext);
                    } catch (Throwable e) {
                        // Fallback to base LingXiaWebView if SDK class not available
                        webView = new LingXiaWebView(creationContext);
                    }

                    final LingXiaWebView createdWebView = webView;
                    createdWebView.applyCreateOptions(createOptions);
                    createdWebView.prepareDataMode(() -> {
                        try {
                            createdWebView.initializeWebView(appId, path, sessionId);
                            notifyWebViewReady(appId, path, sessionId, requestId, createdWebView);
                        } catch (Throwable e) {
                            failWebViewRequest(requestId, e);
                        }
                    });
                } catch (Throwable e) {
                    failWebViewRequest(requestId, e);
                }
            }
        });
    }

    // Rust parks the request until it is answered; an unreported failure
    // would leave the page waiting for its WebView forever.
    private static void failWebViewRequest(long requestId, Throwable error) {
        Log.e(TAG, "Failed to create WebView: " + error.getMessage(), error);
        try {
            notifyWebViewFailed(requestId, String.valueOf(error));
        } catch (Throwable t) {
            Log.e(TAG, "Failed to report WebView creation failure", t);
        }
    }

    /**
     * The application context carries the system uiMode, but WebView derives
     * prefers-color-scheme from its own context configuration; bake in the
     * lxapp's resolved appearance so per-app dark works without an activity
     * theme override reaching this context.
     */
    private static android.content.Context creationContextFor(String appId) {
        android.content.Context base = sApplicationContext;
        try {
            Class<?> lxApp = Class.forName("com.lingxia.lxapp.LxApp");
            Object dark = lxApp.getMethod("appearanceDarkFor", String.class).invoke(null, appId);
            Log.i(TAG, "WebView creation context for " + appId + ": dark=" + dark);
            if (dark instanceof Boolean) {
                // A full snapshot would also pin density, locale and font scale.
                Configuration config = new Configuration();
                config.uiMode = (Boolean) dark ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO;
                base = base.createConfigurationContext(config);
                // Chromium keys prefers-color-scheme off the theme's
                // isLightTheme attribute, not the raw uiMode bit; a DayNight
                // theme resolves that attribute against the night bit above.
                base = new android.view.ContextThemeWrapper(
                    base, androidx.appcompat.R.style.Theme_AppCompat_DayNight);
            }
        } catch (Throwable e) {
            Log.w(TAG, "Falling back to application context for WebView: " + e.getMessage());
        }
        return base;
    }

    private void ensureMainThread(Runnable action) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            action.run();
        } else {
            new Handler(Looper.getMainLooper()).post(action);
        }
    }

    /**
     * Static version of ensureMainThread for static methods
     */
    private static void ensureMainThreadStatic(Runnable action) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            action.run();
        } else {
            new Handler(Looper.getMainLooper()).post(action);
        }
    }

    private ProfileRules rules() {
        return createOptions != null ? createOptions.rules : ProfileRules.NONE;
    }

    boolean reportsNativeConsole() {
        return rules().nativeConsole;
    }

    /** A page the person browses, not one an app shows for its own ends. */
    boolean isBrowser() {
        return rules().browser;
    }

    String loggable(String url) {
        if (url == null) return "?";
        try {
            java.net.URI uri = new java.net.URI(url);
            if (uri.getScheme() == null) return "?";
            String scheme = uri.getScheme().toLowerCase(Locale.ROOT);
            if ((scheme.equals("lx") || scheme.equals("lingxia")) && url.startsWith("//", scheme.length() + 1)) {
                return url.split("[?#]", 2)[0];
            }
            String host = uri.getHost();
            if (host == null || scheme.equals("file") || scheme.equals("data") || scheme.equals("blob")) {
                return scheme + ":";
            }
            return scheme + "://" + host;
        } catch (java.net.URISyntaxException e) {
            return "?";
        }
    }

    /** Takes the page's open dialogs off the screen, each answered as Cancel. */
    void dismissJsDialogs() {
        ensureMainThread(this::closeQuestions);
    }

    /** White lies under the page: the floor of its lxapp no longer shows. */
    protected boolean hasWhiteGround() {
        return ground.isWhite();
    }

    void lookAtGround() {
        if (rules().whiteGround) {
            ground.look();
        }
    }

    /** A question goes with the page that asked, and with the view it was asked over. */
    void closeQuestions() {
        sitePermissions.refuseAll();
        jsDialogs.dismissAll();
    }

    @Override
    protected void onDetachedFromWindow() {
        closeQuestions();
        super.onDetachedFromWindow();
    }

    /** Not for a window that goes to the background: its questions are there when it returns. */
    @Override
    protected void onVisibilityChanged(View changed, int visibility) {
        super.onVisibilityChanged(changed, visibility);
        // The constructor of `View` may already call this.
        if (sitePermissions != null && !isShown()) {
            closeQuestions();
        }
    }

    private static int siteQuestion(String question) {
        switch (question) {
            case SitePermissions.CAMERA: return R.string.lx_browser_ask_camera;
            case SitePermissions.MICROPHONE: return R.string.lx_browser_ask_microphone;
            case SitePermissions.CAMERA_AND_MICROPHONE:
                return R.string.lx_browser_ask_camera_microphone;
            default: return R.string.lx_browser_ask_location;
        }
    }

    /** `host` wants a user name and a password for the page or something on it. */
    void askLogin(android.webkit.HttpAuthHandler handler, String host) {
        String loading = requestedServers.loading();
        String page = loading != null ? loading : getUrl() != null ? getUrl() : "";
        LoginServer server;
        try {
            server = new LoginServer(
                    loginServer(host, page, loading != null, requestedServers.all()));
        } catch (org.json.JSONException e) {
            Log.e(TAG, "Failed to name the server of a login", e);
            handler.cancel();
            return;
        }
        jsDialogs.login(page, server, (accepted, byPerson, texts) -> {
            if (accepted) {
                handler.proceed(texts[0], texts[1]);
            } else {
                handler.cancel();
            }
        });
    }

    /** True when this WebView's profile permits the native-component JS interface. */
    public boolean allowsNativeComponentBridge() {
        return rules().nativeComponentBridge;
    }

    private boolean hasDownloadHandler() {
        return createOptions != null && createOptions.hasDownloadHandler;
    }

    public boolean supportsNewWindows() {
        return createOptions != null &&
                (rules().newWindowsWithoutHandler || createOptions.hasNewWindowHandler);
    }

    public boolean handleNewWindowRequest(String url) {
        if (url == null || url.trim().isEmpty() || !supportsNewWindows()) {
            return false;
        }
        String target = url.trim();
        try {
            int policy = handleNewWindowPolicy(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    target
            );
            if (policy == NEW_WINDOW_POLICY_LOAD_IN_SELF) {
                loadUrl(target);
            }
            return true;
        } catch (Throwable t) {
            Log.e(TAG, "Failed to dispatch new-window request: " + loggable(target));
            return false;
        }
    }

    public boolean shouldSkipRustIntercept(String url) {
        if (!rules().proxy || !sHttpProxyEnabled || url == null) {
            return false;
        }
        String lower = url.toLowerCase(Locale.ROOT);
        if (!lower.startsWith("http://") && !lower.startsWith("https://")) {
            return false;
        }
        String host = android.net.Uri.parse(url).getHost();
        if (host != null) {
            String hostLower = host.toLowerCase(Locale.ROOT);
            if ("lx-local.invalid".equals(hostLower) || hostLower.endsWith(".lx-local.invalid")) {
                return false;
            }
        }
        return true;
    }

    public static String applyHttpProxy(final String host, final int port, final String[] bypassRules) {
        // The native caller waits for effective settings before loading a page.
        // Chromium may deliver that acknowledgement on the UI thread itself.
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return "ERROR:proxy apply requires a background caller";
        }
        final AtomicReference<String> result = new AtomicReference<>(null);
        final CountDownLatch done = new CountDownLatch(1);
        final boolean enable = host != null && !host.trim().isEmpty() && port > 0;
        final long requestRevision;
        synchronized (sProxyRequestRevision) {
            requestRevision = sProxyRequestRevision.incrementAndGet();
        }
        final ValueCallback<String> completion = error -> {
            synchronized (sProxyRequestRevision) {
                if (requestRevision != sProxyRequestRevision.get()) {
                    result.set("ERROR:stale proxy request after callback");
                } else {
                    sHttpProxyEnabled = error == null && enable;
                    result.set(error);
                }
            }
            done.countDown();
        };
        ensureMainThreadStatic(() -> {
            try {
                applyHttpProxyOnMain(host, port, bypassRules, requestRevision, completion);
            } catch (Throwable t) {
                completion.onReceiveValue("ERROR:" + t.getClass().getSimpleName() + ": " + t.getMessage());
            } finally {
                engineUsed();
            }
        });

        try {
            if (done.await(PROXY_TOTAL_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
                return result.get();
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            invalidateProxyRequest(requestRevision);
            return "ERROR:interrupted while waiting proxy apply";
        }
        invalidateProxyRequest(requestRevision);
        return "ERROR:timeout waiting proxy apply callback";
    }

    private static void invalidateProxyRequest(long requestRevision) {
        synchronized (sProxyRequestRevision) {
            if (sProxyRequestRevision.compareAndSet(requestRevision, requestRevision + 1)) {
                sHttpProxyEnabled = false;
            }
        }
    }

    private static void applyHttpProxyOnMain(String host, int port, String[] bypassRules,
            long requestRevision, ValueCallback<String> completion) {
        if (requestRevision != sProxyRequestRevision.get()) {
            completion.onReceiveValue("ERROR:stale proxy request dropped");
            return;
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            completion.onReceiveValue("UNSUPPORTED:android proxy override requires API 23+");
            return;
        }
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            completion.onReceiveValue("UNSUPPORTED:androidx.webkit PROXY_OVERRIDE not available");
            return;
        }
        Executor directExecutor = Runnable::run;
        Runnable listener = () -> completion.onReceiveValue(null);
        if (host != null && !host.trim().isEmpty() && port > 0) {
            ProxyConfig.Builder builder = new ProxyConfig.Builder()
                    .addProxyRule("http://" + host.trim() + ":" + port);
            if (bypassRules != null) {
                for (String rule : bypassRules) {
                    if (rule != null && !rule.trim().isEmpty()) builder.addBypassRule(rule.trim());
                }
            }
            ProxyController.getInstance().setProxyOverride(builder.build(), directExecutor, listener);
        } else {
            ProxyController.getInstance().clearProxyOverride(directExecutor, listener);
        }
        // Return immediately so the UI loop can deliver Chromium's listener.
    }

    public void initializeWebView(String appId, String path, long sessionId) {
        Log.i(TAG, "initializeWebView called, thread: " + Thread.currentThread().getName());
        this.appId = appId;
        this.currentPath = path;
        this.sessionId = sessionId;

        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                try {
                    initializeWebViewInternal();
                    Log.i(TAG, "WebView initialized successfully on main thread");
                } catch (Exception e) {
                    Log.e(TAG, "Failed to initialize WebView on main thread", e);
                }
            }
        });
    }

    void applyCreateOptions(CreateOptions options) {
        this.createOptions = options;
        Log.i(
            TAG,
            "Apply create options: profile=" + this.createOptions.profile
                + ", dataMode=" + this.createOptions.dataMode
                + ", siteStorage=" + this.createOptions.rules.siteStorage
                + ", hasNewWindowHandler=" + this.createOptions.hasNewWindowHandler
                + ", hasDownloadHandler=" + this.createOptions.hasDownloadHandler
                + ", hasFileChooserHandler=" + this.createOptions.hasFileChooserHandler
        );
    }

    private void prepareDataMode(Runnable continuation) {
        if ("ephemeral".equals(this.createOptions.dataMode)) {
            this.ownStore = OwnStore.give(this);
        }
        continuation.run();
    }

    private void initializeWebViewInternal() {
        Log.i(TAG, "initializeWebViewInternal on thread: " + Thread.currentThread().getName());

        // On non-standard Android builds (e.g. certain MStar bennet devices),
        // WebView internals may be fragile. Guard each init step so one
        // failure does not prevent the rest from running.
        try {
            applyWebViewSettings();
        } catch (Throwable t) {
            Log.w(TAG, "applyWebViewSettings failed, continuing with defaults", t);
        }

        setVerticalScrollBarEnabled(rules().scrollbars);
        setHorizontalScrollBarEnabled(rules().scrollbars);

        // Without the bridge transport the page gets neither LingXiaProxy nor
        // a message port: no script in it can reach the bridge.
        if (rules().bridgeTransport) {
            try {
                setupJavaScriptInterface();
            } catch (Throwable t) {
                Log.w(TAG, "setupJavaScriptInterface failed, JS bridge may be unavailable", t);
            }

            try {
                maybeInitMessagePortBridge();
            } catch (Throwable t) {
                Log.w(TAG, "maybeInitMessagePortBridge failed", t);
            }
        }

        if (rules().embedMailbox) {
            try {
                setupEmbedMailbox();
            } catch (Throwable t) {
                Log.w(TAG, "setupEmbedMailbox failed", t);
            }
        }

        try {
            setupWebViewClients();
        } catch (Throwable t) {
            Log.w(TAG, "setupWebViewClients failed", t);
        }

        Log.i(TAG, "LingXiaWebView initialized for appId=" + appId + ", path=" + currentPath);
    }

    private void maybeInitMessagePortBridge() {
        // Android 5 (API 21/22) does not have WebMessagePort, must not load those classes.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            clearMessagePortReflection();
            return;
        }
        // createWebMessageChannel can SIGSEGV on old Chromium builds — a native
        // crash Java try/catch cannot rescue. Probe capability before touching it.
        if (!isMessagePortSafe()) {
            clearMessagePortReflection();
            Log.i(TAG, "MessagePort bridge disabled on this WebView build");
            return;
        }
        try {
            Class<?> bridgeClz = Class.forName(MESSAGEPORT_BRIDGE_CLASS);
            createPortMethod = bridgeClz.getMethod(
                    "create", LingXiaWebView.class, long.class, long.class);
            sendPortMethod = bridgeClz.getMethod("sendMessagePortToWebView");
            renewPortMethod = bridgeClz.getMethod("renewWebViewPort");
            postMessageMethod = bridgeClz.getMethod("postMessageToWebView", String.class);
            cleanupMethod = bridgeClz.getMethod("cleanup");
            messagePortCapable = true;
            Log.i(TAG, "MessagePort bridge enabled (API=" + Build.VERSION.SDK_INT + ")");
        } catch (Throwable t) {
            clearMessagePortReflection();
            Log.w(TAG, "MessagePort bridge unavailable", t);
        }
    }

    private void clearMessagePortReflection() {
        cleanupDocumentMessagePort();
        createPortMethod = null;
        sendPortMethod = null;
        renewPortMethod = null;
        postMessageMethod = null;
        cleanupMethod = null;
        messagePortCapable = false;
    }

    // Two gates: androidx feature flag, then a Chromium major-version floor
    // parsed from the UA (catches builds that expose the API but crash on call).
    private boolean isMessagePortSafe() {
        try {
            if (!WebViewFeature.isFeatureSupported(WebViewFeature.CREATE_WEB_MESSAGE_CHANNEL)) {
                return false;
            }
        } catch (Throwable t) {
            return false;
        }
        try {
            WebSettings s = getSettings();
            String ua = s != null ? s.getUserAgentString() : null;
            if (ua != null) {
                java.util.regex.Matcher m =
                        java.util.regex.Pattern.compile("Chrome/(\\d+)").matcher(ua);
                if (m.find()) {
                    int major = Integer.parseInt(m.group(1));
                    if (major < MIN_CHROMIUM_MAJOR_FOR_MESSAGE_PORT) {
                        Log.i(TAG, "MessagePort gated off: Chromium " + major
                                + " < " + MIN_CHROMIUM_MAJOR_FOR_MESSAGE_PORT);
                        return false;
                    }
                }
            }
        } catch (Throwable ignored) {
        }
        return true;
    }

    /**
     * Load URL ensuring main thread execution
     */
    public void loadUrl(final String url) {
        Log.d(TAG, "loadUrl called: " + loggable(url));
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                prepareHostLoad(AndroidDocumentBridgeState.nextLoadToken());
                LingXiaWebView.super.loadUrl(url);
                Log.d(TAG, "URL loaded on main thread: " + loggable(url));
            }
        });
    }

    @Override
    public void reload() {
        ensureMainThread(() -> {
            prepareHostLoad(AndroidDocumentBridgeState.nextLoadToken());
            LingXiaWebView.super.reload();
        });
    }

    @Override
    public void goBack() {
        ensureMainThread(() -> {
            int step = stepBack();
            if (step < 0) {
                loadingSeen = false;
                super.goBackOrForward(step);
            }
        });
    }

    /** How far back the page before lies, an address that failed passed over; 0 without one. */
    public int stepBack() {
        return canGoBack() ? WebViews.stepBack(copyBackForwardList(), deadUrls) : 0;
    }

    void noteDeadUrl(String url) {
        deadUrls.add(url);
    }

    /** The history begins with the document now shown. */
    public void forgetHistory() {
        ensureMainThread(() -> {
            clearHistory();
            deadUrls.clear();
            pushWebViewState();
        });
    }

    /** Chromium reports a load it gave up nowhere but here: its progress reaches the end. */
    void noteProgress(int progress) {
        lookAtGround();
        offerKeyedMailbox(getUrl());
        if (progress < 100) {
            loadingSeen = true;
        } else if (loadingSeen) {
            loadingEnded();
        }
    }

    void loadingEnded() {
        requestedServers.loaded();
        loadingSeen = false;
        onLoadingEnded(
            getAppId() != null ? getAppId() : "",
            getCurrentPath() != null ? getCurrentPath() : "",
            getSessionId(),
            getNativeViewId()
        );
    }

    /** Override the complete user agent, or restore the engine default. */
    public void setUserAgentOverride(final boolean useDefault, final String userAgent) {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                WebSettings settings = getSettings();
                if (settings == null) {
                    Log.w(TAG, "WebView.getSettings() returned null, skipping user-agent override");
                    return;
                }
                settings.setUserAgentString(useDefault ? null : userAgent);
            }
        });
    }

    /**
     * Clears the HTTP cache of the store most web views share, or with {@code siteData} its cookies
     * and web storage. Answers with {@code notifySharedDataCleared}.
     */
    public static void clearSharedData(final boolean siteData, final long requestId) {
        ensureMainThreadStatic(() -> {
            try {
                if (siteData) {
                    SharedStore.clearSiteData(() -> notifySharedDataCleared(requestId, null));
                } else {
                    SharedStore.clearCache(sApplicationContext);
                    notifySharedDataCleared(requestId, null);
                }
            } catch (Throwable error) {
                Log.w(TAG, "Failed to clear the shared website data", error);
                notifySharedDataCleared(requestId, String.valueOf(error));
            } finally {
                engineUsed();
            }
        });
    }

    /**
     * Clear the website data of the profile this WebView uses: HTTP cache,
     * cookies, and DOM/web storage. An ephemeral WebView clears only its own
     * profile; every other WebView shares the default one.
     */
    public void clearBrowsingData() {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                try {
                    clearCache(true);
                    final CookieManager cookies;
                    final WebStorage storage;
                    if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
                        Profile profile = WebViewCompat.getProfile(LingXiaWebView.this);
                        cookies = profile.getCookieManager();
                        storage = profile.getWebStorage();
                    } else {
                        cookies = CookieManager.getInstance();
                        storage = WebStorage.getInstance();
                    }
                    cookies.removeAllCookies(value -> cookies.flush());
                    storage.deleteAllData();
                    Log.i(TAG, "Cleared browsing data for appId=" + appId + ", path=" + currentPath);
                } catch (Throwable t) {
                    Log.e(TAG, "Failed to clear browsing data", t);
                }
            }
        });
    }

    /**
     * Apply standard WebView settings (static version for external use)
     */
    @SuppressWarnings("deprecation")
    public static void applyWebViewSettings(WebSettings settings) {
        applyWebViewSettings(settings, CreateOptions.unconfigured());
    }

    @SuppressWarnings("deprecation")
    public static void applyWebViewSettings(WebSettings settings, CreateOptions options) {
        try {
            // Enable JavaScript
            settings.setJavaScriptEnabled(true);
            boolean supportsNewWindows =
                    options.rules.newWindowsWithoutHandler || options.hasNewWindowHandler;
            settings.setJavaScriptCanOpenWindowsAutomatically(
                    supportsNewWindows && options.rules.scriptedWindows);
            settings.setSupportMultipleWindows(supportsNewWindows);

            // Disable media
            settings.setMediaPlaybackRequiresUserGesture(true);

            // Layout and viewport
            settings.setUseWideViewPort(true);
            settings.setLoadWithOverviewMode(true);

            // By pinch only: the engine's own buttons stay away.
            settings.setSupportZoom(options.rules.browser);
            settings.setBuiltInZoomControls(options.rules.browser);
            settings.setDisplayZoomControls(false);

            // Encoding
            settings.setDefaultTextEncodingName("UTF-8");

            // Caching - minimal caching for security
            settings.setCacheMode(WebSettings.LOAD_NO_CACHE);

            settings.setDatabaseEnabled(options.rules.siteStorage);
            settings.setDomStorageEnabled(options.rules.siteStorage);

            // File access is always disabled (not profile-configurable).
            settings.setAllowFileAccess(false);
            settings.setAllowFileAccessFromFileURLs(false);
            settings.setAllowUniversalAccessFromFileURLs(false);
            settings.setAllowContentAccess(false);

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
                // HTTPS-only policy: mixed content is always blocked.
                settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
            }

        } catch (Exception e) {
            Log.e(TAG, "Error applying WebView settings", e);
            throw e;
        }
    }

    /**
     * Instance method wrapper for unified settings
     */
    private void applyWebViewSettings() {
        WebSettings settings = getSettings();
        if (settings == null) {
            Log.w(TAG, "WebView.getSettings() returned null, skipping settings");
            return;
        }
        applyWebViewSettings(settings, this.createOptions);
    }

    private void setupJavaScriptInterface() {
        addJavascriptInterface(new LingXiaProxy(), "LingXiaProxy");
    }

    private void prepareHostLoad(long loadToken) {
        loadingSeen = false;
        messagePortRequested = false;
        cleanupDocumentMessagePort();
        documentBridgeState.prepareHostLoad(loadToken);
    }

    AndroidDocumentBridgeState.Navigation beginTopLevelNavigation(String url) {
        lastNavigationUrl = url != null ? url : "";
        // Chromium can run page JS (and therefore getPort()) before
        // onPageStarted, so a request pending here may belong to the document
        // that is still loading. A strict page keeps it: when the committed
        // document being replaced is one without a bridge (the parked
        // placeholder a re-entered page reloads over), the request can only be
        // the new document's, and dropping it stalls that page until its 5 s
        // port timeout. If the old document asked instead, the new one merely
        // receives a port it adopts or ignores. The browser profile, which
        // never mints a port, drops it.
        if (rules().provenDocumentBinding && documentBridgeState.hasCommittedDocument()) {
            messagePortRequested = false;
        }
        cleanupDocumentMessagePort();
        offerKeyedMailbox(url);
        return documentBridgeState.onPageStarted(AndroidDocumentBridgeState.nextLoadToken(), url);
    }

    long currentNavigationLoadToken() {
        return documentBridgeState.currentLoadToken();
    }

    /** The load of the document now shown; it changes when a top-level navigation starts. */
    public long documentLoadToken() {
        return documentBridgeState.currentLoadToken();
    }

    /**
     * Whether the engine has drawn the document now shown. Until it has, it does not know the
     * page's touch handlers and drops a touch that starts then; the rest of that touch arrives.
     */
    public boolean documentDrawn() {
        return drawnLoadToken == documentBridgeState.currentLoadToken();
    }

    /** A frame of the document loaded as {@code loadToken} was drawn. */
    public void noteDocumentDrawn(long loadToken) {
        if (loadToken == documentBridgeState.currentLoadToken()) {
            drawnLoadToken = loadToken;
        }
    }

    void commitTopLevelDocument() {
        commitNavigation(documentBridgeState.pendingCommit());
    }

    /**
     * Fallback commit from a finished main-frame load. Chromium skips
     * onPageCommitVisible for a covered, zero-size or off-screen WebView (a
     * splash, a preloaded tab); a strict document would then never bind, so
     * getPort stays deferred and the View handshake never completes. The
     * browser profile keeps requiring visible-commit proof. Must run before the
     * finish reaches Rust, which retires the pending commit on finish.
     */
    void commitTopLevelDocumentOnFinish(String url) {
        commitNavigation(documentBridgeState.pendingFinishCommit(url, rules().provenDocumentBinding));
    }

    void recordMainFrameLoadFailure() {
        documentBridgeState.recordMainFrameFailure(documentBridgeState.currentLoadToken());
    }

    private void commitNavigation(AndroidDocumentBridgeState.Navigation pending) {
        if (pending == null) {
            return;
        }
        long generation = onPageCommitVisible(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                pending.loadToken
        );
        if (generation <= 0L
                || !documentBridgeState.bindCommit(pending.loadToken, generation)) {
            Log.w(
                    TAG,
                    "Document commit did not bind generation="
                            + generation
                            + " loadToken="
                            + pending.loadToken
                            + " nativeViewId="
                            + getNativeViewId()
                            + " path="
                            + getCurrentPath());
            revokeDocumentTransport();
            return;
        }
        if (messagePortCapable
                && documentBridgeState.mayInstallPort(
                        pending.loadToken, generation, rules().provenDocumentBinding)) {
            installDocumentMessagePort(pending.loadToken, generation);
        }
    }

    boolean acceptsDocumentPort(long loadToken, long documentGeneration) {
        return documentBridgeState.acceptsPort(loadToken, documentGeneration);
    }

    void handleVisitedHistoryUpdate() {
        pushWebViewState();
    }

    private void installDocumentMessagePort(long loadToken, long documentGeneration) {
        cleanupDocumentMessagePort();
        if (!messagePortCapable || createPortMethod == null) {
            return;
        }
        try {
            messagePortBridge = createPortMethod.invoke(
                    null, this, loadToken, documentGeneration);
            if (messagePortRequested) {
                sendMessagePortToWebView();
            }
        } catch (Throwable t) {
            cleanupDocumentMessagePort();
            Log.w(TAG, "Failed to install document MessagePort", t);
        }
    }

    private void cleanupDocumentMessagePort() {
        if (messagePortBridge != null && cleanupMethod != null) {
            try {
                cleanupMethod.invoke(messagePortBridge);
            } catch (Throwable t) {
                Log.w(TAG, "Failed to cleanup document MessagePort", t);
            }
        }
        messagePortBridge = null;
    }

    private void revokeDocumentTransport() {
        cleanupDocumentMessagePort();
        documentBridgeState.revoke();
    }

    /**
     * A getPort from the page, on the main thread. Before the document binds,
     * the request is remembered and served at binding. Once bound, a strict
     * document that asks again is re-minted a fresh channel for the same
     * document; the browser profile keeps its one-shot port.
     */
    private void handlePortRequest() {
        if (messagePortBridge != null && renewPortMethod != null && !rules().provenDocumentBinding) {
            try {
                renewPortMethod.invoke(messagePortBridge);
            } catch (Throwable t) {
                Log.w(TAG, "Failed to renew message port", t);
            }
            return;
        }
        sendMessagePortToWebView();
    }

    /**
     * Send MessagePort to WebView for bidirectional communication.
     * Called from NativeBridge or LingXiaProxy. Must be called on main thread.
     */
    public void sendMessagePortToWebView() {
        if (messagePortBridge == null || sendPortMethod == null) return;
        try {
            sendPortMethod.invoke(messagePortBridge);
        } catch (Throwable t) {
            Log.w(TAG, "Failed to send message port", t);
        }
    }

    /**
     * Check if MessagePort is available (API 23+ and bridge initialized).
     */
    public boolean hasMessagePort() {
        return messagePortCapable && sendPortMethod != null;
    }

    /** Called by Rust before this WebView is registered under its reusable route tag. */
    public void setNativeViewId(long nativeViewId) {
        nativeViewIdBinding.assign(nativeViewId);
    }

    long getNativeViewId() {
        return nativeViewIdBinding.current();
    }

    String getDiagnosticUrl() {
        // WebView.getUrl() is UI-thread only; JavascriptInterface callbacks arrive
        // on the JavaBridge thread, so they report the last navigation instead.
        if (Looper.myLooper() != Looper.getMainLooper()) {
            return lastNavigationUrl;
        }
        String url = getUrl();
        return url != null ? url : "";
    }

    void rejectOversizedPostMessage() {
        reportWebMessageRejected(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId());
    }

    private class LingXiaProxy {
        @android.webkit.JavascriptInterface
        public boolean supportsMessagePort() {
            return hasMessagePort();
        }

        @android.webkit.JavascriptInterface
        public String getPort(String portType) {
            if (!"LingXiaPort".equals(portType)) {
                return "Unknown port type";
            }
            if (!hasMessagePort()) {
                return "MessagePort unsupported";
            }
            messagePortRequested = true;
            ensureMainThread(LingXiaWebView.this::handlePortRequest);
            return "Message port sent";
        }

        @android.webkit.JavascriptInterface
        public void postMessage(String message) {
            // Android 5 compatible JS->native channel
            try {
                if (!WebMessageSizePolicy.isWithinLimit(message)) {
                    rejectOversizedPostMessage();
                    return;
                }
                handlePostMessage(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    MESSAGE_TRANSPORT_JAVASCRIPT_INTERFACE,
                    0L,
                    0L,
                    getDiagnosticUrl(),
                    message
                );
            } catch (Exception e) {
                Log.e(TAG, "Failed to handle JS message: " + e.getMessage(), e);
            }
        }

        // Routes the result of a Rust-issued `eval_js` back into native land.
        // The wrapper script awaits the user expression, builds a JSON
        // {ok,value|error} envelope, and calls this method with the requestId
        // and token it was given. The token prevents page JS from resolving
        // unrelated pending native eval requests by guessing monotonic ids.
        @android.webkit.JavascriptInterface
        public void resolveEval(String requestIdStr, String token, String resultJson) {
            try {
                long requestId = Long.parseLong(requestIdStr);
                onEvaluateJavascriptResult(requestId, token, resultJson, "");
            } catch (NumberFormatException e) {
                Log.w(TAG, "resolveEval invalid requestId: " + requestIdStr);
            } catch (Exception e) {
                Log.w(TAG, "resolveEval forwarding failed", e);
            }
        }
    }

    /**
     * Evaluates a script in a page that has no bridge: the result returns
     * through the platform callback, never through anything the page can see.
     * The script must evaluate to a string; a Promise is not awaited.
     */
    void evaluateForResult(final long requestId, final String token, final String script) {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                LingXiaWebView.super.evaluateJavascript(script, value -> {
                    String result = null;
                    try {
                        // The callback hands over the value as JSON text.
                        Object decoded = new org.json.JSONTokener(value).nextValue();
                        if (decoded instanceof String) {
                            result = (String) decoded;
                        }
                    } catch (Throwable ignored) {
                        // Reported below as no result.
                    }
                    if (result != null) {
                        onEvaluateJavascriptResult(requestId, token, result, "");
                    } else {
                        onEvaluateJavascriptResult(
                                requestId, token, "", "JavaScript evaluation produced no result");
                    }
                });
            }
        });
    }

    private void setupWebViewClients() {
        setWebChromeClient(new LingXiaWebChromeClient(this, jsDialogs));
        setWebViewClient(new LingXiaWebViewClient(this));
        setupDownloadSupport();
        Log.i(TAG, "WebView clients setup completed");
    }

    private void setupEmbedMailbox() {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
                || !WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            Log.i(TAG, "No message listener in this WebView: the embed mailbox goes by key");
            KeyedMailbox mailbox = new KeyedMailbox(EMBED_BRIDGE_NAME, EMBED_INSTALL_SCRIPT);
            addJavascriptInterface(new KeyedMailboxObject(mailbox), EMBED_BRIDGE_NAME);
            keyedMailbox = mailbox;
            return;
        }
        java.util.Set<String> allowAll = Collections.singleton("*");
        WebViewCompat.addWebMessageListener(
                this,
                EMBED_BRIDGE_NAME,
                allowAll,
                (view, message, sourceOrigin, isMainFrame, replyProxy) -> {
                    if (!isMainFrame || message == null) {
                        return;
                    }
                    String wire = message.getData();
                    if (wire == null || wire.isEmpty()) {
                        return;
                    }
                    if (wire.length() > MAX_EMBED_WIRE_CHARS) {
                        rejectOversizedPostMessage();
                        return;
                    }
                    String origin = sourceOrigin != null ? sourceOrigin.toString() : "";
                    if (origin.isEmpty() || "null".equalsIgnoreCase(origin)) {
                        String currentUrl = getUrl();
                        if (currentUrl != null && currentUrl.startsWith("lx://")) {
                            origin = currentUrl;
                        }
                    }
                    forwardEmbedMessage(origin, wire);
                }
        );
        embedListenerInstalled = true;
        embedScriptHandler =
                WebViewCompat.addDocumentStartJavaScript(this, EMBED_BOOTSTRAP_SCRIPT, allowAll);
    }

    private void forwardEmbedMessage(String origin, String wire) {
        try {
            onEmbedMessage(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    origin,
                    wire
            );
        } catch (Throwable t) {
            Log.w(TAG, "Failed to forward embed message", t);
        }
    }

    /**
     * A page from the network gets its mailbox once the engine reports its document, which may be
     * after its first scripts, or even after its {@code load}; asking again is harmless.
     */
    void offerKeyedMailbox(String url) {
        KeyedMailbox mailbox = keyedMailbox;
        String script = mailbox != null ? mailbox.script(url) : null;
        if (script != null) {
            evaluateJavascript(script, null);
        }
    }

    /** A document the host serves has its mailbox before its first script. */
    KeyedMailbox.Served withKeyedMailbox(
            String url, WebResourceResponseData response, boolean isMainFrame, java.io.InputStream body)
            throws java.io.IOException {
        KeyedMailbox mailbox = keyedMailbox;
        return mailbox != null && isMainFrame && "text/html".equalsIgnoreCase(response.mimeType)
                ? mailbox.withScript(url, response.encoding, body)
                : new KeyedMailbox.Served(body, 0);
    }

    private class KeyedMailboxObject {
        private final KeyedMailbox mailbox;

        KeyedMailboxObject(KeyedMailbox mailbox) {
            this.mailbox = mailbox;
        }

        @android.webkit.JavascriptInterface
        public void postMessages(String key, String[] wires) {
            String origin = mailbox.originOf(key);
            if (origin == null) {
                return;
            }
            java.util.List<String> messages = KeyedMailbox.heard(wires);
            ensureMainThread(() -> {
                for (String wire : messages) {
                    if (wire.length() > MAX_EMBED_WIRE_CHARS) {
                        rejectOversizedPostMessage();
                    } else {
                        forwardEmbedMessage(origin, wire);
                    }
                }
            });
        }
    }

    private void cleanupEmbedMailbox() {
        if (keyedMailbox != null) {
            keyedMailbox = null;
            removeJavascriptInterface(EMBED_BRIDGE_NAME);
        }
        if (embedScriptHandler != null) {
            try {
                embedScriptHandler.remove();
            } catch (Throwable ignored) {
            }
            embedScriptHandler = null;
        }
        if (embedListenerInstalled) {
            embedListenerInstalled = false;
            try {
                WebViewCompat.removeWebMessageListener(this, EMBED_BRIDGE_NAME);
            } catch (Throwable ignored) {
            }
        }
    }

    boolean supportsEmbedFeatures() {
        return rules().embedMailbox;
    }

    void handleShowCustomView(View view, WebChromeClient.CustomViewCallback callback) {
        if (!supportsEmbedFeatures()) {
            if (callback != null) {
                callback.onCustomViewHidden();
            }
            return;
        }
        activeCustomView = view;
        activeCustomViewCallback = callback;
        if (customViewListener != null && view != null) {
            customViewListener.onShowCustomView(view);
        }
        try {
            onWebFullscreenChanged(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    true
            );
        } catch (Throwable t) {
            Log.w(TAG, "Failed to report fullscreen enter", t);
        }
    }

    void handleHideCustomView() {
        if (activeCustomView == null && activeCustomViewCallback == null) {
            return;
        }
        activeCustomView = null;
        activeCustomViewCallback = null;
        if (customViewListener != null) {
            customViewListener.onHideCustomView();
        }
        try {
            onWebFullscreenChanged(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    false
            );
        } catch (Throwable t) {
            Log.w(TAG, "Failed to report fullscreen exit", t);
        }
    }

    public void exitWebFullscreen() {
        ensureMainThread(() -> {
            WebChromeClient.CustomViewCallback cb = activeCustomViewCallback;
            if (cb != null) {
                try {
                    cb.onCustomViewHidden();
                } catch (Throwable ignored) {
                }
                handleHideCustomView();
            }
        });
    }

    void handleGeolocationPermission(
            final String origin, final android.webkit.GeolocationPermissions.Callback callback) {
        if (callback == null) {
            return;
        }
        if (!supportsEmbedFeatures() || origin == null || origin.isEmpty()) {
            callback.invoke(origin, false, false);
            return;
        }
        boolean allowed = false;
        try {
            allowed = checkWebPermissionPolicy(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    origin,
                    false
            );
        } catch (Throwable t) {
            Log.w(TAG, "Failed to check geolocation policy", t);
        }
        if (!allowed) {
            callback.invoke(origin, false, false);
            return;
        }
        requestLocation(granted -> callback.invoke(origin, Boolean.TRUE.equals(granted), false));
    }

    /** The rough location is enough for a page. */
    private void requestLocation(ValueCallback<Boolean> callback) {
        android.content.Context ctx = sApplicationContext != null ? sApplicationContext : getContext();
        if (androidx.core.content.ContextCompat.checkSelfPermission(
                ctx, android.Manifest.permission.ACCESS_COARSE_LOCATION)
                == android.content.pm.PackageManager.PERMISSION_GRANTED) {
            callback.onReceiveValue(true);
            return;
        }
        String[] perms = new String[] {
                android.Manifest.permission.ACCESS_FINE_LOCATION,
                android.Manifest.permission.ACCESS_COARSE_LOCATION
        };
        requestAppPermissions(perms, granted -> {
            callback.onReceiveValue(Boolean.TRUE.equals(granted)
                    || androidx.core.content.ContextCompat.checkSelfPermission(
                            ctx, android.Manifest.permission.ACCESS_COARSE_LOCATION)
                            == android.content.pm.PackageManager.PERMISSION_GRANTED);
        });
    }

    void handleMediaPermission(final android.webkit.PermissionRequest request) {
        if (request == null) {
            return;
        }
        if (!supportsEmbedFeatures() || request.getOrigin() == null) {
            request.deny();
            return;
        }
        String origin = request.getOrigin().toString();
        boolean allowed = false;
        try {
            allowed = checkWebPermissionPolicy(
                    getAppId() != null ? getAppId() : "",
                    getCurrentPath() != null ? getCurrentPath() : "",
                    getSessionId(),
                    getNativeViewId(),
                    origin,
                    java.util.Arrays.asList(request.getResources())
                            .contains(android.webkit.PermissionRequest.RESOURCE_AUDIO_CAPTURE)
            );
        } catch (Throwable t) {
            Log.w(TAG, "Failed to check media permission policy", t);
        }
        if (!allowed) {
            request.deny();
            return;
        }
        String[] resources = request.getResources();
        if (resources == null || resources.length == 0) {
            request.deny();
            return;
        }
        java.util.List<String> grantResources = new java.util.ArrayList<>();
        java.util.List<String> androidPerms = new java.util.ArrayList<>();
        for (String res : resources) {
            if (android.webkit.PermissionRequest.RESOURCE_VIDEO_CAPTURE.equals(res)) {
                grantResources.add(res);
                androidPerms.add(android.Manifest.permission.CAMERA);
            } else if (android.webkit.PermissionRequest.RESOURCE_AUDIO_CAPTURE.equals(res)) {
                grantResources.add(res);
                androidPerms.add(android.Manifest.permission.RECORD_AUDIO);
            }
        }
        if (grantResources.isEmpty()) {
            request.deny();
            return;
        }
        final String[] grantedArray = grantResources.toArray(new String[0]);
        requestAppPermissions(androidPerms.toArray(new String[0]), granted -> {
            if (Boolean.TRUE.equals(granted)) {
                request.grant(grantedArray);
            } else {
                request.deny();
            }
        });
    }

    /** A site in the browser asks for the camera or the microphone; elsewhere it gets its no. */
    void handleSiteCapture(android.webkit.PermissionRequest request) {
        if (rules().browser) {
            sitePermissions.capture(request);
        } else {
            request.deny();
        }
    }

    void handleSiteLocation(
            String origin, android.webkit.GeolocationPermissions.Callback callback) {
        if (rules().browser) {
            sitePermissions.location(origin, callback);
        } else {
            callback.invoke(origin, false, false);
        }
    }

    void siteCaptureCanceled(android.webkit.PermissionRequest request) {
        sitePermissions.captureCanceled(request);
    }

    void siteLocationCanceled() {
        sitePermissions.locationCanceled();
    }

    private void requestAppPermissions(String[] perms, ValueCallback<Boolean> callback) {
        WebPermissionDelegate delegate = sWebPermissionDelegate;
        if (delegate != null) {
            delegate.requestPermissions(perms, callback);
            return;
        }
        android.content.Context ctx = sApplicationContext != null ? sApplicationContext : getContext();
        for (String perm : perms) {
            if (androidx.core.content.ContextCompat.checkSelfPermission(ctx, perm)
                    != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                callback.onReceiveValue(false);
                return;
            }
        }
        callback.onReceiveValue(true);
    }

    private void setupDownloadSupport() {
        // With a listener set, WebView cancels the load and only reports it.
        if (!rules().downloads && !rules().reportsBlockedDownloads) {
            setDownloadListener(null);
            return;
        }
        setDownloadListener(this::requestDownload);
    }

    /** Hands a file over, with what it takes to fetch it. */
    protected void requestDownload(
            String url,
            String userAgent,
            String contentDisposition,
            String mimeType,
            long contentLength
    ) {
        if (url == null || url.trim().isEmpty()) {
            Log.w(TAG, "Ignored download callback with empty URL");
            return;
        }
        if (!hasDownloadHandler()) {
            Log.i(TAG, "Download suppressed without handler, url=" + loggable(url));
            return;
        }

        // A blocked download is reported by URL; its cookies stay here.
        String cookie = null;
        if (rules().downloads) {
            try {
                cookie = CookieManager.getInstance().getCookie(url);
            } catch (Throwable e) {
                Log.w(TAG, "Failed to read cookie for download URL: " + loggable(url));
            }
        }

        try {
            onDownloadRequested(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                url,
                userAgent != null ? userAgent : "",
                contentDisposition != null ? contentDisposition : "",
                mimeType != null ? mimeType : "",
                contentLength,
                cookie != null ? cookie : ""
            );
        } catch (Throwable t) {
            Log.e(TAG, "Failed to dispatch onDownloadRequested", t);
        }
    }

    public void postMessageToWebView(String message) {
        // WebView APIs and WebMessagePort are safest on the main thread.
        // Bridge calls come from Rust/JS worker threads, so always hop to the UI thread.
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
            // Prefer MessagePort on API 23+; fall back to evaluateJavascript for Android 5.
            if (messagePortBridge != null && postMessageMethod != null) {
                try {
                    Object ok = postMessageMethod.invoke(messagePortBridge, message);
                    if (ok instanceof Boolean && ((Boolean) ok)) {
                        return;
                    }
                } catch (Throwable t) {
                    Log.w(TAG, "MessagePort send failed, fallback to evaluateJavascript", t);
                }
            }
            try {
                final String quoted = JSONObject.quote(message);
                final String script = "(function(){var fn=window.__LingXiaRecvMessage; if(typeof fn==='function'){fn(" + quoted + ");}})();";
                evaluateJavascript(script, null);
            } catch (Exception e) {
                Log.e(TAG, "Failed to post message to WebView: " + e.getMessage(), e);
            }
            }
        });
    }

    /** Queue a document-bound outbound message onto the UI thread. */
    public void scheduleDocumentMessage(final long requestId) {
        ensureMainThread(() -> dispatchDocumentMessage(requestId));
    }

    /** Called back by Rust while both the session and generation gates are held. */
    boolean postDocumentMessageNow(long documentGeneration, String message) {
        if (Looper.myLooper() != Looper.getMainLooper()
                || messagePortBridge == null
                || postMessageMethod == null) {
            return false;
        }
        try {
            Object ok = postMessageMethod.invoke(messagePortBridge, message);
            return ok instanceof Boolean && ((Boolean) ok);
        } catch (Throwable t) {
            Log.w(TAG, "Document-bound MessagePort send failed", t);
            return false;
        }
    }

    public void evaluateJavascript(String script, android.webkit.ValueCallback<String> callback) {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                LingXiaWebView.super.evaluateJavascript(script, callback);
            }
        });
    }

    /**
     * Native-dispatch a touch tap at (x, y) in WebView-local pixels. Emits an
     * ACTION_DOWN followed by ACTION_UP so Chromium's content layer treats it
     * as a real gesture (fires touchstart/touchend → click, focuses inputs,
     * pops the IME). Used by `WebViewInputController::click` on Android in
     * place of synthesized DOM events.
     */
    public void dispatchClickAt(final float x, final float y) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            dispatchClickAtOnMainThread(x, y);
            return;
        }

        final java.util.concurrent.CountDownLatch latch = new java.util.concurrent.CountDownLatch(1);
        final java.util.concurrent.atomic.AtomicReference<Throwable> error =
            new java.util.concurrent.atomic.AtomicReference<>();
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            @Override
            public void run() {
                try {
                    dispatchClickAtOnMainThread(x, y);
                } catch (Throwable t) {
                    error.set(t);
                } finally {
                    latch.countDown();
                }
            }
        });
        try {
            if (!latch.await(2, java.util.concurrent.TimeUnit.SECONDS)) {
                throw new RuntimeException("Timed out dispatching click on main thread");
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new RuntimeException("Interrupted while dispatching click on main thread", e);
        }
        Throwable t = error.get();
        if (t instanceof RuntimeException) {
            throw (RuntimeException) t;
        }
        if (t != null) {
            throw new RuntimeException("Failed to dispatch click on main thread", t);
        }
    }

    @Override
    public boolean onTouchEvent(android.view.MotionEvent event) {
        if (personActs.isTap(event)) {
            reportPersonActed(false);
        }
        return super.onTouchEvent(event);
    }

    @Override
    public boolean dispatchKeyEvent(android.view.KeyEvent event) {
        if (PersonActs.isKey(event)) {
            reportPersonActed(false);
        }
        return super.dispatchKeyEvent(event);
    }

    public void personGoes() {
        onPersonGoes(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId());
    }

    /** {@code byEngine}: only the engine's word for it, as when a screen reader opens a link. */
    void reportPersonActed(boolean byEngine) {
        onPersonActed(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                byEngine);
    }

    private void dispatchClickAtOnMainThread(final float x, final float y) {
        long downTime = android.os.SystemClock.uptimeMillis();
        android.view.MotionEvent down = android.view.MotionEvent.obtain(
            downTime, downTime, android.view.MotionEvent.ACTION_DOWN, x, y, 0);
        try {
            LingXiaWebView.super.dispatchTouchEvent(down);
        } finally {
            down.recycle();
        }
        android.view.MotionEvent up = android.view.MotionEvent.obtain(
            downTime, downTime + 50, android.view.MotionEvent.ACTION_UP, x, y, 0);
        try {
            LingXiaWebView.super.dispatchTouchEvent(up);
        } finally {
            up.recycle();
        }
    }

    /**
     * Scroll page content by a delta in device pixels via a synthesized touch
     * swipe. The lxapp shell renders pages into a WebView sized to content
     * height inside a native scroll parent, so neither DOM `scrollTop` nor
     * `WebView.scrollBy` moves it — only a real gesture routes through the
     * scroll pipeline. To scroll content by (dx, dy) the finger travels by
     * (-dx, -dy). Used by `WebViewInputController::scroll` on Android.
     */
    public void scrollByPixels(final int dx, final int dy) {
        final int w = getWidth();
        final int h = getHeight();
        if (w <= 0 || h <= 0) {
            return;
        }
        // Anchor at the center and keep the whole gesture on-screen: the finger
        // travels by (-dx, -dy), clamped so start and end stay within a safe
        // inset. Large deltas are capped to one gesture (callers repeat).
        final float insetX = w * 0.1f;
        final float insetY = h * 0.15f;
        final float cx = w / 2f;
        final float cy = h / 2f;
        float travelX = -dx;
        float travelY = -dy;
        final float maxX = (w / 2f) - insetX;
        final float maxY = (h / 2f) - insetY;
        if (travelX > maxX) travelX = maxX; else if (travelX < -maxX) travelX = -maxX;
        if (travelY > maxY) travelY = maxY; else if (travelY < -maxY) travelY = -maxY;
        final float startX = cx - travelX / 2f;
        final float startY = cy - travelY / 2f;
        final float endX = cx + travelX / 2f;
        final float endY = cy + travelY / 2f;

        // Dispatch the gesture spaced in REAL time. Firing all MotionEvents in a
        // tight synchronous loop makes Chromium's velocity tracker see the whole
        // travel in ~0ms → a huge fling that overshoots many times. So sleep
        // between events (on a worker; the JNI caller thread is not the main
        // thread) and post each event to the main thread.
        final Runnable swipe = new Runnable() {
            @Override
            public void run() {
                final long downTime = android.os.SystemClock.uptimeMillis();
                postMotion(android.view.MotionEvent.ACTION_DOWN, startX, startY, downTime);
                final int steps = 20;
                for (int i = 1; i <= steps; i++) {
                    sleepQuietly(16);
                    final float t = (float) i / steps;
                    postMotion(android.view.MotionEvent.ACTION_MOVE,
                        startX + (endX - startX) * t, startY + (endY - startY) * t, downTime);
                }
                // Sustained real-time hold at the end so the release velocity is
                // ~zero — this is what actually prevents the fling.
                for (int i = 0; i < 8; i++) {
                    sleepQuietly(20);
                    postMotion(android.view.MotionEvent.ACTION_MOVE, endX, endY, downTime);
                }
                sleepQuietly(16);
                postMotion(android.view.MotionEvent.ACTION_UP, endX, endY, downTime);
                // Flush the main queue so the gesture is fully delivered before
                // scrollByPixels returns (scroll_to loops and re-reads position).
                runOnMainSync(new Runnable() { @Override public void run() {} });
            }
        };

        if (Looper.myLooper() == Looper.getMainLooper()) {
            final Thread worker = new Thread(swipe, "lx-swipe");
            worker.start();
            try {
                worker.join(5000);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        } else {
            swipe.run();
        }
    }

    private void postMotion(final int action, final float x, final float y, final long downTime) {
        final long eventTime = android.os.SystemClock.uptimeMillis();
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            @Override
            public void run() {
                android.view.MotionEvent ev =
                    android.view.MotionEvent.obtain(downTime, eventTime, action, x, y, 0);
                try {
                    LingXiaWebView.super.dispatchTouchEvent(ev);
                } finally {
                    ev.recycle();
                }
            }
        });
    }

    private void runOnMainSync(final Runnable r) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            r.run();
            return;
        }
        final java.util.concurrent.CountDownLatch latch = new java.util.concurrent.CountDownLatch(1);
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            @Override
            public void run() {
                try {
                    r.run();
                } finally {
                    latch.countDown();
                }
            }
        });
        try {
            latch.await(2, java.util.concurrent.TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    private void sleepQuietly(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    public boolean openFileChooser(
        final ValueCallback<android.net.Uri[]> filePathCallback,
        final WebChromeClient.FileChooserParams fileChooserParams
    ) {
        if (filePathCallback == null) {
            return false;
        }
        if (createOptions == null || !createOptions.hasFileChooserHandler) {
            filePathCallback.onReceiveValue(null);
            Log.w(TAG, "openFileChooser ignored: no registered file chooser handler");
            return false;
        }

        final long requestId = sFileChooserRequestSeq.incrementAndGet();
        pendingFileChoosers.put(requestId, filePathCallback);
        final String[] acceptTypes = fileChooserParams != null ? fileChooserParams.getAcceptTypes() : new String[0];
        final boolean allowMultiple = fileChooserParams != null
                && fileChooserParams.getMode() == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE;
        final boolean capture = fileChooserParams != null && fileChooserParams.isCaptureEnabled();
        final String sourceUrl = getUrl() != null ? getUrl() : "";

        try {
            onFileChooserRequested(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                requestId,
                sourceUrl,
                acceptTypes != null ? acceptTypes : new String[0],
                allowMultiple,
                false,
                capture
            );
        } catch (Throwable error) {
            Log.e(TAG, "Failed to dispatch onFileChooserRequested", error);
            ValueCallback<android.net.Uri[]> callback = pendingFileChoosers.remove(requestId);
            if (callback != null) {
                callback.onReceiveValue(null);
            }
            return false;
        }
        return true;
    }

    public void completeFileChooserRequest(final long requestId, final String[] selectedPaths) {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                ValueCallback<android.net.Uri[]> callback = pendingFileChoosers.remove(requestId);
                if (callback == null) {
                    return;
                }

                if (selectedPaths == null || selectedPaths.length == 0) {
                    callback.onReceiveValue(null);
                    return;
                }

                android.net.Uri[] uris = new android.net.Uri[selectedPaths.length];
                for (int i = 0; i < selectedPaths.length; i++) {
                    String raw = selectedPaths[i] != null ? selectedPaths[i].trim() : "";
                    uris[i] = raw.isEmpty() ? null : android.net.Uri.parse(raw);
                }
                callback.onReceiveValue(uris);
            }
        });
    }

    /**
     * Load HTML data ensuring main thread execution
     */
    public void loadHtmlData(String data, String baseUrl, String historyUrl) {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                prepareHostLoad(AndroidDocumentBridgeState.nextLoadToken());
                resetViewport();
                loadDataWithBaseURL(baseUrl, data, "text/html", "UTF-8", historyUrl);
            }
        });
    }

    /** An app's page never zooms. In the browser the page's own viewport stands. */
    public void resetViewport() {
        try {
            evaluateJavascript(
                "(function(){" +
                "var head=document.head||document.getElementsByTagName('head')[0];" +
                "if(!head){return;}" +
                "var meta=document.querySelector('meta[name=viewport]');" +
                (isBrowser() ? "if(meta){return;}" : "") +
                "if(!meta){meta=document.createElement('meta');meta.setAttribute('name','viewport');head.appendChild(meta);}" +
                "meta.setAttribute('content','width=device-width, initial-scale=1.0" +
                (isBrowser() ? "" : ", maximum-scale=1.0, user-scalable=no") + "');" +
                "})();",
                null
            );
        } catch (Exception e) {
            Log.w(TAG, "Failed to reset viewport", e);
        }
    }

    @Override
    public void destroy() {
        Log.d(TAG, "Destroying WebView for appId=" + appId + ", path=" + currentPath);

        // Ensure all View operations happen on the main (UI) thread
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                try {
                    closeQuestions();
                    WebViews.endFullScreen(LingXiaWebView.this);
                    setVisibility(View.GONE);
                    stopLoading();
                    setWebViewClient(new WebViewClient());
                    setWebChromeClient(new WebChromeClient());
                    cleanupEmbedMailbox();
                    handleHideCustomView();
                    customViewListener = null;
                    revokeDocumentTransport();
                    createPortMethod = null;
                    sendPortMethod = null;
                    renewPortMethod = null;
                    postMessageMethod = null;
                    cleanupMethod = null;
                    messagePortCapable = false;

                    try {
                        clearHistory();
                        // The cache is that of the whole store, the browser's for one.
                        if (ownStore != null) {
                            clearCache(true);
                        }
                        clearFormData();
                    } catch (Exception e) {
                        Log.w(TAG, "Error clearing WebView data: " + e.getMessage());
                    }

                    try {
                        ViewGroup parent = (ViewGroup) getParent();
                        if (parent != null) {
                            parent.removeView(LingXiaWebView.this);
                        }
                    } catch (Exception e) {
                        Log.w(TAG, "Error removing WebView from parent: " + e.getMessage());
                    }

                    for (ValueCallback<android.net.Uri[]> callback : pendingFileChoosers.values()) {
                        if (callback != null) {
                            callback.onReceiveValue(null);
                        }
                    }
                    pendingFileChoosers.clear();
                    LingXiaWebView.super.destroy();
                    if (ownStore != null) {
                        ownStore.delete();
                        ownStore = null;
                    }
                    Log.d(TAG, "WebView destroyed successfully");
                } catch (Exception e) {
                    Log.e(TAG, "Critical error during WebView destruction", e);
                }
            }
        });
    }

    public String getAppId() {
        return appId;
    }

    public String getCurrentPath() {
        return currentPath;
    }

    public long getSessionId() {
        return sessionId;
    }

    /** The tag the runtime knows this WebView by: appId:path[#session]. */
    public String getWebTag() {
        String tag = appId + ":" + currentPath;
        return sessionId > 0L ? tag + "#" + sessionId : tag;
    }

    public boolean isPageLoaded() {
        return pageLoaded;
    }

    public void setPageLoaded(boolean loaded) {
        this.pageLoaded = loaded;
    }

    void handleRendererProcessGone() {
        closeQuestions();
        WebViews.endFullScreen(this);
        revokeDocumentTransport();
        onRendererProcessGone(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId()
        );
    }

    /**
     * Sample this WebView's observable state (URL, title, back/forward
     * availability) and push it into the Rust delegate. Called from the
     * client callbacks so the platform adapter — not host UI — is the source
     * of truth for Rust-visible WebView state.
     */
    void pushWebViewState() {
        onWebViewStateChanged(
            getAppId() != null ? getAppId() : "",
            getCurrentPath() != null ? getCurrentPath() : "",
            getSessionId(),
            getNativeViewId(),
            getUrl() != null ? getUrl() : "",
            getTitle() != null ? getTitle() : "",
            canGoBack(),
            canGoForward()
        );
    }

    /** Encode the received favicon as PNG and push it into the Rust delegate. */
    void pushFavicon(android.graphics.Bitmap icon) {
        if (icon == null) {
            return;
        }
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        if (icon.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)) {
            onFaviconChanged(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                out.toByteArray()
            );
        }
    }

    native void onConsoleMessage(String appId, String path, long sessionId, long nativeViewId, int level, String message);
    native void onPageStarted(String appId, String path, long sessionId, long nativeViewId, long loadToken, String url);
    native void onPageFinished(String appId, String path, long sessionId, long nativeViewId, long loadToken, String url);
    native long onPageCommitVisible(String appId, String path, long sessionId, long nativeViewId, long loadToken);
    native void onRendererProcessGone(String appId, String path, long sessionId, long nativeViewId);
    native void onWebViewStateChanged(String appId, String path, long sessionId, long nativeViewId, String url, String title, boolean canGoBack, boolean canGoForward);
    native void onFaviconChanged(String appId, String path, long sessionId, long nativeViewId, byte[] pngBytes);
    native void onLoadError(String appId, String path, long sessionId, long nativeViewId, long loadToken, String url, int errorCode, String description);
    native void onPersonActed(String appId, String path, long sessionId, long nativeViewId, boolean byEngine);
    native void onPersonGoes(String appId, String path, long sessionId, long nativeViewId);
    native void onLoadingEnded(String appId, String path, long sessionId, long nativeViewId);
    boolean checkNavigationPolicy(
            String url, boolean hasUserGesture, boolean isMainFrame, boolean sendsForm) {
        return handleNavigationPolicy(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                url,
                hasUserGesture,
                isMainFrame,
                sendsForm
        );
    }

    WebResourceResponseData interceptSchemeRequest(
            String url,
            String method,
            String[] headerKeysAndValues,
            boolean isMainFrame
    ) {
        return handleRequest(
                getAppId() != null ? getAppId() : "",
                getCurrentPath() != null ? getCurrentPath() : "",
                getSessionId(),
                getNativeViewId(),
                url,
                method,
                headerKeysAndValues,
                isMainFrame
        );
    }

    native WebResourceResponseData handleRequest(String appId, String path, long sessionId, long nativeViewId, String url, String method, String[] headerKeysAndValues, boolean isMainFrame);
    native boolean handleNavigationPolicy(
        String appId,
        String path,
        long sessionId,
        long nativeViewId,
        String url,
        boolean hasUserGesture,
        boolean isMainFrame,
        boolean sendsForm
    );
    native int handleNewWindowPolicy(String appId, String path, long sessionId, long nativeViewId, String url);
    native String admitJsDialog(String appId, String path, long sessionId, long nativeViewId, String frameUrl);
    /** -1: nothing holds, 0: no, 1: yes. */
    native int siteAnswer(String appId, String path, long sessionId, long nativeViewId, String origin, String question);
    native void keepSiteAnswer(String appId, String path, long sessionId, long nativeViewId, String origin, String question, boolean yes);
    /** The JSON of a {@link LoginServer}; `loading` when `page` is an address on its way. */
    native static String loginServer(String host, String page, boolean loading, String[] servers);
    native void onJsDialogClosed(String appId, String path, long sessionId, long nativeViewId);
    native void onEmbedMessage(String appId, String path, long sessionId, long nativeViewId, String origin, String wire);
    native void onWebFullscreenChanged(String appId, String path, long sessionId, long nativeViewId, boolean fullscreen);
    native boolean checkWebPermissionPolicy(String appId, String path, long sessionId, long nativeViewId, String origin, boolean microphone);
    native void onFileChooserRequested(
        String appId,
        String path,
        long sessionId,
        long nativeViewId,
        long requestId,
        String sourceUrl,
        String[] acceptTypes,
        boolean allowMultiple,
        boolean allowDirectories,
        boolean capture
    );
    native void onDownloadRequested(
        String appId,
        String path,
        long sessionId,
        long nativeViewId,
        String url,
        String userAgent,
        String contentDisposition,
        String mimeType,
        long contentLength,
        String cookie
    );
    native void onEvaluateJavascriptResult(long requestId, String token, String value, String error);
    native void onScreenshotResult(long requestId, byte[] pngBytes, String error);

    private static volatile Handler sScreenshotBgHandler;

    private static Handler getScreenshotBgHandler() {
        Handler existing = sScreenshotBgHandler;
        if (existing != null) {
            return existing;
        }
        synchronized (LingXiaWebView.class) {
            if (sScreenshotBgHandler == null) {
                HandlerThread thread = new HandlerThread("LingXia.WebViewShot");
                thread.setDaemon(true);
                thread.start();
                sScreenshotBgHandler = new Handler(thread.getLooper());
            }
            return sScreenshotBgHandler;
        }
    }

    /**
     * Capture the WebView's visible content into a PNG byte[].
     * Result is delivered asynchronously via {@link #onScreenshotResult}.
     * Implementation: PixelCopy from the containing window on API 26+ (callback and PNG
     * compression run on a background HandlerThread so the UI thread is never blocked),
     * with draw(Canvas) as a fallback.
     * Caller (Rust side) is expected to hold the requestId in a pending map.
     */
    public void captureScreenshot(final long requestId) {
        ensureMainThread(new Runnable() {
            @Override
            public void run() {
                try {
                    int width = getWidth();
                    int height = getHeight();
                    if (width <= 0 || height <= 0) {
                        onScreenshotResult(requestId, new byte[0],
                            "WebView has zero size; cannot capture");
                        return;
                    }

                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        Activity activity = findActivity(getContext());
                        if (activity != null && activity.getWindow() != null) {
                            Bitmap bitmap = Bitmap.createBitmap(
                                width, height, Bitmap.Config.ARGB_8888);
                            int[] location = new int[2];
                            getLocationInWindow(location);
                            Rect srcRect = new Rect(
                                location[0],
                                location[1],
                                location[0] + width,
                                location[1] + height
                            );
                            try {
                                PixelCopy.request(
                                    activity.getWindow(),
                                    srcRect,
                                    bitmap,
                                    new PixelCopy.OnPixelCopyFinishedListener() {
                                        @Override
                                        public void onPixelCopyFinished(int result) {
                                            if (result == PixelCopy.SUCCESS) {
                                                deliverScreenshotBitmap(requestId, bitmap);
                                            } else {
                                                bitmap.recycle();
                                                Log.w(TAG, "PixelCopy screenshot failed: result=" + result);
                                                ensureMainThread(new Runnable() {
                                                    @Override
                                                    public void run() {
                                                        captureScreenshotByDraw(requestId, width, height);
                                                    }
                                                });
                                            }
                                        }
                                    },
                                    getScreenshotBgHandler()
                                );
                                return;
                            } catch (Throwable pixelCopyError) {
                                bitmap.recycle();
                                Log.w(TAG, "PixelCopy screenshot threw; falling back to draw(Canvas)",
                                    pixelCopyError);
                            }
                        }
                    }

                    captureScreenshotByDraw(requestId, width, height);
                } catch (Throwable error) {
                    try {
                        onScreenshotResult(requestId, new byte[0],
                            error.getMessage() != null ? error.getMessage() : error.toString());
                    } catch (Throwable callbackError) {
                        Log.e(TAG, "Failed to forward screenshot error", callbackError);
                    }
                }
            }
        });
    }

    private void captureScreenshotByDraw(final long requestId, int width, int height) {
        try {
            // Re-read current size: when PixelCopy is invoked and its
            // listener fires asynchronously, the WebView may have been
            // resized between request and callback. Trust the live
            // measurement over the stale `width`/`height` captured before
            // the PixelCopy attempt.
            int liveWidth = getWidth();
            int liveHeight = getHeight();
            if (liveWidth <= 0) liveWidth = width;
            if (liveHeight <= 0) liveHeight = height;
            final Bitmap bitmap = Bitmap.createBitmap(liveWidth, liveHeight, Bitmap.Config.ARGB_8888);
            Canvas canvas = new Canvas(bitmap);
            draw(canvas);
            getScreenshotBgHandler().post(new Runnable() {
                @Override
                public void run() {
                    deliverScreenshotBitmap(requestId, bitmap);
                }
            });
        } catch (Throwable error) {
            try {
                onScreenshotResult(requestId, new byte[0],
                    error.getMessage() != null ? error.getMessage() : error.toString());
            } catch (Throwable callbackError) {
                Log.e(TAG, "Failed to forward screenshot fallback error", callbackError);
            }
        }
    }

    private void deliverScreenshotBitmap(final long requestId, Bitmap bitmap) {
        try {
            ByteArrayOutputStream stream = new ByteArrayOutputStream(
                Math.max(64 * 1024, bitmap.getWidth() * bitmap.getHeight() / 4));
            boolean ok = bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream);
            bitmap.recycle();
            if (!ok) {
                onScreenshotResult(requestId, new byte[0],
                    "Bitmap.compress(PNG) returned false");
                return;
            }
            onScreenshotResult(requestId, stream.toByteArray(), "");
        } catch (Throwable error) {
            try {
                if (!bitmap.isRecycled()) {
                    bitmap.recycle();
                }
                onScreenshotResult(requestId, new byte[0],
                    error.getMessage() != null ? error.getMessage() : error.toString());
            } catch (Throwable callbackError) {
                Log.e(TAG, "Failed to forward screenshot error", callbackError);
            }
        }
    }

    private static Activity findActivity(Context context) {
        Context current = context;
        while (current instanceof ContextWrapper) {
            if (current instanceof Activity) {
                return (Activity) current;
            }
            current = ((ContextWrapper) current).getBaseContext();
        }
        return null;
    }
    native int handlePostMessage(
            String appId,
            String path,
            long sessionId,
            long nativeViewId,
            int transport,
            long loadToken,
            long documentGeneration,
            String sourceUrl,
            String message
    );
    native int reportWebMessageRejected(
            String appId,
            String path,
            long sessionId,
            long nativeViewId
    );
    native boolean dispatchDocumentMessage(long requestId);
    native static void notifyWebViewReady(String appId, String path, long sessionId, long requestId, Object webView);
    native static void notifyWebViewFailed(long requestId, String message);
    native static void notifySharedDataCleared(long requestId, String error);
}
