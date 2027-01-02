package com.lingxia.view;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Rect;
import android.os.Bundle;
import android.util.Log;
import android.view.Choreographer;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.PointerIcon;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.widget.FrameLayout;
import android.widget.TextView;
import com.lingxia.view.generated.GpuFrame;
import com.lingxia.view.generated.GpuInput;
import com.lingxia.view.generated.GpuSemantics;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * GPU page content. Construct and control on the UI thread. The shared Rust host owns the View
 * worker, frame sequencing, input, image, bridge and recovery policy; this class converts Android
 * events into host calls and performs the typed effects the host sends through {@link GpuPlatform}.
 */
public final class GpuView extends FrameLayout implements SurfaceHolder.Callback2 {
    /** Standalone hosts call this after loading the library; the SDK initializes it automatically. */
    public static native void initializeNative();

    static native long nativeHostCreate(GpuPlatform platform, String worker, boolean logic, long imageOwner);
    static native void nativeHostRelease(long host);
    static native void nativeRunTask(long task);
    static native void nativeCopied(long done, boolean written);
    static native void nativeLoad(long host, String source);
    static native void nativeReload(long host);
    static native void nativePark(long host);
    static native void nativeSetVisible(long host, boolean visible);
    static native void nativeSetSeeThrough(long host);
    static native void nativeReveal(long host, boolean surfaceHoldsFrame);
    static native void nativeCover(long host);
    static native void nativeTransition(long host, int kind, float x);
    static native long nativeChromeSnapshot(long host, int edge, java.nio.ByteBuffer rows, int width, int height, float x, float y, float w, float h);
    static native void nativeDeclineChromeSnapshot(long host);
    static native void nativeSwapModule(long host, String source);
    static native boolean nativeTextMenuAction(long host, int action);
    static native void nativeTextMenuDismissed(long host);
    static native void nativeTextHandleDrag(long host, boolean active);
    static native void nativeWindowVisible(long host, boolean visible);
    static native void nativeSurfaceChanged(long host);
    static native void nativeTimeChanged(long host);
    static native void nativeEnvironmentChanged(long host);
    /** What {@link #measureFacts} reads moved: the next frame samples it again. */
    static native void nativeEnvironmentStale(long host);
    static native void nativeSurfaceLost(long host);
    static native void nativeRequestFrame(long host);
    static native void nativeRedraw(long host);
    static native void nativeRedrawBehind(long host);
    static native boolean nativeFrameCurrent(long host);
    static native long nativePresenter(long host);
    static native boolean nativeCloseRequest(long host);
    static native void nativeVsync(long host);
    /** A display frame shown {@code presentInUs} from now; refreshes every {@code intervalUs}. */
    static native void nativeVsyncAt(long host, long presentInUs, long intervalUs);
    /** The input event delivered next happened {@code ageUs} ago. */
    static native void nativeInputAge(long host, long ageUs);
    static native void nativeRetry(long host);
    static native void nativeConnect(long host, long connection);
    static native void nativeRequestLeave(long host, long connection, String reason);
    static native long nativeConnection(long host);
    static native boolean nativeInputBlocked(long host);
    static native void nativeWindowFocus(long host, boolean focused);
    static native boolean nativeBridgeReady(long host);
    /** A platform-detected failure; the host classifies it and shows recovery. */
    static native void nativeFail(long host, String error);
    static native void nativeUpdateEnvironment(long host, String update);
    /** {@code kind}: 0 touch, 1 pen, 2 mouse; {@code pressure} negative when none; {@code modifiers}: 1 shift, 2 alt, 4 meta, 8 ctrl. */
    /** {@code ageUs}: how long ago the sample was taken, or -1 when unknown. */
    static native boolean nativePointer(long host, int phase, int id, int kind, boolean middle, float x, float y, float pressure, int modifiers,
        float slop, float vx, float vy, float minFling, long ageUs);
    /**
     * Mouse notches, or with {@code precise} a touchpad scroll in pixels; positive {@code dy} scrolls
     * toward the top, positive {@code dx} toward the left. {@code phase}: 0 notch, 1 began, 2 changed, 3 ended.
     */
    static native boolean nativeWheel(long host, float x, float y, float dx, float dy, boolean precise, int phase, int modifiers);
    /** A touchpad pinch at a point; {@code scale} is the factor since the previous event, phases as for the wheel. */
    static native boolean nativeMagnify(long host, float x, float y, float scale, int phase);
    static native void nativeLongPress(long host);
    static native boolean nativeKey(long host, int key, boolean shift, boolean repeat);
    static native boolean nativeHeldSpace(long host, int phase, boolean repeat, int modifiers);
    static native boolean nativeEditorKey(long host, int key, boolean repeat);
    /** The `move` edits of caret key {@code key}, a {@link GpuInputConnection} `CARET_*`, as a JSON array. */
    static native String nativeCaretMoves(int key, boolean shift, boolean ctrl);
    static native void nativeCancel(long host);
    static native void nativeFocusEntered(long host, boolean backward);
    static native void nativeFocusLeft(long host);
    static native boolean nativeExplore(long host, boolean active, float x, float y);
    static native void nativeHover(long host, boolean inside, float x, float y);
    /** A file drag at a surface-pixel point, or gone: true when an `onDrop` element there takes a drop. */
    static native boolean nativeFileDrag(long host, boolean inside, float x, float y);
    /** Files dropped at a surface-pixel point; {@code drop} is a `FileDrop` of {@link #nativeImportFile} copies. */
    static native boolean nativeFileDrop(long host, float x, float y, String drop);
    /**
     * Any thread: copies the file open as {@code fd}, which the call takes and closes, into the
     * temp storage of the page {@code owner} names; a `HostFile`'s JSON, empty when it could not.
     */
    static native String nativeImportFile(long owner, int fd, String name, String mime);
    static native boolean nativeAccessibility(long host, int id, int action, double number, String argument);
    static native boolean nativeScrollBy(long host, String region, float delta);
    static native boolean nativeCanScrollVertically(long host, int direction);
    static native String nativeWebViewAt(long host, float x, float y);
    private static native void nativeWebViewPicture(long host, String webId, java.nio.ByteBuffer rows, int width, int height, int stride);
    static native String nativeSemanticRoots(long host);
    static native String nativeSemanticNode(long host, int id);
    static native String nativeFrame(long host);
    static native String nativeAutomate(long host, String request);
    static native void nativeMoveTextSelection(long host, String identity, int which, float x, float y);
    static native void nativeSetTextSelection(long host, String identity, int start, int end);
    static native void nativeCopyTextSelection(long host, long callback);
    static native void nativeClearTextSelection(long host);
    static native void nativeInput(long host, String request, long callback);
    static native void nativeCaret(long host, boolean eligible, boolean connected, String text, int anchor, int focus, int start, int end);
    // Chrome geometry over a snapshot node's JSON; the policy lives in the shared core.
    static native boolean nativeChromeContains(String node, float x, float y, boolean ownRadius);
    static native float[] nativeHandleEndpoint(String node, int which);
    static native float[] nativeHandleHit(String node, float x, float y, boolean collapsed);
    static native float[] nativeHandleDrag(String node, float x, float y);
    /** Where the GPU crash sentinel keeps its record; the first call in a process wins. */
    static native void nativeGpuSentinel(String directory);
    static native void nativeGpuActive(boolean active);
    /** Pages draw through the GPU when it is built in; without Vulkan their attach fails and they draw on the CPU. */
    static native boolean nativeGpuEnabled();
    private static Boolean gpuEnabled;
    private static boolean gpuEnabled() {
        if (gpuEnabled == null) gpuEnabled = nativeGpuEnabled();
        return gpuEnabled;
    }
    /** Pages draw on the CPU: a web view reaches the page as pictures, not a GPU texture. */
    boolean drawsOnCpu() { return gpuUnavailable || !gpuEnabled(); }
    private static native void nativeAttach(long host, android.view.Surface surface, int width, int height);

    public interface PullToRefresh { boolean onTouch(MotionEvent event); }
    private PullToRefresh pullToRefresh;
    public void setPullToRefresh(PullToRefresh callback) { pullToRefresh = callback; }
    public void clearPullToRefresh(PullToRefresh callback) { if (pullToRefresh == callback) pullToRefresh = null; }
    @Override public boolean canScrollVertically(int direction) {
        return !destroyed && nativeCanScrollVertically(host, direction);
    }
    public interface Listener {
        void onLoaded();
        /** A frame reached the screen; read it through the view when needed. */
        void onFrame();
        void onError(Throwable error);
        default boolean onRestart(long generation) { return false; }
        /** The host chrome this page asks for changed; it arrives before the frame it colours. */
        default void onChrome(Chrome chrome) { }
        /** A top-layer dialog opened or closed; the host lifts the page above its bars meanwhile. */
        default void onTopLayer(boolean modal) { }
        /** A player went full screen or left it; the host hides its bars meanwhile. */
        default void onVideoFullscreen(boolean on) { }
        /** A frame on screen draws the bar snapshots up to {@code generation}; 0 when none. */
        default void onChromeSnapshot(long generation) { }
        /** Whether the recovery panel offers Back: the user's back path leaves this page. */
        default boolean canGoBack() { return false; }
        /** The recovery panel's Back; false when the page could not leave. */
        default boolean onBack() { return false; }
    }

    /** Host chrome colours (ARGB) the core resolves from this page's palette. */
    public static final class Chrome {
        public final int canvas, bar, barLine, content, contentMuted, accent;
        /** The colours behind the system bars are dark, so their glyphs go light. */
        public final boolean dark;
        Chrome(int canvas, int bar, int barLine, int content, int contentMuted, int accent, boolean dark) {
            this.canvas = canvas; this.bar = bar; this.barLine = barLine; this.content = content;
            this.contentMuted = contentMuted; this.accent = accent; this.dark = dark;
        }
    }
    private Chrome chrome;
    /** The chrome this page last asked for, or null before its first frame. */
    public Chrome getChrome() { return chrome; }

    private final android.os.Handler main = new android.os.Handler(android.os.Looper.getMainLooper());

    private void onMain(Runnable work) {
        if (android.os.Looper.myLooper() == android.os.Looper.getMainLooper()) work.run(); else postAsync(work, 0);
    }
    /** Asynchronous, so a pending traversal's sync barrier never holds a worker result for a vsync. */
    private void postAsync(Runnable work, long delayMillis) {
        android.os.Message message = android.os.Message.obtain(main, work);
        if (android.os.Build.VERSION.SDK_INT >= 22) message.setAsynchronous(true);
        main.sendMessageDelayed(message, delayMillis);
    }
    private final GpuRecovery recovery = new GpuRecovery(this);
    /** Tags the recovery panel, so host automation reads it although it never reads page content. */
    public static final String RECOVERY_TAG = "lingxia.gpu.recovery";
    // Zero after disposal.
    private long host;
    private static final java.util.Set<GpuView> LIVE = java.util.Collections.newSetFromMap(new java.util.WeakHashMap<>());

    public static final int TRANSITION_PUSH = 0, TRANSITION_POP = 1, TRANSITION_FRAME = 2, TRANSITION_END = 3;
    /** The host's push or pop slide of this page: start, each displayed frame at {@code x} px, end. */
    public void transition(int kind, float x) {
        if (host != 0 && !destroyed) { factsStale(); nativeTransition(host, kind, x); }
    }

    public static final int EDGE_TOP = 0, EDGE_BOTTOM = 1;
    /**
     * While the top layer is open, draw {@code bar} under it at {@code x, y} (surface pixels) on
     * {@code edge}. Returns the generation {@link Listener#onChromeSnapshot} reports once a frame
     * shows it, or 0 when the page took none.
     */
    public long chromeSnapshot(int edge, Bitmap bar, float x, float y) {
        if (host == 0 || destroyed || bar.getConfig() != Bitmap.Config.ARGB_8888) return 0;
        // ARGB_8888 is premultiplied RGBA bytes in memory, top row first.
        java.nio.ByteBuffer rows = java.nio.ByteBuffer.allocateDirect(bar.getByteCount());
        bar.copyPixelsToBuffer(rows);
        return nativeChromeSnapshot(host, edge, rows, bar.getWidth(), bar.getHeight(), x, y, bar.getWidth(), bar.getHeight());
    }
    /** The host shows its bars again before the top layer closed. */
    public void declineChromeSnapshot() {
        if (host != 0 && !destroyed) nativeDeclineChromeSnapshot(host);
    }

    /** Back as a close request for this page alone. */
    public boolean closeRequest() { return host != 0 && !destroyed && nativeCloseRequest(host); }

    /**
     * Back as a close request: the shown page's topmost dialog or light-dismiss popover closes,
     * and the back is consumed. False when no page of {@code activity} holds one.
     */
    public static boolean closeRequest(android.app.Activity activity) {
        for (GpuView view : new java.util.ArrayList<>(LIVE)) {
            // Pages are created on the application context: match the window they are shown in.
            if (view.host != 0 && !view.destroyed && view.isShown()
                && view.getRootView() == activity.getWindow().getDecorView()
                && nativeCloseRequest(view.host)) return true;
        }
        return false;
    }
    private final Listener listener;
    private final UiSurface surface;
    /** Null without the `lingxia-webview` module: `<webview>` is then unsupported. */
    private final GpuWebLayer webviews;
    private boolean webviewsUnsupportedLogged;
    /** CPU pages' video players, under the page surface. */
    private final GpuVideoLayer videoLayer;
    /** A CPU page placed a video layer: its frames carry alpha, cleared where a picture shows. */
    private volatile boolean videoLayered;
    public interface WebViewResolver { View resolve(String webId); }
    public void setWebViewResolver(WebViewResolver resolver) {
        if (webviews != null) webviews.setProvider(resolver == null ? null : resolver::resolve);
    }
    public void syncWebViews(String mountsJson) {
        if (destroyed) return;
        if (webviews != null) {
            webviews.sync(mountsJson, frameScale);
        } else if (!webviewsUnsupportedLogged && mountsJson != null && !mountsJson.isEmpty() && !"[]".equals(mountsJson)) {
            webviewsUnsupportedLogged = true;
            Log.e("LingXia.UI", "<webview> is unsupported: this app was built without WebView support");
        }
    }
    /**
     * Main thread: a CPU page's new picture of web view {@code webId}, premultiplied RGBA rows
     * {@code stride} bytes apart in a direct buffer the native side copies during the call.
     */
    void webViewPicture(String webId, java.nio.ByteBuffer rows, int width, int height, int stride) {
        if (!destroyed) nativeWebViewPicture(host, webId, rows, width, height, stride);
    }
    void onWebViewTextureUpdated() {
        if (!destroyed) nativeRedraw(host);
    }
    /** CPU-route frame target, reused while the size holds; guarded by its lock. */
    private final Object cpuFrameLock = new Object();
    private Bitmap cpuFrame;
    private final GpuIme ime;
    private final View feedback;
    // CPU frames are drawn from a raster thread, which reads these too.
    private volatile boolean active, destroyed, attaching, gpuAttached;
    /** The last attach found no usable GPU: this page draws on the CPU until one succeeds. */
    private boolean gpuUnavailable;
    /** A window overlay's page: its CPU frames clear the surface first. */
    private volatile boolean seeThrough;
    private boolean hasSurfaceFrame;
    // The size of the surface the host last took; -1 once it is lost.
    private int surfaceWidth = -1, surfaceHeight = -1;
    private final String worker;
    private final long imageOwner;
    private long refusedInputLoggedAt = -1000;
    // The presented frame: its generation each frame; its JSON pulled from the core and
    // decoded only when something reads it, at most once per frame.
    private long presentedGeneration = -1;
    private long snapshotGeneration = -1;
    private JSONObject snapshot;
    private boolean selectionShown;
    private JSONObject decodedFor;
    private GpuFrame.FrameSnapshot decoded;
    private GpuFrame.Node[] decodedNodes;
    private static final JSONObject NO_FRAME = new JSONObject();
    private boolean hasFrame() { return presentedGeneration >= 0; }
    private JSONObject snapshot() {
        if (!hasFrame() || destroyed) return null;
        if (snapshotGeneration != presentedGeneration) {
            String encoded = nativeFrame(host);
            try { snapshot = encoded == null ? null : new JSONObject(encoded); }
            catch (org.json.JSONException error) { throw new IllegalStateException("Invalid native frame", error); }
            snapshotGeneration = presentedGeneration;
        }
        return snapshot;
    }
    /** The presented frame as JSON, serialized by the core on first read; null before one. */
    public String presentedFrame() { return destroyed || !hasFrame() ? null : nativeFrame(host); }
    private void forgetFrame() { presentedGeneration = -1; snapshotGeneration = -1; snapshot = null; }
    /** Typed view of the current frame snapshot, decoded once per frame. */
    private GpuFrame.FrameSnapshot frame() {
        JSONObject current = snapshot();
        // The core may have dropped its frame (a reload) before this view heard of it.
        if (current == null) current = NO_FRAME;
        if (decodedFor != current) { decodedFor = current; decoded = new GpuFrame.FrameSnapshot(current); decodedNodes = decoded.nodes(); }
        return decoded;
    }
    private GpuFrame.Node[] frameNodes() { frame(); return decodedNodes; }
    private float frameScale;
    // Bumped when the surface is replaced; a capture only completes against its own surface.
    private long surfaceEpoch;
    /** Everyone waiting for the next presented frame; one waiter never replaces another. */
    private final java.util.ArrayList<androidx.core.util.Consumer<Boolean>> nextPresentation = new java.util.ArrayList<>();
    private final java.util.ArrayList<Runnable> surfaceRedraws = new java.util.ArrayList<>();
    private int unoccludedWidth, unoccludedHeight;
    private final android.graphics.Rect chromeInsets = new android.graphics.Rect();
    /** A tab bar over the page, device px from its top left: x, y, width, height, corner radius. */
    private float[] tabBarShape;
    private boolean tabBarSolid;
    private GpuTextMenu textMenu;
    private GpuSelectionHandles selectionHandles;
    private GpuStaticSelection staticSelection;
    private android.content.res.Configuration hostConfiguration;
    private org.json.JSONArray textScale;
    private float textScalePreference = Float.NaN, textScaleDensity = Float.NaN;
    private final java.util.HashMap<Long, androidx.core.util.Consumer<JSONObject>> inputReplies = new java.util.HashMap<>();
    private long nextInputReply;
    private boolean vsyncRequested;
    private final Choreographer.FrameCallback vsync = time -> {
        vsyncRequested = false;
        if (destroyed) return;
        // Choreographer's time is the vsync that started this frame; the frame shows on the next.
        long interval = refreshIntervalNanos();
        nativeVsyncAt(host, (time + interval - System.nanoTime()) / 1000, interval / 1000);
    };

