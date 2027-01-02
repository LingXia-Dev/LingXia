package com.lingxia.lxapp;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.widget.FrameLayout;
import com.lingxia.app.Lingxia;
import com.lingxia.view.GpuView;
import java.util.HashMap;

/** SDK-owned page shell. The registry is confined to the main thread. */
public final class GpuPage extends FrameLayout {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final HashMap<Long, GpuPage> PAGES = new HashMap<>();
    private static native void created(long token, GpuPage page, String error);
    /** A presented frame; true once the page took it as its first, so reports stop until the next connection. */
    private static native boolean presented(long token, long generation);
    private static native boolean restart(long token, long generation);
    private static native boolean canGoBack(long token);
    private static native boolean goBack(long token);
    private static native void automationReply(long replyId, String reply);
    private static native android.view.View embeddedWebView(long token, String webId);
    private static final String INACTIVE = "{\"error\":\"page is not active: the GPU page was disposed\"}";
    private final String appId, path, webTag, pageInstanceId;
    private final GpuView content;
    private boolean reported;
    private boolean frameReported, frameWaitLogged;
    /** Bumped by each module load: a park deferred behind the outgoing transition is stale after one. */
    private int loads;

    private GpuPage(Context context, long token, String appId, String worker, String path, String webTag, String pageInstanceId, String source, boolean logic) {
        super(context);
        this.appId = appId; this.path = path; this.webTag = webTag; this.pageInstanceId = pageInstanceId;
        GpuView candidate = null;
        try {
            candidate = new GpuView(context, source, worker, token, new GpuView.Listener() {
                public void onLoaded() {
                    if (!reported) { reported = true; created(token, GpuPage.this, null); }
                }
                public void onFrame() {
                    if (frameReported) return;
                    frameReported = presented(token, content.getConnectionGeneration());
                    if (frameReported) {
                        GpuOverlays.prewarm();
                        java.util.ArrayList<Runnable> waiters = new java.util.ArrayList<>(presentedWaiters);
                        presentedWaiters.clear();
                        for (Runnable waiter : waiters) waiter.run();
                    } else if (!frameWaitLogged) {
                        frameWaitLogged = true;
                        android.util.Log.d("LingXia.Nav", "first frame of " + webTag + " not its current view's; reporting the next");
                    }
                }
                public boolean onRestart(long generation) { return restart(token, generation); }
                public boolean canGoBack() { return GpuPage.canGoBack(token); }
                public boolean onBack() { return goBack(token); }
                public void onChrome(GpuView.Chrome chrome) {
                    if (chromeListener != null) chromeListener.accept(GpuPage.this, chrome);
                }
                public void onTopLayer(boolean modal) {
                    topLayer = modal;
                    if (topLayerListener != null) topLayerListener.accept(GpuPage.this, modal);
                }
                public void onVideoFullscreen(boolean on) {
                    videoFullscreen = on;
                    if (videoFullscreenListener != null) videoFullscreenListener.accept(GpuPage.this, on);
                }
                public void onChromeSnapshot(long generation) {
                    if (chromeSnapshotListener != null) chromeSnapshotListener.accept(GpuPage.this, generation);
                }
                // A View that fails shows recovery (Retry, Back): the page exists and stays.
                public void onError(Throwable error) {
                    if (!reported) { reported = true; created(token, GpuPage.this, null); }
                }
            }, logic);
            candidate.setWebViewResolver(webId -> embeddedWebView(token, webId));
            candidate.pause();
            addView(candidate, new FrameLayout.LayoutParams(-1, -1));
            content = candidate;
        } catch (Throwable error) {
            if (candidate != null) candidate.dispose();
            throw error;
        }
    }

    /** Hears a value this page reports; java.util.function needs API 24. */
    public interface Listener<T> { void accept(GpuPage page, T value); }

    /** Its tree carries the activity's scheme, which is the main lxapp's; the page keeps its own. */
    @Override public void dispatchConfigurationChanged(android.content.res.Configuration configuration) {
        super.dispatchConfigurationChanged(LxApp.inSchemeOf(appId, configuration));
    }

