package com.lingxia.lxapp;

import android.app.Activity;
import android.content.Context;
import android.graphics.PixelFormat;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
import com.lingxia.app.Lingxia;
import com.lingxia.view.GpuView;
import java.util.ArrayList;
import java.util.HashMap;

/**
 * Window overlays: a see-through GPU page in an application panel sub-window over the presenting
 * activity's window, which Rust knows as window 1. Other activities (camera, custom tabs) stay
 * above. Rust calls these from any thread; the registry is confined to the main thread.
 */
public final class GpuOverlays {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final long WINDOW = 1;
    private static final String WORKER = "lingxia:overlay";
    private static final HashMap<Long, Overlay> OVERLAYS = new HashMap<>();
    /** Main thread: the page's host exists; Rust loads its module, connects it and sends what it held. */
    private static native void opened(long token);
    /** Window {@code window} can show no overlay: what it holds settles. */
    private static native void closed(long window);
    private static native void run(long task);
    /** The app went to the background or memory runs low: kept overlays close. */
    private static native void release();
    /** The page beneath overlay {@code token} covers this box of it, each a share of its size. */
    private static native void place(long token, float x, float y, float width, float height);
    private static boolean watchingMemory;
    private static long stackCount;
    private static boolean prewarmScheduled;
    /** What a bar of the app covers at the window's bottom, px: a notice stays above it. */
    private static int coveredBottom;
    /** Pre-created empty panel window (no GpuView/Surface) to absorb cold WindowManager.addView cost. */
    private static Root prewarmedRoot;
    private static Activity prewarmedHost;

    private GpuOverlays() {}

    /**
     * Before API 24 a SurfaceView is a sub-window of its window, and a panel is a sub-window
     * already: the page's surface would never be created. There the overlay is an application
     * window on the activity's token, as a Dialog is.
     */
    private static int windowType() {
        return Build.VERSION.SDK_INT >= 24
            ? WindowManager.LayoutParams.TYPE_APPLICATION_PANEL : WindowManager.LayoutParams.TYPE_APPLICATION;
    }

    /** Pre-create the empty overlay panel window once the first page presents and main thread is idle. */
    public static void prewarm() {
        if (prewarmScheduled) return;
        prewarmScheduled = true;
        MAIN.post(() -> android.os.Looper.myQueue().addIdleHandler(() -> {
            if (!OVERLAYS.isEmpty() || prewarmedRoot != null) return false;
            Activity activity = LxApp.getCurrentActivity();
            Context context = Lingxia.applicationContext();
            if (activity == null || activity.isFinishing() || context == null) return false;
            IBinder token = activity.getWindow().getDecorView().getWindowToken();
            if (token == null) return false;
            try {
                Root root = new Root(context);
                WindowManager.LayoutParams layout = new WindowManager.LayoutParams(
                    WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT,
                    windowType(),
                    WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE | WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                    android.graphics.PixelFormat.TRANSLUCENT);
                if (windowType() == WindowManager.LayoutParams.TYPE_APPLICATION_PANEL) layout.token = token;
                layout.alpha = 0f;
                activity.getWindowManager().addView(root, layout);
                prewarmedRoot = root;
                prewarmedHost = activity;
                watchMemory(activity);
            } catch (Throwable ignored) {
                // Best-effort prewarm; open() falls back to creating the window on demand.
            }
            return false;
        }));
    }

    private static void dropPrewarmed() {
        if (prewarmedRoot == null) return;
        Root root = prewarmedRoot;
        Activity host = prewarmedHost;
        prewarmedRoot = null;
        prewarmedHost = null;
        if (host != null) {
            try { host.getWindowManager().removeViewImmediate(root); } catch (Throwable ignored) { }
        }
    }

    /** Show overlay page {@code token} over {@code window}; Rust loads its module. */
    public static void open(long token, long window) {
        MAIN.post(() -> {
            Activity activity = LxApp.getCurrentActivity();
            boolean ready = activity != null && !activity.isFinishing();
            if (window != WINDOW || (!ready && LxApp.activityStartPendingMs() <= 0)) {
                closed(window);
                return;
            }
            Root reused = null;
            if (ready && prewarmedRoot != null && prewarmedHost == activity) {
                reused = prewarmedRoot;
                prewarmedRoot = null;
                prewarmedHost = null;
            } else {
                dropPrewarmed();
            }
            Overlay overlay;
            try { overlay = new Overlay(token, reused, reused != null ? activity : null); }
            catch (Throwable error) {
                if (reused != null) {
                    try { activity.getWindowManager().removeViewImmediate(reused); } catch (Throwable ignored) { }
                }
                android.util.Log.w("LingXia.UI", "window overlay: " + error);
                closed(window);
                return;
            }
            OVERLAYS.put(token, overlay);
            if (ready) {
                overlay.attach(activity);
                watchMemory(activity);
            }
            opened(token);
        });
    }

