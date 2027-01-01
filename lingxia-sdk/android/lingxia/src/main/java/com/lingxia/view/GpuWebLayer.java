package com.lingxia.view;

import android.view.MotionEvent;
import android.view.View;

/** The live `<webview>` layer of a {@link GpuView}; the `lingxia-webview` module supplies it. */
public interface GpuWebLayer {
    /** What {@link #dispatchPointer} did with an event. */
    int PAGE = 0;
    int WEB = 1;
    /** The web page could not scroll this drag: replay it to the View page from its down. */
    int HANDED_OFF = 2;

    interface Provider {
        View resolve(String webId);
    }

    View view();
    void setProvider(Provider provider);
    void sync(String mountsJson, float scale);
    boolean hasFocusedWebView();
    void cancelTouch();
    /** The down of a drag just handed off, at the point and time it began. */
    MotionEvent handedOffDown(MotionEvent current);
    int dispatchPointer(MotionEvent event, String hitSpec, Runnable releaseViewIme);
    void clearAll();
    /** A CPU page asks for a picture of {@code webId} now; it arrives as any capture does. */
    void picture(String webId);
    /** Capture every web view again: the page moved between the GPU and the CPU. */
    void recapture();
}