    private long refreshIntervalNanos() {
        android.view.Display display = getDisplay();
        float rate = display != null ? display.getRefreshRate() : 60f;
        return (long) (1_000_000_000d / Math.max(rate, 1f));
    }

    /** MotionEvent times share System.nanoTime's clock. */
    private static long inputAgeUs(MotionEvent event) {
        long at = android.os.Build.VERSION.SDK_INT >= 34
            ? event.getEventTimeNanos() : event.getEventTime() * 1_000_000L;
        return Math.max(0, (System.nanoTime() - at) / 1000);
    }

    /** {@code worker} names the View worker this page shares with its app session's pages. */
    public GpuView(Context context, String source, String worker, Listener listener) {
        this(context, source, worker, 0, listener, false);
    }
    /**
     * {@code imageOwner} names this page to the host's image loader; 0 loads no images. A null
     * {@code source} leaves loading to the native host, for a module that never crosses JNI.
     */
    public GpuView(Context context, String source, String worker, long imageOwner, Listener listener, boolean logic) {
        super(context);
        this.worker = worker;
        this.imageOwner = imageOwner;
        nativeGpuSentinel(context.getNoBackupFilesDir().getAbsolutePath());
        hostConfiguration = new android.content.res.Configuration(context.getResources().getConfiguration());
        this.listener = listener;
        // SurfaceView overlays can be hidden by its surface hole on physical devices.
        feedback = new View(context);
        feedback.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        com.lingxia.lxapp.WebViewModule webModule = com.lingxia.lxapp.WebViews.module();
        webviews = webModule != null ? webModule.createGpuWebLayer(context, this) : null;
        videoLayer = new GpuVideoLayer(context);
        surface = new UiSurface();
        ime = new GpuIme(surface, new GpuIme.Host() {
            @Override public void editingChanged() {
                if (selectionHandles != null) {
                    selectionHandles.setBounds(0, 0, feedback.getWidth(), feedback.getHeight());
                    selectionHandles.update();
                }
            }
            @Override public void request(JSONObject request, androidx.core.util.Consumer<JSONObject> reply) {
                if (destroyed) return;
                long callback = ++nextInputReply;
                inputReplies.put(callback, reply);
                nativeInput(host, request.toString(), callback);
            }
            @Override public void render(boolean rebuild) {
                if (destroyed) return;
                if (rebuild) nativeRequestFrame(host); else nativeRedraw(host);
            }
            @Override public boolean heldSpace(int phase, boolean repeat, int modifiers) {
                return !destroyed && nativeHeldSpace(host, phase, repeat, modifiers);
            }
            @Override public void editorChanged(String identity) { autofillEntered(identity); }
            @Override public void editorText(String text) { autofillValue(text); }
            @Override public org.json.JSONArray caretMoves(int key, boolean shift, boolean ctrl) {
                try { return new org.json.JSONArray(nativeCaretMoves(key, shift, ctrl)); }
                catch (org.json.JSONException error) { throw new IllegalStateException("Invalid caret edits", error); }
            }
            @Override public JSONObject frame() { return snapshot(); }
            @Override public void importFiles(android.net.Uri[] uris, java.util.function.BiConsumer<JSONObject[], Boolean> done) {
                GpuView.this.importFiles(uris, null, done);
            }
            @Override public void caret(boolean eligible, String text, int anchor, int focus, int start, int end) {
                if (!destroyed) nativeCaret(host, eligible, text != null, text == null ? "" : text, anchor, focus, start, end);
            }
        });
        textMenu = new GpuTextMenu(surface, new GpuTextMenu.Host() {
            public void opening() { ime.endSpace(false); }
            public boolean coreAction(int code) { return !destroyed && nativeTextMenuAction(host, code); }
            public boolean editorAction(int itemId) { return ime.menuAction(itemId); }
            public void dismissed() { if (!destroyed) nativeTextMenuDismissed(host); }
        });
        selectionHandles = new GpuSelectionHandles(ime, new GpuSelectionHandles.Host() {
            public JSONObject frame() { return snapshot(); }
            public float scale() { return frameScale; }
            public boolean busy() { return false; }
            public void dragging(boolean active) { if (!destroyed) nativeTextHandleDrag(host, active); }
        });
        feedback.getOverlay().add(selectionHandles);
        staticSelection = new GpuStaticSelection(surface, new GpuStaticSelection.Host() {
            // Most frames carry no selection; those are not read at all.
            public JSONObject frame() { return selectionShown ? snapshot() : null; }
            public float scale() { return frameScale; }
            public void move(String identity, int which, float x, float y) { if (!destroyed) nativeMoveTextSelection(host, identity, which, x, y); }
            public void dragging(boolean active) { if (!destroyed) nativeTextHandleDrag(host, active); }
        });
        feedback.getOverlay().add(staticSelection);
        host = nativeHostCreate(new Platform(), worker, logic, imageOwner);
        LIVE.add(this);
        ime.setCaretActive(false);
        // CPU frames are 8888 rows (the holder defaults to RGB_565); a later change would
        // recreate the surface. A page that is on the CPU from the start shows no WebView
        // holes, so its frames are opaque and the compositor need not blend its layer;
        // setSeeThrough switches an overlay to TRANSLUCENT before it attaches.
        surface.getHolder().setFormat(gpuEnabled()
            ? android.graphics.PixelFormat.RGBA_8888 : android.graphics.PixelFormat.RGBX_8888);
        // A CPU page's video layers are default-z SurfaceViews: the page stacks over them. Set
        // before attaching, as older systems apply a SurfaceView's z only then.
        if (!gpuEnabled()) surface.setZOrderMediaOverlay(true);
        surface.getHolder().addCallback(this);
        addView(videoLayer, new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        if (webviews != null) addView(webviews.view(), new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        addView(surface, new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        addView(feedback, new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        if (source != null) load(source);
    }

    public void reload() {
        if (destroyed) return;
        prepareInstance();
        nativeReload(host);
    }
    public void reload(String source) {
        if (destroyed) return;
        load(source);
    }
    /** Dev hot-swap: replace the module and keep its state; a core built without `hot-swap` reloads. */
    public void swapModule(String source) {
        if (destroyed) return;
        try { nativeSwapModule(host, source); }
        catch (UnsatisfiedLinkError unsupported) { load(source); }
    }
    private void load(String source) {
        prepareInstance();
        nativeLoad(host, source);
    }
    /** A new module instance: drop chrome and frame state tied to the previous one. */
    private void prepareInstance() {
        forgetFrame();
        inputReplies.clear();
        if ((webviews != null && webviews.view().getParent() != this) || surface.getParent() != this || videoLayer.getParent() != this) {
            removeAllViews();
            addView(videoLayer, new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
            if (webviews != null) addView(webviews.view(), new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
            addView(surface, new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
            addView(feedback, new FrameLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        }
    }
    /**
     * Visibility reaches the host after the next layout, where this page sits as shown: an
     * environment sampled before that would describe the previous page's chrome.
     */
    public void resume() {
        nativeGpuActive(true);
        active = true; frozen = false; factsStale(); updateSurfaceVisibility();
        if (isAttachedToWindow()) requestApplyInsets();
        // A CPU page waited for a surface it can draw on; it has one again.
        if (!gpuEnabled()) requestFrame();
        afterLayout();
    }
    /** Sync visibility and any pending reveal once this page is laid out where it shows. */
    private void afterLayout() {
        if (layoutPending) return;
        layoutPending = true;
        getViewTreeObserver().addOnPreDrawListener(new android.view.ViewTreeObserver.OnPreDrawListener() {
            @Override public boolean onPreDraw() {
                getViewTreeObserver().removeOnPreDrawListener(this);
                layoutPending = false;
                if (destroyed || !active) return true;
                syncVisibility();
                if (staged) return true;
                // Keys go to the focused view, so the page now shown takes it from the one it covers.
                if (!surface.hasFocus() && (webviews == null || !webviews.hasFocusedWebView())) surface.requestFocus();
                // Shown in the same frame when the target already holds a frame for this layout.
                if (!revealed) nativeReveal(host, hasSurfaceFrame);
                return true;
            }
        });
        invalidate();
    }
    private boolean layoutPending;
    /** API 29+: a hidden page fades its layer and keeps its surface while the runtime retains it. */
    private static final boolean KEEP_SURFACES = android.os.Build.VERSION.SDK_INT >= 29;
    private boolean surfaceRetained = KEEP_SURFACES, revealed = true, holdSurface;
    private static final float OFF_SCREEN = -100_000f;
    public static boolean keepsSurfaces() { return KEEP_SURFACES; }
    /** Drawing off screen behind the page shown, before anything asked to reveal it. */
    private boolean staged;
    /**
     * Lay out, take a surface and draw the first frame off screen while the page shown stays,
     * so a navigation's capture of that page overlaps this one's start; a later
     * {@link #afterCurrentFrame} reveals it. Kept surfaces only: below them a hidden page has none.
     */
    public void stage() {
        if (destroyed || !KEEP_SURFACES) return;
        staged = true; revealed = false;
        resume();
    }
    /** The runtime's retention decision for this page while it is hidden. */
    public void setSurfaceRetained(boolean retained) {
        surfaceRetained = KEEP_SURFACES && retained;
        updateSurfaceVisibility();
        if (surfaceRetained && !gpuAttached) attachGpu();
    }
    private final java.util.ArrayList<Runnable> revealWaiters = new java.util.ArrayList<>();
    /** Stay hidden, so the page beneath remains on screen, until the core reveals this page; then run [then]. */
    public void revealOnFirstFrame(Runnable then) {
        staged = false; revealed = false; revealWaiters.add(then); updateSurfaceVisibility();
        // The incoming page is not laid out yet; its environment is sampled after layout.
        if (!destroyed && active) afterLayout();
        else if (!destroyed) nativeReveal(host, hasSurfaceFrame);
    }
    private final java.util.ArrayList<androidx.core.util.Consumer<Boolean>> currentFrameWaiters = new java.util.ArrayList<>();
    /**
     * Run [then] once the core reveals this page on a frame of its current instance. A surface
     * still holding the previous instance's frame is held, so [then] waits for the new one.
     */
    public void afterCurrentFrame(androidx.core.util.Consumer<Boolean> then) {
        if (destroyed) { then.accept(false); return; }
        currentFrameWaiters.add(then);
        staged = false; revealed = false; revealWaiters.add(() -> answerCurrentFrame(true)); updateSurfaceVisibility();
        // Its environment is sampled after layout; a page not yet resumed reveals from resume().
        if (active) afterLayout();
        // The core's watchdog reveals a page that never presents still held; answer before a cover could stay up.
        final int wait = ++currentFrameWait;
        main.postDelayed(() -> { if (wait == currentFrameWait) answerCurrentFrame(false); }, CURRENT_FRAME_LIMIT_MS);
    }
    /** Past the core's 2 s first-frame watchdog. */
    private static final long CURRENT_FRAME_LIMIT_MS = 2500;
    private int currentFrameWait;
    private void answerCurrentFrame(boolean success) {
        if ((success && holdSurface) || currentFrameWaiters.isEmpty()) return;
        java.util.ArrayList<androidx.core.util.Consumer<Boolean>> waiters = new java.util.ArrayList<>(currentFrameWaiters);
        currentFrameWaiters.clear();
        for (androidx.core.util.Consumer<Boolean> waiter : waiters) waiter.accept(success);
    }
    private void reveal() {
        if (revealed) return;
        revealed = true; updateSurfaceVisibility();
        java.util.ArrayList<Runnable> waiters = new java.util.ArrayList<>(revealWaiters);
        revealWaiters.clear();
        for (Runnable waiter : waiters) waiter.run();
    }
    /**
     * Names this page's newest frame for a window screenshot: its GPU presenter, or negative for
     * a page drawn on the CPU; 0 while the page is not on screen.
     */
    public long screenshotPresenter() {
        return destroyed || !active || !isShown() ? 0 : nativePresenter(host);
    }
    /** The surface still holds a presented frame, so showing the page needs no new frame. */
    public boolean hasLiveFrame() {
        return !destroyed && hasSurfaceFrame && surface.getHolder().getSurface().isValid() && nativeFrameCurrent(host);
    }
    @Override protected void onVisibilityChanged(View changedView, int visibility) {
        super.onVisibilityChanged(changedView, visibility);
        updateSurfaceVisibility();
    }
    @Override protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        if (!destroyed && host != 0) nativeWindowVisible(host, visibility == View.VISIBLE);
        syncVisibility();
        // Surfaces recreated while the window was hidden attach now, a kept hidden page included.
        if (visibility == View.VISIBLE && !gpuAttached) main.post(this::attachGpu);
    }
    /** A page being left keeps its last frame on screen but schedules nothing more. */
    private boolean frozen;
    public void freeze() { frozen = true; syncVisibility(); }
    private void syncVisibility() {
        if (!destroyed && host != 0 && !(active && layoutPending))
            nativeSetVisible(host, active && !frozen && isShown() && getWindowVisibility() == View.VISIBLE);
    }
    private void updateSurfaceVisibility() {
        if (surface == null) return;
        syncVisibility();
        // A hidden page hides its compositor layer as well as its view tree: by moving it off
        // screen while its surface is retained (SurfaceView ignores alpha), otherwise by releasing it.
        boolean shown = isShown();
        surface.setVisibility(shown && (active || surfaceRetained) ? View.VISIBLE : View.INVISIBLE);
        videoLayer.setShown(shown && active && revealed && !holdSurface);
        if (KEEP_SURFACES) {
            boolean onScreen = active && revealed && !holdSurface;
            surface.setTranslationX(onScreen ? 0f : OFF_SCREEN);
            showLayer(onScreen && shown);
        }
        boolean reachable = active && !staged;
        setImportantForAccessibility(reachable ? View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
            : View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        setDescendantFocusability(reachable ? FOCUS_AFTER_DESCENDANTS : FOCUS_BLOCK_DESCENDANTS);
        if (!reachable && surface.hasFocus()) surface.clearFocus();
        if (ime != null) updateCaretActivity();
    }
    /**
     * Hide or show the retained surface's layer itself. Moving the view off screen is not
     * enough: a SurfaceView repositions its layer only when its render node reports a new
     * position, and a node outside the window can skip that, leaving the layer under the page.
     */
    /** The layer visibility last asked for, whether or not a layer existed to take it. */
    boolean layerShown = true;
    private void showLayer(boolean shown) {
        layerShown = shown;
        if (android.os.Build.VERSION.SDK_INT < 29) return;
        android.view.SurfaceControl control = surface.getSurfaceControl();
        if (control == null || !control.isValid()) return;
        new android.view.SurfaceControl.Transaction().setVisibility(control, shown).apply();
    }
    private void updateCaretActivity() {
        ime.setCaretActive(active && isShown() && !destroyed && hasWindowFocus() && surface.getHolder().getSurface().isValid());
    }
    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (ime != null) {
            if (!focused) {
                surface.cancelRefreshGesture();
                if (surface.mouse.middle()) cancel();
                ime.endSpace(true);
            }
            if (!destroyed) nativeWindowFocus(host, focused);
            updateCaretActivity();
        }
    }
    private void cancel() {
        if (webviews != null) webviews.cancelTouch();
        // The core ended every pointer; later moves of those fingers are not the page's.
        surface.tracked.clear();
        surface.mouse.cancelMiddle();
        if (!destroyed) nativeCancel(host);
    }
    /** Sample the environment and present; the core rebuilds the View only when it changed. */
    private void requestFrame() { if (!destroyed) nativeRedraw(host); }
    /** The core holds the last facts until told they moved; anything {@link #measureFacts} reads says so here. */
    private void factsStale() { if (!destroyed && host != 0) nativeEnvironmentStale(host); }
    // Layout anywhere in the window can move this page or its insets.
    private int lastKeyboardBottom;
    private final android.view.ViewTreeObserver.OnGlobalLayoutListener layoutMoved = () -> {
        factsStale();
        // A page joining mid-transition may only hear global layout, with unchanged bounds.
        int bottom = keyboardBottom();
        if (lastKeyboardBottom != bottom) {
            lastKeyboardBottom = bottom;
            if (!destroyed) nativeRedrawBehind(host);
        }
    };
    private final android.view.ViewTreeObserver.OnScrollChangedListener scrollMoved = this::factsStale;
    private android.view.ViewTreeObserver movesObserved;
    public long getConnectionGeneration() { return destroyed ? 0 : nativeConnection(host); }
    public void afterNextPresentation(androidx.core.util.Consumer<Boolean> callback) {
        if (destroyed) { callback.accept(false); return; }
        nextPresentation.add(callback);
    }
    private void finishPresentation(boolean success) {
        finishSurfaceRedraws();
        answerPresentationWaiters(success);
        if (!success) answerCurrentFrame(false);
    }
    private void answerPresentationWaiters(boolean success) {
        if (nextPresentation.isEmpty()) return;
        java.util.ArrayList<androidx.core.util.Consumer<Boolean>> waiters = new java.util.ArrayList<>(nextPresentation);
        nextPresentation.clear();
        for (androidx.core.util.Consumer<Boolean> waiter : waiters) waiter.accept(success);
    }
    private final java.util.ArrayList<Runnable> coverWaiters = new java.util.ArrayList<>();
    /**
     * The host holds a picture over this page: {@code shown} runs once a frame in the current
     * size and appearance reaches the screen, or at once when the page shows nothing to wait for.
     */
    public void coverUntilShown(Runnable shown) {
        if (destroyed || !active || !hasFrame()) { shown.run(); return; }
        coverWaiters.add(shown);
        nativeCover(host);
    }
    private void runCoverWaiters() {
        if (coverWaiters.isEmpty()) return;
        java.util.ArrayList<Runnable> waiters = new java.util.ArrayList<>(coverWaiters);
        coverWaiters.clear();
        for (Runnable waiter : waiters) waiter.run();
    }
    public void captureFrame(androidx.core.util.Consumer<Bitmap> callback) {
        if (android.os.Build.VERSION.SDK_INT < 24 || destroyed || !hasFrame() || !hasSurfaceFrame
                || surface.getWidth() == 0 || surface.getHeight() == 0 || !surface.getHolder().getSurface().isValid()) {
            callback.accept(null); return;
        }
        Bitmap capture = Bitmap.createBitmap(surface.getWidth(), surface.getHeight(), Bitmap.Config.ARGB_8888);
        final long captured = surfaceEpoch;
        try {
            android.view.PixelCopy.request(surface, capture, result -> {
                if (result == android.view.PixelCopy.SUCCESS && !destroyed && surfaceEpoch == captured) {
                    // The swapchain is opaque; its alpha channel is not window coverage.
                    capture.setHasAlpha(false);
                    callback.accept(capture);
                }
                else { capture.recycle(); callback.accept(null); }
            }, main);
        } catch (IllegalArgumentException error) { capture.recycle(); callback.accept(null); }
    }
    public void captureFrameWhenReady(androidx.core.util.Consumer<Bitmap> callback) {
        captureFrame(frame -> {
            if (frame != null || destroyed || !hasFrame() || !active) {
                callback.accept(frame);
                return;
            }
            // A chrome update may resize the surface before the navigation
            // callback arrives. Wait for that buffer instead of animating a hole.
            afterNextPresentation(success -> {
                if (success) captureFrame(callback); else callback.accept(null);
            });
            requestFrame();
        });
    }
    public void pause() {
        nativeGpuActive(false);
        surface.cancelRefreshGesture();
        // No further frame of this page would take it away.
        textMenu.close();
        active = false; frozen = false; staged = false; factsStale(); updateSurfaceVisibility(); ime.clear(true);
        cancel();
        // An inactive page presents nothing on screen; release anyone waiting on its next frame or cover.
        finishPresentation(false);
        runCoverWaiters();
    }
    public void park() {
        if (destroyed) return;
        pause(); forgetFrame();
        nativePark(host);
    }

    /** One automation request (query or act) on the presented frame: `{"value":...}` or `{"error":...}`. */
    public String automate(String request) {
        if (destroyed) return "{\"error\":\"page is not active: the GPU page was disposed\"}";
        return nativeAutomate(host, request);
    }

    private boolean writeClipboard(String text, String html) {
        android.content.ClipboardManager clipboard = (android.content.ClipboardManager)getContext().getSystemService(Context.CLIPBOARD_SERVICE);
        if (clipboard == null) return false;
        try {
            clipboard.setPrimaryClip(html == null ? android.content.ClipData.newPlainText("", text)
                : android.content.ClipData.newHtmlText("", text, html));
            return true;
        } catch (RuntimeException refused) {
            // Also what a clip too large for one system call comes back as.
            Log.w("LingXia.UI", "clipboard unavailable", refused);
            return false;
        }
    }

    /** Copy the static-text selection to the clipboard; the core then drops it. */
    private void copyTextSelection() {
        if (destroyed) return;
        long callback = ++nextInputReply;
        inputReplies.put(callback, reply -> {
            String text = reply == null ? null : new GpuFrame.CopyReply(reply).text();
            if (text != null && !text.isEmpty()) writeClipboard(text, null);
        });
        nativeCopyTextSelection(host, callback);
    }

    public void connect(long generation) { if (!destroyed) nativeConnect(host, generation); }
    /**
     * A window overlay: clear wherever the page draws nothing, its surface over the window that
     * holds it. Before the view is attached.
     */
    public void setSeeThrough() {
        if (destroyed || seeThrough) return;
        seeThrough = true;
        nativeSetSeeThrough(host);
        surface.setZOrderOnTop(true);
        surface.getHolder().setFormat(android.graphics.PixelFormat.TRANSLUCENT);
    }
    /** Escape for the page: closes what its own Escape closes; false when nothing took it. */
    public boolean escape() {
        return !destroyed && nativeKey(host, key(KeyEvent.KEYCODE_ESCAPE, 0), false, false);
    }
    public void requestLeave(long generation, String reason) { if (!destroyed) nativeRequestLeave(host, generation, reason); }

    private final android.database.ContentObserver animatorScale = new android.database.ContentObserver(main) {
        @Override public void onChange(boolean selfChange) { factsStale(); requestFrame(); }
    };
    /** The wall clock, date or zone moved: `useNow` hears it now, and the hour cycle is sampled again. */
    private final android.content.BroadcastReceiver clock = new android.content.BroadcastReceiver() {
        @Override public void onReceive(android.content.Context context, android.content.Intent intent) {
            if (destroyed) return;
            nativeTimeChanged(host);
            nativeEnvironmentChanged(host);
            requestFrame();
        }
    };
    private boolean clockRegistered;
    // Settings.Secure.ACCESSIBILITY_HIGH_TEXT_CONTRAST_ENABLED, hidden but readable.
    private static final String HIGH_TEXT_CONTRAST = "high_text_contrast_enabled";
    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        getContext().getContentResolver().registerContentObserver(
            android.provider.Settings.Global.getUriFor(android.provider.Settings.Global.ANIMATOR_DURATION_SCALE), false, animatorScale);
        getContext().getContentResolver().registerContentObserver(
            android.provider.Settings.Secure.getUriFor(HIGH_TEXT_CONTRAST), false, animatorScale);
        android.content.IntentFilter clockEvents = new android.content.IntentFilter();
        clockEvents.addAction(android.content.Intent.ACTION_TIME_CHANGED);
        clockEvents.addAction(android.content.Intent.ACTION_TIMEZONE_CHANGED);
        clockEvents.addAction(android.content.Intent.ACTION_DATE_CHANGED);
        if (android.os.Build.VERSION.SDK_INT >= 33)
            getContext().registerReceiver(clock, clockEvents, android.content.Context.RECEIVER_NOT_EXPORTED);
        else getContext().registerReceiver(clock, clockEvents);
        clockRegistered = true;
        movesObserved = getViewTreeObserver();
        movesObserved.addOnGlobalLayoutListener(layoutMoved);
        movesObserved.addOnScrollChangedListener(scrollMoved);
        // A retained page can come back in another Activity, under other insets and chrome.
        lastKeyboardBottom = keyboardBottom();
        requestApplyInsets();
        factsStale();
        startFoldTracking();
        // A page resumed before it was attached hid its surface; only API 24+ re-dispatches
        // visibility on attach.
        updateSurfaceVisibility();
        requestFrame();
    }
    @Override protected void onDetachedFromWindow() {
        if (movesObserved != null && movesObserved.isAlive()) {
            movesObserved.removeOnGlobalLayoutListener(layoutMoved);
            movesObserved.removeOnScrollChangedListener(scrollMoved);
        }
        movesObserved = null;
        stopFoldTracking();
        if (clockRegistered) { getContext().unregisterReceiver(clock); clockRegistered = false; }
        getContext().getContentResolver().unregisterContentObserver(animatorScale);
        super.onDetachedFromWindow();
    }
    @Override public void onConfigurationChanged(android.content.res.Configuration configuration) {
        super.onConfigurationChanged(configuration);
        // Page switches re-dispatch an unchanged configuration before the incoming page is
        // laid out; sampling then would describe the previous page's chrome.
        int changes = hostConfiguration.diff(configuration);
        recovery.setScheme(configuration);
        recovery.refresh((changes & (android.content.pm.ActivityInfo.CONFIG_DENSITY
            | android.content.pm.ActivityInfo.CONFIG_FONT_SCALE)) != 0);
        if (changes == 0) return;
        Log.i("LingXia.UI", "VIEW_SURFACE: configuration changed diff=0x" + Integer.toHexString(changes));
        if (configuration.screenWidthDp != hostConfiguration.screenWidthDp
                || configuration.screenHeightDp != hostConfiguration.screenHeightDp) {
            unoccludedWidth = unoccludedHeight = 0;
        }
        hostConfiguration = new android.content.res.Configuration(configuration);
        textScale = null;
        surface.stopFling();
        surface.clearFeedback(); surface.requestApplyInsets();
        // The View reruns only if what it read changed: a scheme flip is a repaint for most pages.
        if (!destroyed) nativeEnvironmentChanged(host);
    }
    @Override public android.view.WindowInsets onApplyWindowInsets(android.view.WindowInsets insets) {
        lastKeyboardBottom = keyboardBottom();
        factsStale();
        // Every page hears the keyboard, in no set order: a hidden one redraws behind the shown one.
        main.post(() -> { if (!destroyed) nativeRedrawBehind(host); });
        return super.onApplyWindowInsets(insets);
    }
    private int keyboardBottom() {
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            android.view.WindowInsets insets = getRootWindowInsets();
            return insets == null ? 0 : insets.getInsets(android.view.WindowInsets.Type.ime()).bottom;
        }
        // Match the shell's visible-frame fallback on pre-R windows.
        androidx.core.view.WindowInsetsCompat insets = androidx.core.view.ViewCompat.getRootWindowInsets(this);
        return insets == null ? 0 : insets.getInsets(androidx.core.view.WindowInsetsCompat.Type.ime()).bottom;
    }
    @Override protected void onMeasure(int widthSpec, int heightSpec) {
        super.onMeasure(widthSpec, heightSpec);
        int width = getMeasuredWidth(), height = getMeasuredHeight();
        if (keyboardBottom() == 0 || width != unoccludedWidth) {
            unoccludedWidth = width;
            unoccludedHeight = height;
        }
        // Keep the compositor buffer at its unoccluded size during IME transitions.
        // The parent clips it; useEnv().keyboard drives the content's usable height.
        int surfaceHeight = Math.max(height, unoccludedHeight);
        surface.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(surfaceHeight, MeasureSpec.EXACTLY));
        if (webviews != null) webviews.view().measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(surfaceHeight, MeasureSpec.EXACTLY));
        videoLayer.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(surfaceHeight, MeasureSpec.EXACTLY));
    }

    @Override protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        super.onLayout(changed, left, top, right, bottom);
        // Host feedback children can relayout without changing the content viewport.
        if (changed) requestFrame();
    }

    public void updateEnvironment(String update) {
        if (destroyed) return;
        nativeUpdateEnvironment(host, update);
    }

    // The window's fold, in window pixels, from Jetpack WindowManager; projected per sample
    // because this view moves (sidebar, aside) without the fold changing.
    private Rect foldBounds;
    private boolean foldHorizontal, foldHalfOpened;
    private androidx.window.java.layout.WindowInfoTrackerCallbackAdapter foldTracker;
    private final androidx.core.util.Consumer<androidx.window.layout.WindowLayoutInfo> foldListener = info -> {
        Rect bounds = null;
        boolean horizontal = false, halfOpened = false;
        for (androidx.window.layout.DisplayFeature feature : info.getDisplayFeatures()) {
            if (!(feature instanceof androidx.window.layout.FoldingFeature)) continue;
            androidx.window.layout.FoldingFeature fold = (androidx.window.layout.FoldingFeature) feature;
            bounds = fold.getBounds();
            horizontal = fold.getOrientation() == androidx.window.layout.FoldingFeature.Orientation.HORIZONTAL;
            halfOpened = fold.getState() == androidx.window.layout.FoldingFeature.State.HALF_OPENED;
            break;
        }
        if (java.util.Objects.equals(bounds, foldBounds) && horizontal == foldHorizontal && halfOpened == foldHalfOpened) return;
        foldBounds = bounds; foldHorizontal = horizontal; foldHalfOpened = halfOpened;
        factsStale();
        requestFrame();
    };

    private void startFoldTracking() {
        android.app.Activity activity = activityOf(getContext());
        if (activity == null || foldTracker != null) return;
        foldTracker = new androidx.window.java.layout.WindowInfoTrackerCallbackAdapter(
            androidx.window.layout.WindowInfoTracker.getOrCreate(activity));
        foldTracker.addWindowLayoutInfoListener(activity, main::post, foldListener);
    }

    private void stopFoldTracking() {
        if (foldTracker == null) return;
        foldTracker.removeWindowLayoutInfoListener(foldListener);
        foldTracker = null;
    }

    /** The activity this page shows in: pages are created on the application context. */
    private android.app.Activity windowActivity() {
        android.app.Activity activity = activityOf(getContext());
        View content = activity != null ? null : getRootView().findViewById(android.R.id.content);
        if (content != null) activity = activityOf(content.getContext());
        return activity != null ? activity : activityOf(getRootView().getContext());
    }

    /** Copies of pasted and dropped files, one at a time, off the UI thread. */
    private static final java.util.concurrent.Executor TRANSFERS = java.util.concurrent.Executors.newSingleThreadExecutor(work -> {
        Thread thread = new Thread(work, "LingXia.FileTransfer");
        thread.setDaemon(true);
        return thread;
    });

    /**
     * Copies {@code uris} into this page's app temp storage off the UI thread, at most
     * {@code LIMIT_TRANSFER_FILES}; {@code done} runs on the UI thread with the frame contract's
     * {@code HostFile}s and whether any were left out. {@code release} runs first, once they are read.
     */
    private void importFiles(android.net.Uri[] uris, Runnable release, java.util.function.BiConsumer<JSONObject[], Boolean> done) {
        final long owner = imageOwner;
        final android.content.ContentResolver resolver = getContext().getContentResolver();
        TRANSFERS.execute(() -> {
            java.util.ArrayList<JSONObject> files = new java.util.ArrayList<>();
            try {
                for (int i = 0; i < Math.min(uris.length, GpuInput.LIMIT_TRANSFER_FILES); i++) {
                    JSONObject file = importFile(resolver, owner, uris[i]);
                    if (file != null) files.add(file);
                }
            } finally {
                JSONObject[] copies = files.toArray(new JSONObject[0]);
                boolean omitted = copies.length < uris.length;
                postAsync(() -> {
                    if (release != null) release.run();
                    if (!destroyed) done.accept(copies, omitted);
                }, 0);
            }
        });
    }

    /** One content URI copied into {@code owner}'s app temp storage: its `HostFile`, or null. */
    private static JSONObject importFile(android.content.ContentResolver resolver, long owner, android.net.Uri uri) {
        if (owner == 0 || !android.content.ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) return null;
        String name = null, mime = null;
        try (android.database.Cursor cursor = resolver.query(uri, new String[]{android.provider.OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) name = cursor.getString(0);
        } catch (RuntimeException unnamed) { /* the copy is named "file" */ }
        try { mime = resolver.getType(uri); } catch (RuntimeException untyped) { /* octet-stream */ }
        if (name == null || name.trim().isEmpty()) name = "file";
        // The copy's extension comes from its name.
        String extension = mime == null ? null : android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime);
        if (extension != null && name.lastIndexOf('.') <= 0) name = name + "." + extension;
        android.os.ParcelFileDescriptor descriptor;
        try { descriptor = resolver.openFileDescriptor(uri, "r"); }
        catch (java.io.IOException | RuntimeException unreadable) {
            Log.w("LingXia.UI", "VIEW_INPUT: pasted or dropped file unreadable", unreadable);
            return null;
        }
        if (descriptor == null) return null;
        String json = nativeImportFile(owner, descriptor.detachFd(), name, mime == null ? "" : mime);
        try { return json == null || json.isEmpty() ? null : new JSONObject(json); }
        catch (org.json.JSONException invalid) { return null; }
    }

    /** The frame contract's `FileDrop`. */
    private static String dropJson(JSONObject[] files, boolean omitted) {
        try {
            JSONObject drop = new JSONObject().put("files", new JSONArray(java.util.Arrays.asList(files)));
            if (omitted) drop.put("omitted", new JSONArray().put("files"));
            return drop.toString();
        } catch (org.json.JSONException impossible) { throw new IllegalStateException(impossible); }
    }

    /** A drag's content URIs, or null. Only content URIs are read: a file URI could name this app's own files. */
    static android.net.Uri[] droppedFiles(android.content.ClipData clip) {
        if (clip == null || clip.getItemCount() == 0) return null;
        java.util.ArrayList<android.net.Uri> files = new java.util.ArrayList<>();
        for (int i = 0; i < clip.getItemCount(); i++) {
            android.net.Uri uri = clip.getItemAt(i).getUri();
            if (uri != null && android.content.ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) files.add(uri);
        }
        return files.isEmpty() ? null : files.toArray(new android.net.Uri[0]);
    }

    /** Whether a drag may carry files: anything but text alone. */
    static boolean carriesFiles(android.content.ClipDescription description) {
        if (description == null) return false;
        for (int i = 0; i < description.getMimeTypeCount(); i++) {
            String type = description.getMimeType(i);
            if (!type.startsWith("text/") && !android.content.ClipDescription.MIMETYPE_TEXT_INTENT.equals(type)) return true;
        }
        return false;
    }

    private static android.app.Activity activityOf(Context context) {
        while (context instanceof android.content.ContextWrapper) {
            if (context instanceof android.app.Activity) return (android.app.Activity) context;
            context = ((android.content.ContextWrapper) context).getBaseContext();
        }
        return null;
    }

    /** The fold across this view in view-local dp, or JSON null. */
    private Object localHinge() {
        JSONObject hinge = GpuFoldAdapter.toLocalHingeJson(this, foldBounds, foldHorizontal, foldHalfOpened);
        return hinge != null ? hinge : JSONObject.NULL;
    }

    /** Measured overlap in physical pixels, supplied by the native host after layout. */
    public void setChromeInsets(int left, int top, int right, int bottom) {
        if (destroyed || (chromeInsets.left == left && chromeInsets.top == top
                && chromeInsets.right == right && chromeInsets.bottom == bottom)) return;
        chromeInsets.set(left, top, right, bottom);
        recovery.setInsets(chromeInsets);
        factsStale();
        requestFrame();
    }

    /**
     * The shape of the tab bar over the page (device px from its top left, and its corner
     * radius), or null: the page draws the bar's material in it, unless the bar is solid.
     */
    public void setTabBarShape(float[] shape, boolean solid) {
        if (destroyed || (tabBarSolid == solid && java.util.Arrays.equals(tabBarShape, shape))) return;
        tabBarSolid = solid;
        tabBarShape = shape == null ? null : shape.clone();
        factsStale();
        requestFrame();
    }

    /** Raw device facts for the next frame (device px); the core builds the environment. Null while the surface cannot present. */
    private String sampleEnvironment() {
        android.view.Surface target = surface.getHolder().getSurface();
        if (destroyed || target == null || !target.isValid()) return null;
        if (surface.getWidth() <= 0 || surface.getHeight() <= 0) return null;
        return measureFacts();
    }

    private String measureFacts() {
        try {
            int top = 0, right = 0, bottom = 0, left = 0, keyboard = keyboardBottom();
            android.view.WindowInsets windowInsets = android.os.Build.VERSION.SDK_INT >= 23 ? getRootWindowInsets() : null;
            if (windowInsets != null) {
                if (android.os.Build.VERSION.SDK_INT >= 30) {
                    android.graphics.Insets bars = windowInsets.getInsets(
                        android.view.WindowInsets.Type.systemBars() | android.view.WindowInsets.Type.displayCutout());
                    top = bars.top; right = bars.right; bottom = bars.bottom; left = bars.left;
                } else {
                    top = windowInsets.getStableInsetTop(); right = windowInsets.getStableInsetRight();
                    bottom = windowInsets.getStableInsetBottom(); left = windowInsets.getStableInsetLeft();
                    if (android.os.Build.VERSION.SDK_INT >= 28 && windowInsets.getDisplayCutout() != null) {
                        android.view.DisplayCutout cutout = windowInsets.getDisplayCutout();
                        top = Math.max(top, cutout.getSafeInsetTop()); right = Math.max(right, cutout.getSafeInsetRight());
                        bottom = Math.max(bottom, cutout.getSafeInsetBottom()); left = Math.max(left, cutout.getSafeInsetLeft());
                    }
                }
            }
            // Window insets are relative to the root; report their overlap with this surface.
            int[] origin = new int[2], rootOrigin = new int[2];
            // The surface fills this view; a hidden page moves only the surface off screen,
            // so measure from the view or the layout would take that offset as an inset.
            getLocationOnScreen(origin); getRootView().getLocationOnScreen(rootOrigin);
            int x = origin[0] - rootOrigin[0], y = origin[1] - rootOrigin[1];
            // The shown page measures where it is laid out: a pull-to-refresh hold or a slide
            // moves it, not its insets. A kept or staged page keeps its translation, which
            // frames it as it will be shown.
            if (active && !staged) for (android.view.ViewParent p = getParent(); p instanceof View; p = p.getParent()) {
                x -= Math.round(((View) p).getTranslationX());
                y -= Math.round(((View) p).getTranslationY());
            }
            if (keyboard > 0) {
                // The ime inset stops at the keyboard's content top; a suggestion or autofill
                // strip above it is in the visible frame, which is what a field must clear.
                android.graphics.Rect visible = new android.graphics.Rect();
                getWindowVisibleDisplayFrame(visible);
                int covered = rootOrigin[1] + getRootView().getHeight() - visible.bottom;
                if (covered > keyboard && covered < getRootView().getHeight()) keyboard = covered;
            }
            int trailingX = getRootView().getWidth() - x - surface.getWidth();
            int trailingY = getRootView().getHeight() - y - surface.getHeight();
            recovery.setSystemBottom(Math.max(0, bottom - trailingY));
            android.content.res.Configuration configuration = hostConfiguration;
            java.util.Locale locale = android.os.Build.VERSION.SDK_INT >= 24
                ? configuration.getLocales().get(0) : configuration.locale;
            float preference = getResources().getConfiguration().fontScale;
            float density = getResources().getDisplayMetrics().density;
            // A retained page can move between Activities without a View config callback.
            if (textScale == null || textScalePreference != preference || textScaleDensity != density) {
                textScale = GpuTextScale.measure(getResources());
                textScalePreference = preference;
                textScaleDensity = density;
            }
            return new JSONObject()
                .put("width", surface.getWidth()).put("height", surface.getHeight()).put("scale", (double)density)
                .put("dark", (configuration.uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK)
                    == android.content.res.Configuration.UI_MODE_NIGHT_YES)
                .put("system_insets", new JSONArray().put(top - y).put(right - trailingX).put(bottom - trailingY).put(left - x))
                .put("chrome_insets", new JSONArray().put(chromeInsets.top).put(chromeInsets.right).put(chromeInsets.bottom).put(chromeInsets.left))
                .put("tab_bar", tabBarShape == null ? JSONObject.NULL : new JSONArray(tabBarShape))
                .put("tab_bar_solid", tabBarSolid)
                .put("keyboard", keyboard - trailingY)
                .put("locale", locale.toLanguageTag())
                .put("fine_pointer", false)
                .put("animation_scale", (double)android.provider.Settings.Global.getFloat(
                    getContext().getContentResolver(), android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f))
                .put("reduce_motion", false)
                .put("high_contrast", android.provider.Settings.Secure.getInt(getContext().getContentResolver(), HIGH_TEXT_CONTRAST, 0) == 1)
                .put("text_scale", textScale)
                // The user's clock, zone and week settings, which the language alone gets wrong.
                .put("hour_cycle", android.text.format.DateFormat.is24HourFormat(getContext()) ? "h23" : "h12")
                .put("time_zone", java.util.TimeZone.getDefault().getID())
                .put("first_weekday", java.util.Calendar.getInstance(locale).getFirstDayOfWeek())
                .put("platform", "android")
                .put("hinge", localHinge()).toString();
        } catch (org.json.JSONException error) { throw new IllegalStateException("Invalid native environment", error); }
    }
    /** The virtual id autofill was told has focus, or -1. */
    private int autofilled = -1;
    /** The last text autofill heard for {@link #autofilled}. */
    private String autofilledText;
    /** Every virtual id the service was told of, entered or not; hidden together when the entry ends, so a save can trigger. */
    private final java.util.Set<Integer> autofillSeen = new java.util.HashSet<>();
    /** The page whose entry is in progress: the activity's pages share one autofill session. */
    private static java.lang.ref.WeakReference<GpuView> autofillOwner = new java.lang.ref.WeakReference<>(null);
    /** The owner's entry had a credential, which an ordinary editor elsewhere does not take over. */
    private static boolean autofillOwnerCredentials;
    /**
     * The manager of the activity showing this page, kept for the end of an entry whose page already left it.
     * Each context has its own, and a service that verifies the user first answers only the activity's:
     * a session begun on the application's, which a page may be built with, would never be filled.
     */
    private java.lang.ref.WeakReference<android.view.autofill.AutofillManager> autofillIn = new java.lang.ref.WeakReference<>(null);
    @androidx.annotation.RequiresApi(26)
    android.view.autofill.AutofillManager autofillManager() {
        android.app.Activity activity = windowActivity();
        if (activity != null)
            autofillIn = new java.lang.ref.WeakReference<>(activity.getSystemService(android.view.autofill.AutofillManager.class));
        return autofillIn.get();
    }
    /** Pages with fields the service was told of. */
    private static final java.util.Set<GpuView> autofillPages =
        java.util.Collections.newSetFromMap(new java.util.WeakHashMap<>());
    /** The page has a field a password manager saves. */
    private boolean showsCredentials() {
        GpuFrame.Node[] nodes = !hasFrame() ? null : frameNodes();
        for (int i = 0; nodes != null && i < nodes.length; i++) {
            GpuFrame.Ime ime = nodes[i].input() == null ? null : nodes[i].input().ime();
            String token = ime == null ? null : ime.autoComplete();
            if (token != null && (token.equals("username") || token.endsWith("-password"))) return true;
        }
        return false;
    }
    private void autofillEntered(String identity) {
        if (android.os.Build.VERSION.SDK_INT < 26) return;
        android.view.autofill.AutofillManager autofill = autofillManager();
        if (autofill == null) return;
        if (autofilled >= 0) { autofill.notifyViewExited(surface, autofilled); autofilled = -1; }
        autofilledText = null;
        JSONObject node = null;
        GpuFrame.Node[] nodes = identity == null || !hasFrame() ? null : frameNodes();
        for (int i = 0; nodes != null && i < nodes.length; i++)
            if (identity.equals(nodes[i].identity())) node = nodes[i].json;
        if (node == null) return;
        autofilled = surface.autofillId(node);
        autofillSeen.add(autofilled);
        autofillPages.add(this);
        GpuView owner = autofillOwner.get();
        boolean credentials = showsCredentials();
        if (owner == null || credentials || !autofillOwnerCredentials) {
            autofillOwnerCredentials = credentials;
            autofillOwner = new java.lang.ref.WeakReference<>(this);
        }
        Rect bounds = surface.bounds(node);
        int[] origin = new int[2]; surface.getLocationOnScreen(origin);
        bounds.offset(origin[0], origin[1]);
        autofill.notifyViewEntered(surface, autofilled, bounds);
    }
    /** A virtual view's typed value reaches the session only through this; a save reads it. */
    private void autofillValue(String text) {
        if (android.os.Build.VERSION.SDK_INT < 26) return;
        android.view.autofill.AutofillManager autofill = autofillManager();
        if (autofill == null || autofilled < 0 || text == null || text.equals(autofilledText)) return;
        autofilledText = text;
        autofill.notifyValueChanged(surface, autofilled, android.view.autofill.AutofillValue.forText(text));
    }
    /**
     * The fields left the page, or the page went. A submit alone ends nothing: the page may refuse
     * what was entered and keep its fields for another try.
     */
    private void endAutofill(boolean closing) {
        if (android.os.Build.VERSION.SDK_INT < 26) return;
        android.view.autofill.AutofillManager autofill = autofillManager();
        if (autofill == null || autofillSeen.isEmpty()) return;
        if (autofilled >= 0) { autofill.notifyViewExited(surface, autofilled); autofilled = -1; }
        autofilledText = null;
        java.util.List<Integer> seen = new java.util.ArrayList<>(autofillSeen);
        autofillSeen.clear();
        autofillPages.remove(this);
        // Closed over another page's credential fields: the entry goes on there.
        if (closing && autofillOwner.get() == this) for (GpuView page : autofillPages) {
            if (page.autofillIn.get() != autofill || !page.showsCredentials()) continue;
            autofillOwner = new java.lang.ref.WeakReference<>(page);
            autofillOwnerCredentials = true;
            return;
        }
        if (android.os.Build.VERSION.SDK_INT >= 27)
            for (int id : seen) autofill.notifyViewVisibilityChanged(surface, id, false);
        // Not every service saves when its views go; without a session left this does nothing.
        if (autofillOwner.get() == this) { autofillOwner.clear(); autofill.commit(); }
    }
    public void dispose() {
        if (destroyed) return;
        finishSurfaceRedraws();
        recovery.clear();
        if (webviews != null) webviews.clearAll();
        videoLayer.clear();
        cancel();
        destroyed = true;
        inputReplies.clear();
        ime.clear(false); surface.stopFling();
        endAutofill(true);
        if (vsyncRequested) Choreographer.getInstance().removeFrameCallback(vsync);
        long released = host;
        host = 0;
        nativeHostRelease(released);
        // A disposed page presents nothing more; its waiters must not wait forever.
        finishPresentation(false);
        runCoverWaiters();
    }
    @Override public void surfaceCreated(SurfaceHolder holder) { surfaceRefusals = 0; updateCaretActivity(); updateSurfaceVisibility(); }
    @Override public void surfaceDestroyed(SurfaceHolder holder) {
        surface.cancelRefreshGesture();
        hasSurfaceFrame = false;
        surfaceEpoch++;
        finishSurfaceRedraws();
        ime.setCaretActive(false);
        gpuAttached = false;
        surfacesLost++;
        surfaceWidth = surfaceHeight = -1;
        if (!destroyed) nativeSurfaceLost(host);
    }
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        hasSurfaceFrame = false;
        surfaceEpoch++;
        if (destroyed) return;
        boolean resized = width != surfaceWidth || height != surfaceHeight;
        surfaceWidth = width;
        surfaceHeight = height;
        Log.i("LingXia.UI", "VIEW_SURFACE: changed " + width + "x" + height + (resized ? "" : " (same size)"));
        // At the same size only the environment can have moved (a scheme or contrast change): the
        // View runs again only for what it read, as on the other platforms.
        if (resized) nativeSurfaceChanged(host);
        else { nativeEnvironmentChanged(host); requestFrame(); }
        // The SurfaceView shows its layer again when it resizes it.
        updateSurfaceVisibility();
        if (!gpuAttached) attachGpu();
    }