    /** Hide overlay {@code token}, keeping its window and surface for {@link #show}. */
    public static void hide(long token) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.get(token); if (overlay != null) overlay.hide(true); });
    }

    public static void show(long token) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.get(token); if (overlay != null) overlay.hide(false); });
    }

    /** UI_HIDDEN is the whole app leaving the screen; an activity's onStop is also a page push. */
    private static void watchMemory(Activity activity) {
        if (watchingMemory) return;
        watchingMemory = true;
        activity.getApplicationContext().registerComponentCallbacks(new android.content.ComponentCallbacks2() {
            @Override public void onTrimMemory(int level) { dropPrewarmed(); release(); }
            @Override public void onLowMemory() { dropPrewarmed(); release(); }
            @Override public void onConfigurationChanged(android.content.res.Configuration configuration) { }
        });
    }

    /** {@code block} takes every touch over the window; otherwise they reach the window below. */
    public static void input(long token, boolean block) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.get(token); if (overlay != null) overlay.block(block); });
    }

    /** Main thread: a bar covers the window's bottom {@code height} px; 0 once it is gone. */
    static void coverBottom(int height) {
        if (coveredBottom == height) return;
        coveredBottom = height;
        for (Overlay overlay : OVERLAYS.values()) overlay.clearBar();
    }

    /** The overlay's glass looks at page {@code page}, 0 for none. */
    public static void beneath(long token, long page) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.get(token); if (overlay != null) overlay.lookAt(GpuPage.contentOf(page)); });
    }

    /** Take key focus (the soft keyboard goes), or give it back to the window below. */
    public static void focus(long token, boolean focused) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.get(token); if (overlay != null) overlay.focus(focused); });
    }

    /** A runtime environment push for the overlay's page, as a GPU page takes one. */
    public static void updateEnvironment(long token, String update) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.get(token); if (overlay != null) overlay.page.updateEnvironment(update); });
    }

    /** What overlay {@code token} shows was raised by {@code appId}, whose scheme it takes. */
    public static void raisedBy(long token, String appId) {
        MAIN.post(() -> {
            Overlay overlay = OVERLAYS.get(token);
            if (overlay != null) { overlay.appId = appId; overlay.restyle(); }
        });
    }

    public static void close(long token) {
        MAIN.post(() -> { Overlay overlay = OVERLAYS.remove(token); if (overlay != null) overlay.close(); });
    }

    /** Run boxed task {@code task} on the main thread after {@code delayMs}, exactly once. */
    public static void after(long task, long delayMs) {
        MAIN.postDelayed(() -> run(task), Math.max(0, delayMs));
    }

    /** Automation as a GPU page answers it, after the frames already posted. */
    public static void automate(long token, String request, long replyId) {
        MAIN.post(() -> {
            Overlay overlay = OVERLAYS.get(token);
            GpuPage.automate(overlay == null ? null : overlay.page, request, replyId);
        });
    }

    /** Main thread: the topmost shown overlay window over {@code activity} that takes touches, or null. */
    public static View touchTarget(Activity activity) {
        Overlay top = null;
        for (Overlay overlay : OVERLAYS.values())
            if (overlay.host == activity && overlay.added && overlay.blocking && !overlay.hidden
                && (top == null || overlay.stackedAt > top.stackedAt)) top = overlay;
        return top == null ? null : top.root;
    }

    /** Main thread: the presenting activity changed; overlays move over it. */
    public static void restack() {
        Activity activity = LxApp.getCurrentActivity();
        if (activity == null) return;
        if (prewarmedHost != null && prewarmedHost != activity) dropPrewarmed();
        if (!OVERLAYS.isEmpty()) watchMemory(activity);
        for (Overlay overlay : OVERLAYS.values()) overlay.attach(activity);
    }

    /** Main thread: the scheme under the overlays changed. */
    static void restyle() {
        for (Overlay overlay : OVERLAYS.values()) overlay.restyle();
    }

    /** Main thread: {@code activity} is going; its overlays leave its window until the next one. */
    public static void activityDestroyed(Activity activity) {
        if (prewarmedHost == activity) dropPrewarmed();
        for (Overlay overlay : new ArrayList<>(OVERLAYS.values()))
            if (overlay.host == activity) overlay.detach();
    }

    private static final class Overlay {
        final long token;
        final GpuView page;
        final Root root;
        Activity host;
        /** The lxapp that raised what it shows, or null: then it looks as the host activity's. */
        String appId;
        /** Added to the host's window manager; attachment to the window follows a traversal later. */
        boolean added;
        boolean blocking, focused;
        /** Kept for the next item: transparent and paused, its surface retained. */
        boolean hidden;
        /** When its window was added: a later one stacks above it. */
        long stackedAt = stackCount++;
        /** The view that had focus before a dialog took it. */
        View previous;
        /** The activity content a dialog hides from accessibility, as any modal does, and its prior setting. */
        View silenced;
        int silencedImportance;
        Object backCallback;
        /** The page the overlay's glass looks at. */
        View beneath;
        /** After the layout that moved either, when both windows know where they are. */
        final Runnable place = this::place;
        final View.OnLayoutChangeListener moved =
            (view, l, t, r, b, oldL, oldT, oldR, oldB) -> { MAIN.removeCallbacks(place); MAIN.post(place); };

        Overlay(long token, Root reused, Activity reusedHost) {
            this.token = token;
            Context context = Lingxia.applicationContext();
            if (context == null) throw new IllegalStateException("SDK context unavailable");
            page = new GpuView(context, null, WORKER, token, new GpuView.Listener() {
                public void onLoaded() { }
                public void onFrame() { }
                public void onError(Throwable error) {
                    com.lingxia.app.LxLog.INSTANCE.e("LingXia.UI", "window overlay failed: " + error.getMessage(), null, "", "");
                    closed(WINDOW);
                }
            }, true);
            page.setSeeThrough();
            root = reused != null ? reused : new Root(context);
            root.owner = this;
            root.addView(page, new FrameLayout.LayoutParams(-1, -1));
            clearBar();
            page.addOnLayoutChangeListener(moved);
            if (reused != null && reusedHost != null) {
                host = reusedHost;
                added = true;
            }
        }

        void lookAt(View view) {
            if (beneath != null) beneath.removeOnLayoutChangeListener(moved);
            beneath = view;
            if (view == null) return;
            view.addOnLayoutChangeListener(moved);
            place();
        }

        /** The overlay fills the screen; the page may sit in a pane, or beside a display cutout. */
        void place() {
            if (beneath == null || !beneath.isAttachedToWindow() || !page.isAttachedToWindow()
                || page.getWidth() == 0 || page.getHeight() == 0) return;
            int[] at = new int[2], own = new int[2];
            beneath.getLocationOnScreen(at);
            page.getLocationOnScreen(own);
            float width = page.getWidth(), height = page.getHeight();
            GpuOverlays.place(token, (at[0] - own[0]) / width, (at[1] - own[1]) / height,
                beneath.getWidth() / width, beneath.getHeight() / height);
        }

        void attach(Activity activity) {
            if (host == activity && added) {
                restyle();
                relayout();
                if (blocking) silence(activity);
                if (!hidden) page.resume();
                return;
            }
            IBinder token = activity.getWindow().getDecorView().getWindowToken();
            if (token == null) {
                // Its window is not up yet: attach once it is.
                activity.getWindow().getDecorView().post(() -> { if (OVERLAYS.containsValue(this)) attach(activity); });
                return;
            }
            detach();
            host = activity;
            activity.getWindowManager().addView(root, params(token));
            added = true;
            restyle();
            stackedAt = stackCount++;
            if (blocking) silence(activity);
            if (!hidden) page.resume();
        }

        void restyle() {
            if (host != null) root.dispatchConfigurationChanged(host.getResources().getConfiguration());
        }

        void hide(boolean hide) {
            if (hidden == hide) return;
            hidden = hide;
            if (hide) { focus(false); block(false); page.pause(); }
            else restyle();
            relayout();
            if (!hide && host != null) page.resume();
        }

        void detach() {
            if (host == null) return;
            if (focused) focus(false);
            silence(null);
            page.pause();
            if (added) host.getWindowManager().removeViewImmediate(root);
            added = false;
            host = null;
        }

        WindowManager.LayoutParams params(IBinder token) {
            WindowManager.LayoutParams params = new WindowManager.LayoutParams(
                WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT,
                windowType(), flags(), PixelFormat.TRANSLUCENT);
            // An application window takes the activity's token from its window manager.
            if (windowType() == WindowManager.LayoutParams.TYPE_APPLICATION_PANEL) params.token = token;
            params.setTitle("LingXia overlay");
            // The window's layer, and the page's surface under it, stay but compose to nothing.
            params.alpha = hidden ? 0f : 1f;
            params.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING;
            if (Build.VERSION.SDK_INT >= 28)
                params.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            // The page pads itself by the insets, as a page under the system bars does.
            if (Build.VERSION.SDK_INT >= 30) params.setFitInsetsTypes(0);
            return params;
        }

        int flags() {
            int flags = WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS;
            if (!blocking) flags |= WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE;
            if (!focused) flags |= WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE;
            return flags;
        }

        void relayout() {
            if (host == null || !added) return;
            WindowManager.LayoutParams params = (WindowManager.LayoutParams) root.getLayoutParams();
            params.flags = flags();
            params.alpha = hidden ? 0f : 1f;
            host.getWindowManager().updateViewLayout(root, params);
        }

        void block(boolean block) {
            if (blocking == block) return;
            blocking = block;
            silence(block ? host : null);
            clearBar();
            relayout();
        }

        /** A dialog lies over the bar and keeps the whole window. */
        void clearBar() {
            FrameLayout.LayoutParams params = (FrameLayout.LayoutParams) page.getLayoutParams();
            int bottom = blocking ? 0 : coveredBottom;
            if (params.bottomMargin == bottom) return;
            params.bottomMargin = bottom;
            page.setLayoutParams(params);
        }

        void silence(Activity activity) {
            View content = activity == null ? null : activity.getWindow().getDecorView();
            if (content == silenced) return;
            if (silenced != null) silenced.setImportantForAccessibility(silencedImportance);
            silenced = content;
            if (content == null) return;
            silencedImportance = content.getImportantForAccessibility();
            content.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        }

        void focus(boolean focus) {
            if (focused == focus) return;
            focused = focus;
            if (focus && host != null) {
                previous = host.getCurrentFocus();
                if (previous != null) {
                    InputMethodManager input = (InputMethodManager) host.getSystemService(android.content.Context.INPUT_METHOD_SERVICE);
                    if (input != null) input.hideSoftInputFromWindow(previous.getWindowToken(), 0);
                }
            }
            relayout();
            if (focus) {
                page.requestFocus();
                registerBack();
            } else {
                unregisterBack();
                if (previous != null && previous.isAttachedToWindow()) previous.requestFocus();
                previous = null;
            }
        }

        /** Back goes to the page as Escape while a dialog holds focus. */
        void registerBack() {
            if (Build.VERSION.SDK_INT < 33 || backCallback != null) return;
            backCallback = BackCallbacks.register(root, page::escape);
        }

        void unregisterBack() {
            if (Build.VERSION.SDK_INT < 33 || backCallback == null) return;
            BackCallbacks.unregister(root, backCallback);
            backCallback = null;
        }

        void close() {
            detach();
            lookAt(null);
            MAIN.removeCallbacks(place);
            root.owner = null;
            page.dispose();
        }
    }

    /** The panel's root: Back reaches the page as Escape; may exist prewarmed before an Overlay owns it. */
    private static final class Root extends FrameLayout {
        Overlay owner;
        Root(Context context) { super(context); }
        /** The system hands this window the application's configuration, which lacks any lxapp's scheme. */
        @Override public void dispatchConfigurationChanged(android.content.res.Configuration configuration) {
            if (owner != null) {
                if (owner.host instanceof LxAppActivity)
                    configuration = LxApp.inSchemeOf(((LxAppActivity) owner.host).getAppId(), configuration);
                configuration = LxApp.inSchemeOf(owner.appId, configuration);
            }
            super.dispatchConfigurationChanged(configuration);
        }
        @Override public boolean dispatchKeyEvent(KeyEvent event) {
            Overlay o = owner;
            if (o != null && event.getKeyCode() == KeyEvent.KEYCODE_BACK && o.focused) {
                if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) o.page.escape();
                return true;
            }
            return super.dispatchKeyEvent(event);
        }
        @Override protected void onDetachedFromWindow() {
            Overlay o = owner;
            if (o != null) o.unregisterBack();
            super.onDetachedFromWindow();
        }
    }

    /** API 33 back callbacks, in a class of their own: older verifiers reject any class naming them. */
    @androidx.annotation.RequiresApi(33)
    private static final class BackCallbacks {
        static Object register(View root, Runnable escape) {
            android.window.OnBackInvokedDispatcher dispatcher = root.findOnBackInvokedDispatcher();
            if (dispatcher == null) return null;
            android.window.OnBackInvokedCallback callback = escape::run;
            dispatcher.registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_OVERLAY, callback);
            return callback;
        }

        static void unregister(View root, Object callback) {
            android.window.OnBackInvokedDispatcher dispatcher = root.findOnBackInvokedDispatcher();
            if (dispatcher != null) dispatcher.unregisterOnBackInvokedCallback((android.window.OnBackInvokedCallback) callback);
        }
    }
}
