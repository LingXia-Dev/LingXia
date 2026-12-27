package com.lingxia.webview;

import android.net.Uri;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;

import java.io.ByteArrayInputStream;
import java.util.Collections;

/**
 * Navigations a WebView starts without {@code shouldOverrideUrlLoading}: a form that is sent, and
 * a frame that goes to a web address. {@code shouldInterceptRequest} sees them, off the main
 * thread, but no redirect of theirs: neither call tells of a frame that a server sends to a web
 * address. A form that a frame sends to a scheme that is not the web's is not looked at.
 */
final class UnaskedNavigations {
    /** Decides for the document that a navigation would leave. */
    interface Judge {
        /** The person started it, by the engine's word. */
        void personActed();

        boolean loads(boolean sendsForm);
    }

    private UnaskedNavigations() {}

    /** The answer that keeps the document where it is; null when {@code request} may go on. */
    static WebResourceResponse refusal(WebResourceRequest request, Judge judge) {
        boolean mainFrame = request.isForMainFrame();
        boolean sendsForm = sendsForm(request);
        if (mainFrame ? !sendsForm : !isOfFrame(request)) {
            return null;
        }
        if (mainFrame && PersonActs.started(request)) {
            judge.personActed();
        }
        return judge.loads(sendsForm) ? null : noContent();
    }

    private static boolean sendsForm(WebResourceRequest request) {
        String method = request.getMethod();
        return method != null && !method.isEmpty() && !"GET".equalsIgnoreCase(method);
    }

    /** Only a navigation asks a server to upgrade it, no picture or script of the frame does. */
    private static boolean isOfFrame(WebResourceRequest request) {
        if (request.isForMainFrame() || !isWeb(request.getUrl())) {
            return false;
        }
        if (request.getRequestHeaders() != null) {
            for (String name : request.getRequestHeaders().keySet()) {
                if ("Upgrade-Insecure-Requests".equalsIgnoreCase(name)) {
                    return true;
                }
            }
        }
        return false;
    }

    private static WebResourceResponse noContent() {
        return new WebResourceResponse(
                "text/plain", "UTF-8", 204, "No Content",
                Collections.<String, String>emptyMap(),
                new ByteArrayInputStream(new byte[0]));
    }

    private static boolean isWeb(Uri url) {
        String scheme = url == null ? null : url.getScheme();
        return "http".equalsIgnoreCase(scheme) || "https".equalsIgnoreCase(scheme);
    }
}