    @Override public void surfaceRedrawNeeded(SurfaceHolder holder) { requestFrame(); }
    @Override public void surfaceRedrawNeededAsync(SurfaceHolder holder, Runnable finished) {
        if (destroyed || !active || !holder.getSurface().isValid()) { finished.run(); return; }
        // A staged page's layer is hidden: the window's draw need not wait for its frame.
        if (staged) finished.run(); else surfaceRedraws.add(finished);
        requestFrame();
    }
    private void finishSurfaceRedraws() {
        if (surfaceRedraws.isEmpty()) return;
        java.util.ArrayList<Runnable> callbacks = new java.util.ArrayList<>(surfaceRedraws);
        surfaceRedraws.clear();
        for (Runnable callback : callbacks) callback.run();
    }

    private static final int SURFACE_RETRIES = 20;
    private static final long SURFACE_RETRY_MS = 50;
    private int surfaceRefusals;
    /** Counts destroyed surfaces, so a bind that finishes after its surface went away is known stale. */
    private int surfacesLost, attachingFor;

    private void attachGpu() {
        // A retained hidden page attaches too, so its catch-up frame is ready when it returns.
        android.view.Surface target = surface.getHolder().getSurface();
        // A CPU page never attaches, so it neither waits for nor retries a GPU surface.
        if (!gpuEnabled()) return;
        if (attaching || destroyed || !(active || surfaceRetained) || !isShown()
            || target == null || !target.isValid()) return;
        int width = surface.getWidth(), height = surface.getHeight();
        if (width <= 0 || height <= 0) return;
        attaching = true;
        attachingFor = surfacesLost;
        try { nativeAttach(host, surface.getHolder().getSurface(), width, height); }
        catch (UnsatisfiedLinkError cpuOnly) { attaching = false; }
    }