    /** Made on the application's context, it takes the configuration of the tree it joins before its first frame there. */
    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        if (getParent() instanceof android.view.View)
            dispatchConfigurationChanged(((android.view.View) getParent()).getResources().getConfiguration());
    }

    private Listener<GpuView.Chrome> chromeListener;
    private Listener<Boolean> topLayerListener;
    private boolean topLayer;
    /** Whoever shows this page lifts it above its bars while a dialog is open. */
    public void setTopLayerListener(Listener<Boolean> listener) { topLayerListener = listener; }
    public boolean hasTopLayer() { return topLayer; }
    /** Its topmost dialog or light-dismiss popover closes, and takes the back. */
    public boolean closeRequest() { return content.closeRequest(); }
    private Listener<Boolean> videoFullscreenListener;
    private boolean videoFullscreen;
    /** Whoever shows this page gives it the whole window while a player is full screen. */
    public void setVideoFullscreenListener(Listener<Boolean> listener) { videoFullscreenListener = listener; }
    public boolean hasVideoFullscreen() { return videoFullscreen; }
    private Listener<Long> chromeSnapshotListener;
    /** Whoever shows this page hears which bar snapshots a frame on screen draws. */
    public void setChromeSnapshotListener(Listener<Long> listener) { chromeSnapshotListener = listener; }
    /** Hand the page a bar to draw under its open top layer; see {@link GpuView#chromeSnapshot}. */
    public long chromeSnapshot(int edge, android.graphics.Bitmap bar, float x, float y) { return content.chromeSnapshot(edge, bar, x, y); }
    public void declineChromeSnapshot() { content.declineChromeSnapshot(); }
    /** Whoever shows this page applies its chrome; it may arrive before the page is current. */
    public void setChromeListener(Listener<GpuView.Chrome> listener) { chromeListener = listener; }
    /** The chrome this page last asked for, or null before its first frame. */
    public GpuView.Chrome getChrome() { return content.getChrome(); }
    public void transition(int kind, float x) { content.transition(kind, x); }

    public String getAppId() { return appId; }
    public String getCurrentPath() { return path; }
    public String getWebTag() { return webTag; }
    public String getPageInstanceId() { return pageInstanceId; }
    public void setChromeInsets(int left, int top, int right, int bottom) {
        content.setChromeInsets(left, top, right, bottom);
    }
    public void setTabBarShape(float[] shape, boolean solid) { content.setTabBarShape(shape, solid); }
    public void setPullToRefresh(GpuView.PullToRefresh callback) { content.setPullToRefresh(callback); }
    public void clearPullToRefresh(GpuView.PullToRefresh callback) { content.clearPullToRefresh(callback); }
    @Override public boolean canScrollVertically(int direction) { return content.canScrollVertically(direction); }
    public void resume() { content.resume(); }
    public void stage() { content.stage(); }
    public void pause() { content.pause(); }
    public void freeze() { content.freeze(); }
    public void capturePreview(androidx.core.util.Consumer<android.graphics.Bitmap> completed) { content.captureFrame(completed); }
    public void captureReadyPreview(androidx.core.util.Consumer<android.graphics.Bitmap> completed) { content.captureFrameWhenReady(completed); }
    public void afterNextPresentation(androidx.core.util.Consumer<Boolean> completed) { content.afterNextPresentation(completed); }
    public void revealOnFirstFrame(Runnable then) { content.revealOnFirstFrame(then); }
    public void afterCurrentFrame(androidx.core.util.Consumer<Boolean> completed) { content.afterCurrentFrame(completed); }
    public boolean hasLiveFrame() { return content.hasLiveFrame(); }
    private final java.util.ArrayList<Runnable> presentedWaiters = new java.util.ArrayList<>();
    /** Run {@code then} once a frame of this page's current view is on screen; at once if one is. */
    public void whenPresented(Runnable then) {
        if (frameReported) then.run(); else presentedWaiters.add(then);
    }

    /** {@code worker} keys the View worker; pages of one app session share it. */
    public static void create(long token, String appId, String worker, String path, String webTag, String pageInstanceId, String source, boolean logic) {
        MAIN.post(() -> {
            try {
                Context context = Lingxia.applicationContext();
                if (context == null) throw new IllegalStateException("SDK context unavailable");
                PAGES.put(token, new GpuPage(context, token, appId, worker, path, webTag, pageInstanceId, source, logic));
            } catch (Throwable error) { created(token, null, error.toString()); }
        });
    }

    /** Main thread: page {@code token}'s drawn content, or null. */
    static android.view.View contentOf(long token) {
        GpuPage page = PAGES.get(token);
        return page == null ? null : page.content;
    }
    public static void connect(long token, long generation) {
        MAIN.post(() -> { GpuPage page = PAGES.get(token); if (page != null) { page.frameReported = false; page.frameWaitLogged = false; page.content.connect(generation); } });
    }
    public static void requestLeave(long token, long generation, String reason) {
        MAIN.post(() -> { GpuPage page = PAGES.get(token); if (page != null) page.content.requestLeave(generation, reason); });
    }

    /** Automation runs on the main thread, after the frames already posted there. */
    public static void automate(long token, String request, long replyId) {
        MAIN.post(() -> {
            GpuPage page = PAGES.get(token);
            automate(page == null ? null : page.content, request, replyId);
        });
    }

    /** Main thread: automation for {@code content}, a page or a window overlay; null is gone. */
    static void automate(GpuView content, String request, long replyId) {
        if (content == null) { automationReply(replyId, INACTIVE); return; }
        String op;
        boolean allowNotReady;
        try {
            org.json.JSONObject parsed = new org.json.JSONObject(request);
            op = parsed.optString("op");
            allowNotReady = parsed.optBoolean("allowNotReady", false);
        } catch (org.json.JSONException error) { automationReply(replyId, "{\"error\":\"E_NOT_SUPPORTED: malformed automation request\"}"); return; }
        if (!"screenshot".equals(op)) { automationReply(replyId, content.automate(request)); return; }
        // Web views draw into the frame live: one that has not drawn yet fails the capture,
        // which the automation side retries, unless the caller takes its blank box.
        String ready = content.automate("{\"op\":\"webCaptureReady\",\"allowNotReady\":" + allowNotReady + "}");
        if (ready.contains("\"error\"")) { automationReply(replyId, ready); return; }
        content.captureFrameWhenReady(frame -> {
            if (frame == null) { automationReply(replyId, "{\"error\":\"E_PAGE_NOT_READY: no presented frame\"}"); return; }
            java.io.ByteArrayOutputStream png = new java.io.ByteArrayOutputStream();
            frame.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, png);
            frame.recycle();
            try {
                org.json.JSONObject value = new org.json.JSONObject()
                    .put("png", android.util.Base64.encodeToString(png.toByteArray(), android.util.Base64.NO_WRAP));
                automationReply(replyId, new org.json.JSONObject().put("value", value).toString());
            } catch (org.json.JSONException error) { throw new IllegalStateException(error); }
        });
    }

    public static void retainSurface(long token, boolean retained) {
        MAIN.post(() -> { GpuPage page = PAGES.get(token); if (page != null) page.content.setSurfaceRetained(retained); });
    }

    public static void updateEnvironment(long token, String update) {
        MAIN.post(() -> { GpuPage page = PAGES.get(token); if (page != null) page.content.updateEnvironment(update); });
    }

    public static void syncWebViews(long token, String mountsJson) {
        MAIN.post(() -> { GpuPage page = PAGES.get(token); if (page != null) page.content.syncWebViews(mountsJson); });
    }

    public static void reload(long token, String source) {
        MAIN.post(() -> {
            GpuPage page = PAGES.get(token);
            if (page != null) { page.loads++; page.frameReported = false; page.frameWaitLogged = false; page.content.reload(source); }
        });
    }

    /** Dev hot-swap: the page keeps its state and its presented frame. */
    public static void swapModule(long token, String source) {
        MAIN.post(() -> { GpuPage page = PAGES.get(token); if (page != null) page.content.swapModule(source); });
    }

    public static void park(long token) {
        MAIN.post(() -> {
            GpuPage page = PAGES.get(token);
            if (page == null) return;
            // Re-entering the page reloads it before a deferred park runs; parking then would
            // strand the new module without a connection.
            int at = page.loads;
            page.preserveBeforeRetirement(() -> { if (page.loads == at) page.content.park(); });
        });
    }

    public static void dispose(long token) {
        MAIN.post(() -> {
            GpuPage page = PAGES.remove(token);
            if (page == null) return;
            page.reported = true;
            Runnable release = () -> {
                page.content.dispose();
                if (page.getParent() instanceof android.view.ViewGroup) {
                    ((android.view.ViewGroup)page.getParent()).removeView(page);
                }
            };
            page.preserveBeforeRetirement(release);
        });
    }

    private void preserveBeforeRetirement(Runnable release) {
        android.view.View parent = getParent() instanceof android.view.View
                ? (android.view.View)getParent() : null;
        if (parent != null && parent.getContext() instanceof LxAppActivity)
            ((LxAppActivity)parent.getContext()).preserveGpuPageBeforeDisposal(this, release);
        else release.run();
    }
}
