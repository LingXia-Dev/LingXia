package com.lingxia.webview;

import android.content.Context;
import android.webkit.CookieManager;
import android.webkit.WebStorage;
import android.webkit.WebView;

/** The website data of every web view that has no {@link OwnStore}: the browser's tabs and the lxapps' pages. */
final class SharedStore {
    private SharedStore() { }

    /** Main thread. */
    static void clearCache(Context context) {
        // Only a web view can clear the cache, and it does so for its whole store.
        WebView view = new WebView(context);
        view.clearCache(true);
        view.destroy();
    }

    /** Main thread. {@code done} runs once the cookies are gone; the engine does not report the storage. */
    static void clearSiteData(Runnable done) {
        WebStorage.getInstance().deleteAllData();
        CookieManager cookies = CookieManager.getInstance();
        cookies.removeAllCookies(removed -> {
            cookies.flush();
            done.run();
        });
    }
}