    private void showFailure(int message, int action, boolean retained, String error, String detail) {
        if (message < 0) { recovery.clear(); return; }
        finishPresentation(false);
        Log.e("LingXia.UI", "Render failed: " + error);
        // Asked first: a page that fails while it loads finishes its creation in onError, and is
        // found again only once that completes.
        boolean back = listener != null && listener.canGoBack();
        if (listener != null) listener.onError(new IllegalStateException(error));
        recovery.show(retained, message, action, detail, action < 0 ? null : () -> { if (!destroyed) nativeRetry(host); },
            back ? () -> !destroyed && listener.onBack() : null);
    }

    /** The host's platform. Native calls arrive on the main thread, or from a View worker when a
     *  failure is recorded there; UI work hops to the main thread, values are read in place. */
    private final class Platform implements GpuPlatform {
        @Override public void post(long task, long delayMillis) {
            postAsync(() -> nativeRunTask(task), delayMillis);
        }
        @Override public void requestVsync() { onMain(() -> {
            if (destroyed || vsyncRequested) return;
            vsyncRequested = true;
            Choreographer.getInstance().postFrameCallback(vsync);
        }); }
        @Override public String environment() { return sampleEnvironment(); }
        @Override public int readingTimeMs() {
            if (android.os.Build.VERSION.SDK_INT < 29) return 0;
            android.view.accessibility.AccessibilityManager manager = (android.view.accessibility.AccessibilityManager)getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
            // A toast may hold a control (Undo): the interactive timeout covers both.
            return manager == null ? 0 : manager.getRecommendedTimeoutMillis(0,
                android.view.accessibility.AccessibilityManager.FLAG_CONTENT_TEXT | android.view.accessibility.AccessibilityManager.FLAG_CONTENT_CONTROLS);
        }
        @Override public void pictureWebViews(String ids, float scale) { onMain(() -> {
            if (destroyed || webviews == null) return;
            for (String webId : ids.split("\n")) webviews.picture(webId);
        }); }
        @Override public void videoLayers(long[] layers, int[] rects) { onMain(() -> {
            if (destroyed) return;
            if (!videoLayer.place(layers, rects) || videoLayered || seeThrough) return;
            // The cleared picture must show the layer, not black: the page's frames now carry alpha.
            videoLayered = true;
            if (gpuEnabled()) {
                // A GPU page the driver refused draws on the CPU: it is 8888 already, but its
                // surface shares the layers' z. Android 11 and later apply the raise live.
                surface.setZOrderMediaOverlay(true);
                // Older systems take a new z only with a new surface, which another format makes.
                // Without it a video lies over its page: square corners, spilling out of its box.
                if (android.os.Build.VERSION.SDK_INT < 30) {
                    surface.getHolder().setFormat(android.graphics.PixelFormat.TRANSLUCENT);
                }
                surface.requestLayout();
            } else {
                surface.getHolder().setFormat(android.graphics.PixelFormat.RGBA_8888);
            }
        }); }
        @Override public android.view.Surface cpuSurface() {
            // A retained hidden page keeps its surface and draws its catch-up frame, as on the GPU.
            android.view.Surface target = surface.getHolder().getSurface();
            return (active || surfaceRetained) && target.isValid() ? target : null;
        }
        @Override public boolean presentPixels(java.nio.ByteBuffer rgba, int width, int height) {
            if (!(active || surfaceRetained) || !surface.getHolder().getSurface().isValid()) return false;
            synchronized (cpuFrameLock) {
                // One bitmap per size: a full-screen frame per present would churn the GC.
                if (cpuFrame == null || cpuFrame.getWidth() != width || cpuFrame.getHeight() != height) {
                    if (cpuFrame != null) cpuFrame.recycle();
                    cpuFrame = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
                }
                cpuFrame.copyPixelsFromBuffer(rgba);
                Canvas canvas = surface.getHolder().lockCanvas();
                if (canvas == null) return false;
                try {
                    // A frame with alpha blends nothing over the last one.
                    if (seeThrough || videoLayered) canvas.drawColor(0, android.graphics.PorterDuff.Mode.CLEAR);
                    canvas.drawBitmap(cpuFrame, 0, 0, null);
                }
                finally { surface.getHolder().unlockCanvasAndPost(canvas); }
            }
            return true;
        }
        @Override public void gpuRefused() { onMain(() -> {
            attaching = false;
            if (destroyed) return;
            // Past the retries the next surface callback binds again.
            if (++surfaceRefusals <= SURFACE_RETRIES) main.postDelayed(GpuView.this::attachGpu, SURFACE_RETRY_MS);
            else Log.w("LingXia.UI", "VIEW_SURFACE: refused " + surfaceRefusals + " times; waiting for the surface to change");
        }); }
        @Override public void gpuAttached(boolean attached) { onMain(() -> {
            attaching = false;
            surfaceRefusals = 0;
            if (destroyed) return;
            if (attached && attachingFor != surfacesLost) {
                // Its surface was destroyed while the bind ran: the presenter now holds a dead
                // window, so release it as a lost surface and bind the current one.
                gpuAttached = false;
                nativeSurfaceLost(host);
                attachGpu();
                return;
            }
            gpuAttached = attached;
            boolean moved = gpuUnavailable == attached;
            gpuUnavailable = !attached;
            // Web views that waited for a GPU texture are captured as pictures now, or the reverse.
            // A picture asked for while an attach was under way was refused.
            if ((moved || !attached) && webviews != null) webviews.recapture();
            nativeRedraw(host);
        }); }
        @Override public void announce(int event, int id) { onMain(() -> { surface.announce(event, id); }); }
        @Override public void announceText(int id, boolean secure, String before, String after) { onMain(() -> {
            if (!surface.accessibilityEnabled()) return;
            AccessibilityEvent event = surface.event(id, AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED);
            event.setClassName("android.widget.EditText"); event.setPassword(secure);
            event.setBeforeText(before); event.getText().add(after); event.setFromIndex(0);
            event.setRemovedCount(before.length()); event.setAddedCount(after.length());
            surface.send(event);
        }); }
        @Override public void announceSelection(int id, boolean secure, String text, int start, int end) { onMain(() -> {
            if (!surface.accessibilityEnabled()) return;
            AccessibilityEvent event = surface.event(id, AccessibilityEvent.TYPE_VIEW_TEXT_SELECTION_CHANGED);
            event.setClassName("android.widget.EditText"); event.setPassword(secure);
            event.getText().add(text); event.setFromIndex(start); event.setToIndex(end);
            event.setItemCount(text.length());
            surface.send(event);
        }); }
        @Override public void announceClicked() { onMain(() -> { surface.sendAccessibilityEvent(AccessibilityEvent.TYPE_VIEW_CLICKED); }); }
        @Override public void announceLive(int id, String text, boolean assertive) { onMain(() -> {
            if (!surface.accessibilityEnabled()) return;
            if (assertive) { surface.announceForAccessibility(text); return; }
            AccessibilityEvent event = surface.event(id, AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
            event.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_TEXT);
            event.getText().add(text);
            surface.send(event);
        }); }
        @Override public void frame(long generation, String editor, boolean selection, float scale) { onMain(() -> {
            presentedGeneration = generation; selectionShown = selection; frameScale = scale; hasSurfaceFrame = true;
            JSONObject presented = new JSONObject();
            try {
                presented.put("generation", generation);
                presented.put("nodes", editor == null ? new org.json.JSONArray() : new org.json.JSONArray().put(new JSONObject(editor)));
            } catch (org.json.JSONException error) { throw new IllegalStateException("Invalid native frame", error); }
            ime.presented(presented, ime.capture());
            staticSelection.setBounds(0, 0, feedback.getWidth(), feedback.getHeight());
            staticSelection.update();
            updateCaretActivity();
        }); }
        @Override public void imeFocus(int index, long commit, boolean touch, float x, float y, boolean word) { onMain(() -> {
            JSONObject node = surface.node(index);
            if (node == null) return;
            if (touch) ime.touch(node, commit, x, y, word); else ime.focus(node, commit);
        }); }
        @Override public void autofillEnded() { onMain(() -> { if (!destroyed) endAutofill(false); }); }
        @Override public void imeActivation() { onMain(() -> { if (ime.isActive()) ime.clear(true); }); }
        @Override public void imeHold(int state) { onMain(() -> { ime.hold(state); }); }
        @Override public void imeKeyLeft() { onMain(() -> { ime.keyLeft(); }); }
        @Override public void imeReset() { onMain(() -> { ime.reset(); }); }
        @Override public void inputReply(long callback, String reply) { onMain(() -> {
            androidx.core.util.Consumer<JSONObject> consumer = inputReplies.remove(callback);
            if (consumer == null || destroyed) return;
            JSONObject result = null;
            try {
                Object value = reply == null ? null : new org.json.JSONTokener(reply).nextValue();
                if (value instanceof JSONObject) result = (JSONObject)value;
            } catch (org.json.JSONException error) { Log.e("LingXia.UI", "Invalid input reply", error); }
            consumer.accept(result);
        }); }
        @Override public void press(int node) { onMain(() -> { surface.showPress(node); }); }
        @Override public void clearPress() { onMain(() -> { surface.clearPress(); }); }
        @Override public void focusRing(int node) { onMain(() -> { surface.showFocusRing(node); }); }
        @Override public void clearFocusRing() { onMain(() -> { surface.clearFocusRing(); }); }
        @Override public void claim(boolean exclusive) { onMain(() -> {
            if (surface.getParent() != null) surface.getParent().requestDisallowInterceptTouchEvent(exclusive || surface.interruptedPull);
        }); }
        @Override public void armLongPress() { onMain(() -> { surface.armLongPress(); }); }
        @Override public void cancelLongPress() { onMain(() -> { surface.disarmLongPress(); }); }
        @Override public void fling(String region, boolean horizontal, float velocity) { onMain(() -> { surface.fling(region, horizontal, velocity); }); }
        @Override public void stopFling() { onMain(() -> { surface.stopFling(); }); }
        @Override public void clicked() { onMain(() -> { surface.performClick(); }); }
        @Override public void haptic(String pulse) { com.lingxia.lxapp.APIs.LxAppDevice.haptics(pulse, surface); }
        @Override public void topLayer(boolean modal) { onMain(() -> { listener.onTopLayer(modal); }); }
        @Override public void videoFullscreen(boolean on) { onMain(() -> { if (!destroyed) listener.onVideoFullscreen(on); }); }
        @Override public void chromeSnapshot(long generation) { onMain(() -> { if (!destroyed) listener.onChromeSnapshot(generation); }); }
        @Override public int editText(int index, String text, int start, int end) {
            JSONObject node = surface.node(index);
            if (node == null || !hasFrame()) return GpuIme.EDIT_FAILED;
            return ime.accessibilityEdit(node, GpuView.this.frame().generation(), text, start, end);
        }
        @Override public void loaded() { onMain(() -> { if (listener != null) listener.onLoaded(); }); }
        @Override public void presented() { onMain(() -> {
            if (listener != null && hasFrame()) listener.onFrame();
            finishPresentation(true);
        }); }
        @Override public boolean restart(long connection) { return listener != null && listener.onRestart(connection); }
        @Override public void recovery(int message, int action, boolean retained, String error, String detail) { onMain(() -> {
            showFailure(message, action, retained, error, detail);
        }); }
        @Override public void copy(String text, String html, long done) {
            onMain(() -> nativeCopied(done, !destroyed && writeClipboard(text, html)));
        }
        @Override public void cursor(String name) { onMain(() -> {
            if (destroyed || android.os.Build.VERSION.SDK_INT < 24) return;
            surface.setPointerIcon(name == null ? null : PointerIcon.getSystemIcon(getContext(), pointerIconType(name)));
        }); }
        @Override public boolean canPaste() {
            return ((android.content.ClipboardManager)getContext().getSystemService(Context.CLIPBOARD_SERVICE)).hasPrimaryClip();
        }
        @Override public void textMenu(String menu) { onMain(() -> {
            if (destroyed) return;
            try { textMenu.show(menu == null ? null : new JSONObject(menu), frameScale); }
            catch (org.json.JSONException error) { throw new IllegalStateException("Invalid text menu", error); }
        }); }
        /** Never show a frame drawn for another size: a held surface stays off screen and the
         *  host's page floor shows through until a current frame releases it. */
        @Override public void revealed(boolean hold) { onMain(() -> {
            holdSurface = hold;
            if (revealed) updateSurfaceVisibility(); else reveal();
            if (!hold) answerCurrentFrame(true);
        }); }
        @Override public void uncover() { onMain(GpuView.this::runCoverWaiters); }
        @Override public void hostChrome(int canvas, int bar, int barLine, int content, int contentMuted, int accent, boolean dark) { onMain(() -> {
            if (destroyed) return;
            chrome = new Chrome(canvas, bar, barLine, content, contentMuted, accent, dark);
            recovery.setColors(canvas, bar, barLine, content, accent);
            if (listener != null) listener.onChrome(chrome);
        }); }
    }

    private static final int[] KEYS = {KeyEvent.KEYCODE_TAB, KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN,
        KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_MOVE_HOME, KeyEvent.KEYCODE_MOVE_END};
    /** A printable character travels as this plus its code point (time digits, a select's type-ahead). */
    static final int CHAR_BASE = 0x10000;
    static int key(int code, int unicode) {
        for (int i = 0; i < KEYS.length; i++) if (KEYS[i] == code) return i;
        if (code == KeyEvent.KEYCODE_ENTER) return 7;
        // A remote's OK: held, it opens the context menu around the focus.
        if (code == KeyEvent.KEYCODE_DPAD_CENTER) return CONFIRM;
        // Space presses a control but not a link.
        if (code == KeyEvent.KEYCODE_SPACE) return 11;
        // Dismisses the View's own overlays; Back keeps its navigation meaning.
        if (code == KeyEvent.KEYCODE_ESCAPE) return 8;
        if (code == KeyEvent.KEYCODE_PAGE_UP) return 9;
        if (code == KeyEvent.KEYCODE_PAGE_DOWN) return 10;
        if (code == KeyEvent.KEYCODE_MENU) return 14;
        return unicode > 0 && !Character.isISOControl(unicode) ? CHAR_BASE + unicode : -1;
    }

    /** A remote's color, channel, info, guide and subtitle keys, then media keys, in the core's order from 24. */
    private static final int[] DEVICE_KEYS = {KeyEvent.KEYCODE_PROG_RED, KeyEvent.KEYCODE_PROG_GREEN,
        KeyEvent.KEYCODE_PROG_YELLOW, KeyEvent.KEYCODE_PROG_BLUE, KeyEvent.KEYCODE_CHANNEL_UP, KeyEvent.KEYCODE_CHANNEL_DOWN,
        KeyEvent.KEYCODE_INFO, KeyEvent.KEYCODE_GUIDE, KeyEvent.KEYCODE_CAPTIONS, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
        KeyEvent.KEYCODE_MEDIA_PLAY, KeyEvent.KEYCODE_MEDIA_PAUSE, KeyEvent.KEYCODE_MEDIA_STOP, KeyEvent.KEYCODE_MEDIA_NEXT,
        KeyEvent.KEYCODE_MEDIA_PREVIOUS, KeyEvent.KEYCODE_MEDIA_FAST_FORWARD, KeyEvent.KEYCODE_MEDIA_REWIND,
        KeyEvent.KEYCODE_MEDIA_RECORD};
    static final int DEVICE_BASE = 24, CONFIRM = 42, CONFIRM_UP = 43, HEADSET_HOOK = 44;
    /**
     * A remote's or media key as the core numbers it; -1 otherwise. A wired headset's button is
     * play/pause only where the page binds it: otherwise the system keeps its double and long press.
     */
    static int deviceKey(int code) {
        if (code == KeyEvent.KEYCODE_HEADSETHOOK) return HEADSET_HOOK;
        for (int i = 0; i < DEVICE_KEYS.length; i++) if (DEVICE_KEYS[i] == code) return DEVICE_BASE + i;
        return -1;
    }

    static final int MOD_BASE = 0x200000, MOD_SHIFT_BASE = 0x400000;
    /**
     * Ctrl or Ctrl+Shift with a printable ASCII key, as the core numbers chords: the key's unshifted
     * character ({@code getUnicodeChar(0)}) plus MOD_BASE, or MOD_SHIFT_BASE with Shift; -1 otherwise.
     */
    static int chord(int meta, int unicode) {
        if ((meta & KeyEvent.META_CTRL_ON) == 0 || (meta & (KeyEvent.META_ALT_ON | KeyEvent.META_META_ON)) != 0
            || unicode <= 0x20 || unicode >= 0x7F) return -1;
        return ((meta & KeyEvent.META_SHIFT_ON) != 0 ? MOD_SHIFT_BASE : MOD_BASE) + Character.toUpperCase(unicode);
    }
    /** Ctrl+Shift with Up or Down 17/18, Alt alone 19/20, as Apple's ⇧⌘ and ⌥; -1 otherwise. */
    static int arrowChord(int code, int meta) {
        boolean up = code == KeyEvent.KEYCODE_DPAD_UP, down = code == KeyEvent.KEYCODE_DPAD_DOWN;
        if (!up && !down || (meta & KeyEvent.META_META_ON) != 0) return -1;
        boolean ctrl = (meta & KeyEvent.META_CTRL_ON) != 0, shift = (meta & KeyEvent.META_SHIFT_ON) != 0, alt = (meta & KeyEvent.META_ALT_ON) != 0;
        if (ctrl && shift && !alt) return up ? 17 : 18;
        if (alt && !ctrl && !shift) return up ? 19 : 20;
        return -1;
    }
    /** Ctrl+Enter 22 and Ctrl+Shift+Enter 23, as Apple's ⌘↩ and ⇧⌘↩; in an editor Shift+Enter too, 21; -1 otherwise. */
    static int enterChord(int code, int meta, boolean editing) {
        if (code != KeyEvent.KEYCODE_ENTER && code != KeyEvent.KEYCODE_NUMPAD_ENTER
            || (meta & (KeyEvent.META_ALT_ON | KeyEvent.META_META_ON)) != 0) return -1;
        boolean shift = (meta & KeyEvent.META_SHIFT_ON) != 0;
        if ((meta & KeyEvent.META_CTRL_ON) != 0) return shift ? 23 : 22;
        return shift && editing ? 21 : -1;
    }
    /** A key an editor's `keys` map may list, or a chord the page binds, as the core numbers it; -1 otherwise. */
    static int editorKey(int code, int meta, int unicode) {
        boolean shift = (meta & KeyEvent.META_SHIFT_ON) != 0, ctrl = (meta & KeyEvent.META_CTRL_ON) != 0;
        boolean other = (meta & (KeyEvent.META_ALT_ON | KeyEvent.META_META_ON)) != 0;
        if (code == KeyEvent.KEYCODE_TAB) return ctrl || other ? -1 : shift ? 13 : 0;
        int arrow = arrowChord(code, meta);
        if (arrow >= 0) return arrow;
        int enter = enterChord(code, meta, true);
        if (enter >= 0) return enter;
        if (ctrl) return chord(meta, unicode);
        if (shift || other) return -1;
        switch (code) {
            case KeyEvent.KEYCODE_DPAD_UP: return 1;
            case KeyEvent.KEYCODE_DPAD_DOWN: return 2;
            case KeyEvent.KEYCODE_MOVE_HOME: return 5;
            case KeyEvent.KEYCODE_MOVE_END: return 6;
            case KeyEvent.KEYCODE_ESCAPE: return 8;
            case KeyEvent.KEYCODE_PAGE_UP: return 9;
            case KeyEvent.KEYCODE_PAGE_DOWN: return 10;
            case KeyEvent.KEYCODE_DEL: return 12;
            default: return -1;
        }
    }

    /** Microseconds since a monotonic-clock time in nanoseconds; MotionEvent times share it. */
    private static long ageUs(long nanos) { return Math.max(0, (System.nanoTime() - nanos) / 1000); }

    /** A tool type as the core's pointer kind: 0 touch, 1 pen, 2 mouse. */
    static int pointerKind(int tool) {
        return tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER ? 1
            : tool == MotionEvent.TOOL_TYPE_MOUSE ? 2 : 0;
    }

    /** Meta state as the core's modifier bits: 1 shift, 2 alt, 4 meta, 8 ctrl. */
    static int modifiers(int meta) {
        return ((meta & KeyEvent.META_SHIFT_ON) != 0 ? 1 : 0) | ((meta & KeyEvent.META_ALT_ON) != 0 ? 2 : 0)
            | ((meta & KeyEvent.META_META_ON) != 0 ? 4 : 0) | ((meta & KeyEvent.META_CTRL_ON) != 0 ? 8 : 0);
    }

    static boolean hardwareKeyboard(int device, int source, int flags) {
        return device != android.view.KeyCharacterMap.VIRTUAL_KEYBOARD
            && (source & android.view.InputDevice.SOURCE_KEYBOARD) == android.view.InputDevice.SOURCE_KEYBOARD
            && (flags & KeyEvent.FLAG_SOFT_KEYBOARD) == 0;
    }

    private static JSONObject json(String encoded) {
        try { return "null".equals(encoded) ? null : new JSONObject(encoded); }
        catch (org.json.JSONException error) { throw new IllegalStateException("Invalid native reply", error); }
    }

    /** A {@code cursor} wire name as a system pointer icon (API 24+). */
    static int pointerIconType(String name) {
        switch (name) {
            case "pointer": return PointerIcon.TYPE_HAND;
            case "text": return PointerIcon.TYPE_TEXT;
            case "grab": return PointerIcon.TYPE_GRAB;
            case "grabbing": return PointerIcon.TYPE_GRABBING;
            case "crosshair": return PointerIcon.TYPE_CROSSHAIR;
            case "col-resize": return PointerIcon.TYPE_HORIZONTAL_DOUBLE_ARROW;
            case "row-resize": return PointerIcon.TYPE_VERTICAL_DOUBLE_ARROW;
            default: return PointerIcon.TYPE_ARROW;
        }
    }

    private final class UiSurface extends SurfaceView implements com.lingxia.lxapp.FocusReturn {
        private final GpuHighlight.Highlight pressedOverlay = new GpuHighlight.Highlight();
        private final GpuHighlight.Highlight focusOverlay = new GpuHighlight.Highlight();
        private final int slop;
        private android.view.VelocityTracker velocity;
        /** Pointer ids whose down reached the core and that have not ended. */
        private final java.util.HashSet<Integer> tracked = new java.util.HashSet<>();
        /** Remote and media keys whose press the page took. */
        private final java.util.HashSet<Integer> takenDeviceKeys = new java.util.HashSet<>();
        private final android.widget.OverScroller scroller = new android.widget.OverScroller(getContext());
        private String flingRegion;
        private int flingPosition;
        private boolean flingHorizontal;
        private boolean refreshingGesture;
        private int pullingPen = -1;
        private boolean penOverlap;
        private boolean interruptedPull;
        private final Runnable longPress = () -> { if (!destroyed) nativeLongPress(host); };
        private final Choreographer.FrameCallback flingFrame = new Choreographer.FrameCallback() {
            @Override public void doFrame(long time) {
                if (!active || destroyed || flingRegion == null || !scroller.computeScrollOffset()) return;
                int position = flingHorizontal ? scroller.getCurrX() : scroller.getCurrY();
                // The first frame can share the fling's start time and move 0 px; only a scroll the
                // region refuses (an edge) ends the glide.
                if (position != flingPosition) {
                    boolean changed = nativeScrollBy(host, flingRegion, position - flingPosition);
                    flingPosition = position;
                    if (!changed) { scroller.abortAnimation(); flingRegion = null; return; }
                }
                Choreographer.getInstance().postFrameCallback(this);
            }
        };

        UiSurface() {
            super(GpuView.this.getContext());
            slop = ViewConfiguration.get(getContext()).getScaledTouchSlop();
            setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
            setFocusable(true);
            setFocusableInTouchMode(true);
            if (android.os.Build.VERSION.SDK_INT >= 26) {
                setDefaultFocusHighlightEnabled(false);
                setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_YES);
            }
            focusOverlay.setColor(Color.TRANSPARENT);
        }
        JSONObject node(int index) {
            GpuFrame.Node[] nodes = !hasFrame() ? null : frameNodes();
            return nodes == null || index < 0 || index >= nodes.length ? null : nodes[index].json;
        }
        /** Autofill addresses an editor by a virtual id stable across frames. */
        int autofillId(JSONObject node) { return String.valueOf(new GpuFrame.Node(node).identity()).hashCode() & 0x7fffffff; }
        JSONObject editor(int autofillId) {
            GpuFrame.Node[] nodes = !hasFrame() ? null : frameNodes();
            for (int i = 0; nodes != null && i < nodes.length; i++)
                if (nodes[i].input() != null && autofillId(nodes[i].json) == autofillId) return nodes[i].json;
            return null;
        }
        @Override public void onProvideAutofillVirtualStructure(android.view.ViewStructure structure, int flags) {
            if (android.os.Build.VERSION.SDK_INT < 26) return;
            structure.setClassName(getClass().getName());
            GpuFrame.Node[] nodes = !hasFrame() || !active ? null : frameNodes();
            java.util.List<JSONObject> editors = new java.util.ArrayList<>();
            for (int i = 0; nodes != null && i < nodes.length; i++)
                if (GpuIme.editable(nodes[i].json)) editors.add(nodes[i].json);
            int index = structure.addChildCount(editors.size());
            for (JSONObject node : editors) {
                GpuFrame.Input input = new GpuFrame.Node(node).input();
                android.view.ViewStructure child = structure.newChild(index++);
                child.setAutofillId(structure.getAutofillId(), autofillId(node));
                autofillSeen.add(autofillId(node));
                autofillPages.add(GpuView.this);
                child.setClassName("android.widget.EditText");
                child.setAutofillType(View.AUTOFILL_TYPE_TEXT);
                GpuFrame.Edit edit = input.edit();
                String value = edit != null ? edit.text() : input.value();
                if (value == null) value = "";
                child.setAutofillValue(android.view.autofill.AutofillValue.forText(value));
                GpuFrame.Ime ime = input.ime();
                String hint = ime == null || ime.autoComplete() == null ? null : GpuInput.autofillHint(ime.autoComplete());
                if (hint != null) child.setAutofillHints(new String[]{hint});
                child.setInputType(GpuIme.inputType(ime));
                child.setHint(input.placeholder());
                child.setDataIsSensitive(!value.isEmpty());
                Rect rect = bounds(node);
                child.setDimens(rect.left, rect.top, 0, 0, rect.width(), rect.height());
                child.setVisibility(View.VISIBLE);
                child.setEnabled(input.enabled());
            }
        }
        @Override public void autofill(android.util.SparseArray<android.view.autofill.AutofillValue> values) {
            if (android.os.Build.VERSION.SDK_INT < 26 || destroyed || !hasFrame()) return;
            android.view.autofill.AutofillManager autofill = autofillManager();
            java.util.Map<String, String> filled = new java.util.LinkedHashMap<>();
            for (int i = 0; i < values.size(); i++) {
                android.view.autofill.AutofillValue value = values.valueAt(i);
                int id = values.keyAt(i);
                JSONObject node = editor(id);
                if (node == null || value == null || !value.isText()) continue;
                String text = value.getTextValue().toString();
                filled.put(String.valueOf(new GpuFrame.Node(node).identity()), text);
                // Only the focused editor reports its text; a save reads the others from here.
                if (id == autofilled) autofilledText = text;
                if (autofill != null) autofill.notifyValueChanged(this, id, android.view.autofill.AutofillValue.forText(text));
            }
            ime.fill(filled);
        }
        Rect bounds(JSONObject node) {
            GpuFrame.Node n = new GpuFrame.Node(node);
            float[] b = n.visibleBounds();
            return GpuAccessibility.pixels(b != null ? b : n.bounds(), frameScale);
        }
        /** The frame's `feedback` style, chosen by the core for the page's theme. */
        private GpuFrame.FeedbackStyle feedbackStyle() {
            GpuFrame.FeedbackStyle style = !hasFrame() ? null : frame().feedback();
            return style == null ? new GpuFrame.FeedbackStyle(new JSONObject()) : style;
        }
        void showPress(int index) {
            JSONObject node = node(index);
            if (node == null) return;
            pressedOverlay.setColor((int)feedbackStyle().pressOverlay());
            pressedOverlay.setNode(node, frameScale);
            feedback.getOverlay().remove(pressedOverlay);
            feedback.getOverlay().add(pressedOverlay);
        }
        void clearPress() { feedback.getOverlay().remove(pressedOverlay); }
        void showFocusRing(int index) {
            JSONObject node = node(index);
            if (node == null) return;
            focusOverlay.setNode(node, frameScale);
            GpuFrame.FeedbackStyle style = feedbackStyle();
            focusOverlay.setStroke(Math.max(1, Math.round(style.focusRingWidth() * frameScale)), (int)style.focusRing());
            feedback.getOverlay().remove(focusOverlay);
            feedback.getOverlay().add(focusOverlay);
        }
        void clearFocusRing() { feedback.getOverlay().remove(focusOverlay); }
        void clearFeedback() { clearPress(); clearFocusRing(); }
        void armLongPress() { main.removeCallbacks(longPress); main.postDelayed(longPress, ViewConfiguration.getLongPressTimeout()); }
        void disarmLongPress() { main.removeCallbacks(longPress); }
        void fling(String region, boolean horizontal, float speed) {
            flingRegion = region;
            flingHorizontal = horizontal;
            flingPosition = 0;
            if (flingHorizontal) scroller.fling(0, 0, (int)speed, 0, -100000000, 100000000, 0, 0);
            else scroller.fling(0, 0, 0, (int)speed, 0, 0, -100000000, 100000000);
            Choreographer.getInstance().postFrameCallback(flingFrame);
        }
        void stopFling() {
            scroller.abortAnimation();
            Choreographer.getInstance().removeFrameCallback(flingFrame);
            flingRegion = null;
        }
        void cancelRefreshGesture() { cancelRefreshGesture(false); }
        private void cancelRefreshGesture(boolean hold) {
            if (!refreshingGesture && !interruptedPull) return;
            interruptedPull = hold;
            if (refreshingGesture) {
                refreshingGesture = false;
                long now = android.os.SystemClock.uptimeMillis();
                MotionEvent cancel = MotionEvent.obtain(now, now, MotionEvent.ACTION_CANCEL, 0, 0, 0);
                try { if (pullToRefresh != null) pullToRefresh.onTouch(cancel); }
                finally { cancel.recycle(); }
            }
            if (getParent() != null) getParent().requestDisallowInterceptTouchEvent(hold);
        }
        private final GpuMouse mouse = new GpuMouse();
        private boolean middleWeb, middleCaptured;

        private boolean middleMotion(MotionEvent event) {
            if (!event.isFromSource(android.view.InputDevice.SOURCE_MOUSE)) return false;
            int changed = android.os.Build.VERSION.SDK_INT >= 23 ? event.getActionButton() : 0;
            GpuMouse.Route route = mouse.route(event.getActionMasked(), changed, event.getButtonState());
            if (route == GpuMouse.Route.NORMAL) return false;
            if (route == GpuMouse.Route.IGNORE) return true;
            if (route == GpuMouse.Route.PRIMARY_UP) {
                MotionEvent up = MotionEvent.obtain(event);
                up.setAction(MotionEvent.ACTION_UP);
                try { return touch(up); } finally { up.recycle(); }
            }
            int phase = route == GpuMouse.Route.DOWN ? 0 : route == GpuMouse.Route.MOVE ? 1
                : route == GpuMouse.Route.UP ? 2 : 3;
            String hit = phase == 0 && webviews != null ? nativeWebViewAt(host, event.getX(), event.getY()) : null;
            if (phase == 0) middleWeb = hit != null && !hit.isEmpty();
            if (middleWeb && webviews != null) {
                MotionEvent web = MotionEvent.obtain(event);
                web.setAction(phase == 0 ? MotionEvent.ACTION_DOWN : phase == 1 ? MotionEvent.ACTION_MOVE
                    : phase == 2 ? MotionEvent.ACTION_UP : MotionEvent.ACTION_CANCEL);
                try { webviews.dispatchPointer(web, hit, null); } finally { web.recycle(); }
                return true;
            }
            // Mouse and touch devices can both use id zero at the same time.
            int bits = modifiers(event.getMetaState());
            if (phase == 1) {
                for (int h = 0; h < event.getHistorySize(); h++) {
                    long at = event.getHistoricalEventTime(h) * 1_000_000L;
                    nativePointer(host, 1, -1, 2, true, event.getHistoricalX(h), event.getHistoricalY(h),
                        -1, bits, slop, 0, 0, Float.MAX_VALUE, ageUs(at));
                }
            }
            boolean taken = nativePointer(host, phase, -1, 2, true, event.getX(), event.getY(),
                -1, bits, slop, 0, 0, Float.MAX_VALUE, inputAgeUs(event));
            if (phase == 0) middleCaptured = taken;
            if (middleCaptured && phase != 1) getParent().requestDisallowInterceptTouchEvent(phase == 0);
            return true;
        }

        @Override public boolean onTouchEvent(MotionEvent event) {
            String refused = destroyed ? "destroyed" : !active ? "inactive" : nativeInputBlocked(host) ? "session failed" : null;
            if (refused != null) { inputRefused(refused, event); return false; }
            return touchpad(event) || middleMotion(event) || touch(event);
        }
        private boolean touch(MotionEvent event) {
            int action = event.getActionMasked();
            if (action == MotionEvent.ACTION_DOWN) penOverlap = false;
            if (penOverlap && refreshingGesture && pullingPen >= 0) {
                int index = event.findPointerIndex(pullingPen);
                if (index < 0 || action == MotionEvent.ACTION_CANCEL) {
                    cancelRefreshGesture();
                } else if (action == MotionEvent.ACTION_MOVE) {
                    sendPenPull(event, index, MotionEvent.ACTION_MOVE);
                } else if ((action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP)
                        && event.getActionIndex() == index) {
                    sendPenPull(event, index, MotionEvent.ACTION_UP);
                    refreshingGesture = false;
                    if (action == MotionEvent.ACTION_UP) cancelRefreshGesture();
                }
                return true;
            }
            if (interruptedPull && (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL
                    || action == MotionEvent.ACTION_DOWN)) cancelRefreshGesture();
            boolean takeover = false;
            if (action == MotionEvent.ACTION_POINTER_DOWN) {
                boolean pen = false, touch = false;
                for (int i = 0; i < event.getPointerCount(); i++) {
                    int kind = pointerKind(event.getToolType(i));
                    pen |= kind == 1;
                    touch |= kind == 0;
                }
                // No new pull starts during overlap, even after one contact lifts.
                penOverlap |= pen && touch;
                takeover = touch && pointerKind(event.getToolType(event.getActionIndex())) == 1;
                if (penOverlap && refreshingGesture) {
                    // The pull already cancelled its pointer in the core.
                    if (pullingPen >= 0) {
                        interruptedPull = true;
                        if (getParent() != null) getParent().requestDisallowInterceptTouchEvent(true);
                        return true;
                    }
                    cancelRefreshGesture(true);
                }
                if (pen && !takeover && (staticSelection.dragging() || selectionHandles.dragging()
                        || (interruptedPull && tracked.isEmpty()))) return true;
            }
            // Both handle trackers release on POINTER_DOWN. Let the new pen through.
            if (staticSelection.touch(event) && !takeover) {
                cancel();
                getParent().requestDisallowInterceptTouchEvent(staticSelection.dragging());
                return true;
            }
            if (selectionHandles.touch(event) && !takeover) {
                cancel();
                getParent().requestDisallowInterceptTouchEvent(selectionHandles.dragging());
                return true;
            }
            if (action == MotionEvent.ACTION_DOWN) {
                refreshingGesture = false;
                // A finger on a device that also has a mouse leaves no hover behind.
                if (event.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER) nativeHover(host, false, 0, 0);
            }
            String webHit = action == MotionEvent.ACTION_DOWN
                ? nativeWebViewAt(host, event.getX(), event.getY())
                : null;
            int web = webviews == null ? GpuWebLayer.PAGE : webviews.dispatchPointer(event, webHit, () -> {
                if (ime.isActive()) ime.clear(true);
            });
            if (web == GpuWebLayer.WEB) return true;
            if (web == GpuWebLayer.HANDED_OFF) {
                // The web page cannot scroll this drag: the View page takes it from its down.
                MotionEvent down = webviews.handedOffDown(event);
                try { pagePointer(down, MotionEvent.ACTION_DOWN); } finally { down.recycle(); }
            }
            return pagePointer(event, action);
        }
        // The pull helper reads raw coordinates and resets on a multi-pointer event.
        private void sendPenPull(MotionEvent event, int index, int action) {
            if (pullToRefresh == null) return;
            MotionEvent.PointerProperties pen = new MotionEvent.PointerProperties();
            MotionEvent.PointerCoords point = new MotionEvent.PointerCoords();
            event.getPointerProperties(index, pen);
            event.getPointerCoords(index, point);
            float dx = event.getRawX() - event.getX(), dy = event.getRawY() - event.getY();
            point.x += dx;
            point.y += dy;
            MotionEvent single = MotionEvent.obtain(event.getDownTime(), event.getEventTime(), action, 1,
                    new MotionEvent.PointerProperties[]{pen}, new MotionEvent.PointerCoords[]{point},
                    event.getMetaState(), event.getButtonState(), event.getXPrecision(), event.getYPrecision(),
                    event.getDeviceId(), event.getEdgeFlags(), event.getSource(), event.getFlags());
            single.offsetLocation(-dx, -dy);
            try { pullToRefresh.onTouch(single); } finally { single.recycle(); }
        }
        private boolean pagePointer(MotionEvent event, int action) {
            boolean refreshConsumed = !penOverlap && pullToRefresh != null && pullToRefresh.onTouch(event);
            if (refreshConsumed || refreshingGesture) {
                if (!refreshingGesture) {
                    cancel();
                    refreshingGesture = true;
                    pullingPen = pointerKind(event.getToolType(0)) == 1 ? event.getPointerId(0) : -1;
                }
                if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) refreshingGesture = false;
                return true;
            }
            if (action == MotionEvent.ACTION_DOWN) {
                if (velocity != null) velocity.recycle();
                velocity = android.view.VelocityTracker.obtain();
                tracked.clear();
            }
            if (velocity != null) velocity.addMovement(event);
            nativeInputAge(host, inputAgeUs(event));
            ViewConfiguration configuration = ViewConfiguration.get(getContext());
            float minFling = configuration.getScaledMinimumFlingVelocity();
            boolean handled = true;
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                case MotionEvent.ACTION_POINTER_DOWN: {
                    int index = event.getActionIndex();
                    tracked.add(event.getPointerId(index));
                    handled = sendPointer(event, index, 0, 0, 0, minFling);
                    if (action == MotionEvent.ACTION_DOWN && !handled) {
                        Log.i("LingXia.UI", "VIEW_INPUT: touch at " + Math.round(event.getX()) + "," + Math.round(event.getY())
                            + " hit nothing that takes it worker=" + worker);
                    }
                    break;
                }
                case MotionEvent.ACTION_MOVE:
                    // Every batched sample of every tracked pointer, oldest first; the core coalesces them.
                    for (int h = 0; h < event.getHistorySize(); h++)
                        for (int i = 0; i < event.getPointerCount(); i++)
                            if (tracked.contains(event.getPointerId(i))) sendSample(event, i, h, minFling);
                    for (int i = 0; i < event.getPointerCount(); i++)
                        if (tracked.contains(event.getPointerId(i))) sendPointer(event, i, 1, 0, 0, minFling);
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP: {
                    int index = event.getActionIndex(), id = event.getPointerId(index);
                    if (!tracked.remove(id)) break;
                    float vx = 0, vy = 0;
                    if (velocity != null) {
                        velocity.computeCurrentVelocity(1000, configuration.getScaledMaximumFlingVelocity());
                        vx = velocity.getXVelocity(id); vy = velocity.getYVelocity(id);
                    }
                    sendPointer(event, index, 2, vx, vy, minFling);
                    break;
                }
                case MotionEvent.ACTION_CANCEL:
                    for (int i = 0; i < event.getPointerCount(); i++)
                        if (tracked.remove(event.getPointerId(i))) sendPointer(event, i, 3, 0, 0, minFling);
                    // A pointer this event no longer lists still ends.
                    for (int id : tracked) nativePointer(host, 3, id, 0, false, 0, 0, -1, 0, slop, 0, 0, minFling, -1);
                    tracked.clear();
                    break;
                default: break;
            }
            if ((action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) && velocity != null) {
                velocity.recycle(); velocity = null;
            }
            if (action == MotionEvent.ACTION_DOWN && !handled) return pullToRefresh != null;
            return true;
        }
        private boolean sendPointer(MotionEvent event, int index, int phase, float vx, float vy, float minFling) {
            int kind = pointerKind(event.getToolType(index));
            float pressure = kind == 1 ? Math.max(0f, Math.min(1f, event.getPressure(index))) : -1f;
            long at = android.os.Build.VERSION.SDK_INT >= 34 ? event.getEventTimeNanos() : event.getEventTime() * 1_000_000L;
            return nativePointer(host, phase, event.getPointerId(index), kind, false, event.getX(index), event.getY(index),
                pressure, modifiers(event.getMetaState()), slop, vx, vy, minFling, ageUs(at));
        }
        /** Batched sample {@code h} of pointer {@code index}, as a move with its own time and pressure. */
        private void sendSample(MotionEvent event, int index, int h, float minFling) {
            int kind = pointerKind(event.getToolType(index));
            float pressure = kind == 1 ? Math.max(0f, Math.min(1f, event.getHistoricalPressure(index, h))) : -1f;
            long at = android.os.Build.VERSION.SDK_INT >= 34
                ? event.getHistoricalEventTimeNanos(h) : event.getHistoricalEventTime(h) * 1_000_000L;
            nativePointer(host, 1, event.getPointerId(index), kind, false, event.getHistoricalX(index, h), event.getHistoricalY(index, h),
                pressure, modifiers(event.getMetaState()), slop, 0, 0, minFling, ageUs(at));
        }
        // The touchpad gesture in progress: 0 none, 1 two-finger scroll, 2 pinch.
        private int touchpadGesture;
        private boolean touchpadPinchOpen;
        private float touchpadX, touchpadY;
        /**
         * UNVERIFIED on a device. API 34 delivers a touchpad's two-finger scroll and pinch as classified
         * fake-finger streams; they go to the wheel and the pinch instead of reading as finger drags.
         */
        private boolean touchpad(MotionEvent event) {
            if (android.os.Build.VERSION.SDK_INT < 34) return false;
            int action = event.getActionMasked();
            if (action == MotionEvent.ACTION_DOWN) {
                int classification = event.getClassification();
                touchpadGesture = classification == MotionEvent.CLASSIFICATION_TWO_FINGER_SWIPE ? 1
                    : classification == MotionEvent.CLASSIFICATION_PINCH ? 2 : 0;
            }
            if (touchpadGesture == 0) return false;
            int modifiers = modifiers(event.getMetaState());
            nativeInputAge(host, inputAgeUs(event));
            boolean ends = action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL;
            if (touchpadGesture == 1) {
                float x = event.getX(0), y = event.getY(0);
                // The fake finger moves with the fingers, as the core's precise sign wants the content to.
                if (action == MotionEvent.ACTION_DOWN) nativeWheel(host, x, y, 0, 0, true, 1, modifiers);
                else if (action == MotionEvent.ACTION_MOVE) nativeWheel(host, x, y, x - touchpadX, y - touchpadY, true, 2, modifiers);
                else if (ends) nativeWheel(host, x, y, 0, 0, true, 3, modifiers);
                touchpadX = x; touchpadY = y;
            } else {
                float x = 0, y = 0;
                for (int i = 0; i < event.getPointerCount(); i++) { x += event.getX(i); y += event.getY(i); }
                x /= event.getPointerCount(); y /= event.getPointerCount();
                if (action == MotionEvent.ACTION_DOWN) {
                    touchpadPinchOpen = true;
                    nativeMagnify(host, x, y, 1, 1);
                } else if (action == MotionEvent.ACTION_MOVE && touchpadPinchOpen) {
                    float factor = event.getAxisValue(MotionEvent.AXIS_GESTURE_PINCH_SCALE_FACTOR);
                    nativeMagnify(host, x, y, factor > 0 ? factor : 1, 2);
                } else if ((action == MotionEvent.ACTION_POINTER_UP || ends) && touchpadPinchOpen) {
                    touchpadPinchOpen = false;
                    nativeMagnify(host, x, y, 1, 3);
                }
            }
            if (ends) touchpadGesture = 0;
            return true;
        }
        @Override public boolean onGenericMotionEvent(MotionEvent event) {
            if (!destroyed && active && !nativeInputBlocked(host) && middleMotion(event)) return true;
            if (event.getActionMasked() != MotionEvent.ACTION_SCROLL
                || !event.isFromSource(android.view.InputDevice.SOURCE_CLASS_POINTER)
                || destroyed || !active || nativeInputBlocked(host)) return super.onGenericMotionEvent(event);
            // The core takes positive as scrolling toward the top and the left; AXIS_HSCROLL is positive scrolling right.
            float dy = event.getAxisValue(MotionEvent.AXIS_VSCROLL);
            float dx = -event.getAxisValue(MotionEvent.AXIS_HSCROLL);
            if (dx == 0 && dy == 0) return super.onGenericMotionEvent(event);
            nativeInputAge(host, inputAgeUs(event));
            return nativeWheel(host, event.getX(), event.getY(), dx, dy, false, 0, modifiers(event.getMetaState()))
                || super.onGenericMotionEvent(event);
        }
        /** Pointers dropped before the core would otherwise vanish without a trace. */
        private void inputRefused(String reason, MotionEvent event) {
            long now = android.os.SystemClock.uptimeMillis();
            // Every refused touch start shows; the moves of one only once a second.
            if (event.getActionMasked() != MotionEvent.ACTION_DOWN && now - refusedInputLoggedAt < 1000) return;
            refusedInputLoggedAt = now;
            Log.w("LingXia.UI", "VIEW_INPUT: pointer refused before core worker=" + worker + " reason=" + reason
                + " action=" + MotionEvent.actionToString(event.getActionMasked())
                + " at " + Math.round(event.getX()) + "," + Math.round(event.getY()));
        }
        @Override public boolean performClick() { super.performClick(); return true; }
        /** A drop whose copies are still being made: its target keeps the drag-over look meanwhile. */
        private boolean fileDropPending;
        // Files dragged from another app: the `onDrop` element under the drag takes them as copies.
        @Override public boolean onDragEvent(android.view.DragEvent event) {
            switch (event.getAction()) {
                case android.view.DragEvent.ACTION_DRAG_STARTED:
                    return !destroyed && carriesFiles(event.getClipDescription());
                case android.view.DragEvent.ACTION_DRAG_ENTERED:
                case android.view.DragEvent.ACTION_DRAG_LOCATION:
                    return fileDrag(event.getX(), event.getY());
                case android.view.DragEvent.ACTION_DRAG_EXITED:
                    if (!destroyed) nativeFileDrag(host, false, 0, 0);
                    return true;
                case android.view.DragEvent.ACTION_DROP:
                    return fileDrop(event);
                case android.view.DragEvent.ACTION_DRAG_ENDED:
                    if (!destroyed && !fileDropPending) nativeFileDrag(host, false, 0, 0);
                    return true;
                default:
                    return false;
            }
        }
        private boolean fileDrag(float x, float y) {
            if (destroyed) return false;
            // Blocked mid-drag: the target it lit stops looking like one.
            return nativeFileDrag(host, active && !nativeInputBlocked(host), x, y);
        }
        private boolean fileDrop(android.view.DragEvent event) {
            final float x = event.getX(), y = event.getY();
            android.net.Uri[] uris = droppedFiles(event.getClipData());
            if (uris == null || !fileDrag(x, y)) {
                if (!destroyed) nativeFileDrag(host, false, 0, 0);
                return false;
            }
            // Another app's content URIs are readable only while its permissions are held.
            Runnable release = null;
            if (android.os.Build.VERSION.SDK_INT >= 24) {
                android.app.Activity activity = windowActivity();
                android.view.DragAndDropPermissions held = activity == null ? null : activity.requestDragAndDropPermissions(event);
                if (held != null) release = held::release;
            }
            fileDropPending = true;
            importFiles(uris, release, (files, omitted) -> {
                fileDropPending = false;
                nativeFileDrop(host, x, y, dropJson(files, omitted));
            });
            return true;
        }
        @Override public boolean onCheckIsTextEditor() { return ime != null && ime.hasFocus(); }
        @Override public android.view.inputmethod.InputConnection onCreateInputConnection(android.view.inputmethod.EditorInfo info) {
            return ime == null ? null : ime.create(info);
        }
        private final GpuSpaceKey space = new GpuSpaceKey();
        private long composingSpace = -1;

        private boolean hardwareSpace(int code, KeyEvent event) {
            return code == KeyEvent.KEYCODE_SPACE
                && hardwareKeyboard(event.getDeviceId(), event.getSource(), event.getFlags());
        }
        @Override public boolean onKeyPreIme(int code, KeyEvent event) {
            if (!destroyed && ime != null && hardwareSpace(code, event)) {
                // Let the IME see down first, including a full-width Space outside composition.
                if (event.getAction() == KeyEvent.ACTION_DOWN && event.getRepeatCount() == 0) {
                    composingSpace = ime.composing() ? event.getDownTime() : -1;
                    space.pressed();
                }
                if (event.getAction() == KeyEvent.ACTION_UP && space.releasedEarly()) return onKeyUp(code, event);
            }
            return super.onKeyPreIme(code, event);
        }
        @Override public boolean onKeyDown(int keyCode, KeyEvent event) {
            if (destroyed || nativeInputBlocked(host)) return super.onKeyDown(keyCode, event);
            // Ahead of the input method, which has no use for them; one not taken reaches the system's media session.
            int device = deviceKey(keyCode);
            if (device >= 0) {
                boolean taken = nativeKey(host, device, false, event.getRepeatCount() > 0);
                if (taken) takenDeviceKeys.add(keyCode); else takenDeviceKeys.remove(keyCode);
                return taken || super.onKeyDown(keyCode, event);
            }
            if (hardwareSpace(keyCode, event)) {
                boolean repeat = event.getRepeatCount() > 0;
                if (repeat && space.late(event.getDownTime())) return true;
                if (event.getDownTime() != composingSpace && !ime.composing()
                        && event.getUnicodeChar(0) == ' ' && event.getUnicodeChar() != 0x3000) {
                    int bits = modifiers(event.getMetaState());
                    boolean taken;
                    if (ime.waits()) {
                        KeyEvent copy = new KeyEvent(event);
                        taken = ime.hold(keyCode, repeat, () -> {
                            if (!destroyed && isFocused() && !ime.spaceDown(repeat, bits))
                                press(keyCode, copy, false);
                        });
                    } else taken = ime.spaceDown(repeat, bits);
                    if (space.returned(taken, event.getDownTime())) ime.spaceUp();
                    if (taken) return true;
                } else if (!repeat) space.returned(false, event.getDownTime());
            }
            // System keys, a modifier alone and a remote's OK type nothing.
            boolean types = !event.isSystem() && !KeyEvent.isModifierKey(keyCode) && keyCode != KeyEvent.KEYCODE_DPAD_CENTER;
            if (types && ime.waits() && ime.hold(keyCode, event.getRepeatCount() > 0, () -> {
                // Another view may have the keyboard by then.
                if (!destroyed && isFocused()) press(keyCode, event, false);
            })) return true;
            return press(keyCode, event, false) || super.onKeyDown(keyCode, event);
        }
        /** {@code offered}: the page heard the key before and let it pass. */
        private boolean press(int keyCode, KeyEvent event, boolean offered) {
            int meta = event.getMetaState(), unshifted = event.getUnicodeChar(0);
            if (ime.hasFocus()) {
                // The editor's `keys` and the page's key commands come before the input method.
                int code = offered ? -1 : editorKey(keyCode, meta, unshifted);
                if (code >= 0 && nativeEditorKey(host, code, event.getRepeatCount() > 0)) {
                    ime.offered(() -> press(keyCode, event, true));
                    return true;
                }
                if (keyCode != KeyEvent.KEYCODE_TAB) return ime.key(event);
                ime.clear(true);
            }
            int chord = chord(meta, unshifted);
            if (chord < 0) chord = enterChord(keyCode, meta, false);
            if (chord < 0) chord = arrowChord(keyCode, meta);
            if (chord >= 0) return nativeKey(host, chord, false, event.getRepeatCount() > 0);
            int key = key(keyCode, event.getUnicodeChar(0));
            // Ctrl+Home and Ctrl+End reach a grid's ends.
            if (event.isCtrlPressed() && (key == 5 || key == 6)) key += 10;
            if (key >= 0 && nativeKey(host, key, event.isShiftPressed(), event.getRepeatCount() > 0)) {
                if (keyCode == KeyEvent.KEYCODE_MENU || keyCode == KeyEvent.KEYCODE_DPAD_CENTER) takenDeviceKeys.add(keyCode);
                return true;
            }
            return false;
        }
        /** The release of a key the page took is the page's too, so the system never sees half a press. */
        @Override public boolean onKeyUp(int keyCode, KeyEvent event) {
            if (ime != null && hardwareSpace(keyCode, event)) {
                composingSpace = -1;
                // A canceled up also releases the physical key.
                if (space.released()) {
                    ime.spaceUp();
                    return true;
                }
            }
            if (ime != null) ime.keyUp(keyCode);
            if (!takenDeviceKeys.remove(keyCode)) return super.onKeyUp(keyCode, event);
            if (keyCode == KeyEvent.KEYCODE_DPAD_CENTER && !destroyed) nativeKey(host, CONFIRM_UP, false, false);
            return true;
        }
        @Override public boolean onKeyShortcut(int keyCode, KeyEvent event) {
            if (destroyed || nativeInputBlocked(host)) return super.onKeyShortcut(keyCode, event);
            return ime.hasFocus() ? ime.key(event) : super.onKeyShortcut(keyCode, event);
        }
        @Override protected void onFocusChanged(boolean focused, int direction, Rect previouslyFocusedRect) {
            super.onFocusChanged(focused, direction, previouslyFocusedRect);
            if (destroyed) return;
            if (!focused) { nativeFocusLeft(host); if (ime != null) { ime.endSpace(true); ime.leave(); } }
            else if (!isInTouchMode() && (ime == null || !ime.isActive()))
                nativeFocusEntered(host, direction == View.FOCUS_BACKWARD || direction == View.FOCUS_UP);
        }
        @Override public void returnFocus() {
            if (destroyed) return;
            // First, so that focus without touch goes to this editor and not to the next control.
            if (active && hasFrame()) ime.comeBack(GpuView.this.frame().generation());
            requestFocus();
        }
        @Override public boolean dispatchHoverEvent(MotionEvent event) {
            if (!destroyed && active && mouse.middle() && middleMotion(event)) return true;
            android.view.accessibility.AccessibilityManager manager = (android.view.accessibility.AccessibilityManager)getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
            if (!active || destroyed || manager == null || !manager.isEnabled() || !manager.isTouchExplorationEnabled()) {
                if (!destroyed) { nativeExplore(host, false, 0, 0); hover(event); }
                return super.dispatchHoverEvent(event);
            }
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_HOVER_ENTER:
                case MotionEvent.ACTION_HOVER_MOVE: return nativeExplore(host, true, event.getX(), event.getY());
                case MotionEvent.ACTION_HOVER_EXIT: nativeExplore(host, false, 0, 0); return true;
                default: return false;
            }
        }
        // A mouse or stylus over the page drives `hover:`. A press sends HOVER_EXIT with its button down: no leave.
        private void hover(MotionEvent event) {
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_HOVER_ENTER:
                case MotionEvent.ACTION_HOVER_MOVE: nativeHover(host, active, event.getX(), event.getY()); break;
                case MotionEvent.ACTION_HOVER_EXIT: if (event.getButtonState() == 0) nativeHover(host, false, 0, 0); break;
                default: break;
            }
        }
        boolean accessibilityEnabled() {
            android.view.accessibility.AccessibilityManager manager = (android.view.accessibility.AccessibilityManager)getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
            return getParent() != null && manager != null && manager.isEnabled();
        }
        AccessibilityEvent event(int id, int type) {
            AccessibilityEvent event = AccessibilityEvent.obtain(type);
            // Virtual descendants must be invalidated, not only the host node.
            if (type == AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED) event.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
            event.setSource(this, id); event.setPackageName(getContext().getPackageName());
            return event;
        }
        void send(AccessibilityEvent event) { getParent().requestSendAccessibilityEvent(this, event); }
        private final int[] EVENTS = {AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED,
            AccessibilityEvent.TYPE_VIEW_FOCUSED, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT,
            AccessibilityEvent.TYPE_VIEW_SELECTED, AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED};
        /** Translate a core accessibility event into an Android event. */
        void announce(int kind, int id) {
            if (!accessibilityEnabled() || kind < 0 || kind >= EVENTS.length) return;
            send(event(kind == 6 ? View.NO_ID : id, EVENTS[kind]));
        }
        @Override public AccessibilityNodeProvider getAccessibilityNodeProvider() {
            return new AccessibilityNodeProvider() {
                private JSONObject roots() { return destroyed ? null : json(nativeSemanticRoots(host)); }
                private JSONObject semantic(int id) { return destroyed ? null : json(nativeSemanticNode(host, id)); }
                @Override public AccessibilityNodeInfo findFocus(int focus) {
                    if (!active || destroyed) return null;
                    JSONObject roots = roots();
                    if (roots == null) return null;
                    String key = focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY ? "accessibilityFocus"
                        : focus == AccessibilityNodeInfo.FOCUS_INPUT ? "inputFocus" : null;
                    if (key == null || roots.isNull(key)) return null;
                    return createAccessibilityNodeInfo(roots.optInt(key));
                }
                @Override public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
                    if (destroyed) return null;
                    if (id == View.NO_ID) {
                        AccessibilityNodeInfo root = AccessibilityNodeInfo.obtain(UiSurface.this);
                        onInitializeAccessibilityNodeInfo(root);
                        JSONObject roots = active ? roots() : null;
                        long[] children = roots == null ? null : new GpuFrame.SemanticRoots(roots).roots();
                        for (int i = 0; children != null && i < children.length; i++) root.addChild(UiSurface.this, (int) children[i]);
                        return root;
                    }
                    JSONObject node = semantic(id);
                    if (node == null) return null;
                    GpuFrame.SemanticNode semanticNode = new GpuFrame.SemanticNode(node);
                    Long parentId = semanticNode.parent();
                    JSONObject parent = parentId == null ? null : semantic(parentId.intValue());
                    JSONObject roots = roots();
                    Long accessibilityFocus = roots == null ? null : new GpuFrame.SemanticRoots(roots).accessibilityFocus();
                    boolean focused = accessibilityFocus != null && accessibilityFocus == id;
                    AccessibilityNodeInfo info = AccessibilityNodeInfo.obtain();
                    info.setSource(UiSurface.this, id);
                    GpuAccessibility.populate(info, UiSurface.this, node, parent, frameScale, focused, getContext().getPackageName());
                    if (!active) info.setVisibleToUser(false);
                    return info;
                }
                @Override public boolean performAction(int id, int action, Bundle args) {
                    if (!active || destroyed) return false;
                    int shared = GpuAccessibility.action(action);
                    if (shared < 0) return false;
                    double number = 0; String argument = "";
                    if (shared == GpuAccessibility.PROGRESS) {
                        if (args == null || !args.containsKey(AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE)) return false;
                        number = args.getFloat(AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE, Float.NaN);
                    } else if (shared == GpuAccessibility.SET_TEXT) {
                        CharSequence value = args == null ? null : args.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
                        argument = value == null ? "" : value.toString();
                    } else if (shared == GpuAccessibility.SET_SELECTION) {
                        number = args == null ? -1 : args.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, -1);
                        argument = String.valueOf(args == null ? -1 : args.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, -1));
                    } else if (shared == GpuAccessibility.CUSTOM) {
                        number = action - GpuAccessibility.CUSTOM_ACTION;
                    } else if (shared == GpuAccessibility.PASTE) {
                        argument = GpuInputConnection.clipboardText(
                            (android.content.ClipboardManager)getContext().getSystemService(Context.CLIPBOARD_SERVICE));
                        if (argument == null || !GpuInputConnection.validText(argument)) return false;
                    }
                    return nativeAccessibility(host, id, shared, number, argument);
                }
            };
        }
    }
}
