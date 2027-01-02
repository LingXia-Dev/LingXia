package com.lingxia.webview;

import android.os.Build;
import android.util.Log;
import android.webkit.HttpAuthHandler;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import androidx.annotation.RequiresApi;
import android.os.Message;
import android.os.ParcelFileDescriptor;
import java.io.BufferedInputStream;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.lang.ref.WeakReference;

/**
 * WebViewClient implementation for LingXia WebView
 */
public class LingXiaWebViewClient extends WebViewClient {
    private static final String TAG = "LingXiaWebViewClient";
    private final WeakReference<LingXiaWebView> webViewRef;

    public LingXiaWebViewClient(LingXiaWebView webView) {
        this.webViewRef = new WeakReference<>(webView);
    }

    @Override
    public void onPageStarted(WebView view, String url, android.graphics.Bitmap favicon) {
        super.onPageStarted(view, url, favicon);
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            Log.d(TAG, "Page started loading: " + webView.loggable(url));
            webView.setPageLoaded(false);
            webView.closeQuestions();
            webView.requestedServers.loaded();
            if (url != null) {
                webView.requestedServers.request(url, false);
            }
            AndroidDocumentBridgeState.Navigation navigation =
                    webView.beginTopLevelNavigation(url);
            webView.onPageStarted(
                webView.getAppId() != null ? webView.getAppId() : "",
                webView.getCurrentPath() != null ? webView.getCurrentPath() : "",
                webView.getSessionId(),
                webView.getNativeViewId(),
                navigation.loadToken,
                url != null ? url : ""
            );
        }
    }

    @Override
    public void onPageFinished(WebView view, String url) {
        super.onPageFinished(view, url);
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            Log.d(TAG, "Page finished loading: " + webView.loggable(url));
            webView.setPageLoaded(true);
            webView.offerKeyedMailbox(url);
            webView.resetViewport();
            webView.lookAtGround();
            // Chromium skips onPageCommitVisible for a covered, zero-size or
            // off-screen WebView (splash, preloaded tab, below-the-fold slot).
            // Commit must precede both pushWebViewState (DocumentCommitted
            // resets document-scoped title/favicon in the normalizer) and
            // notifyPageFinished (which retires the pending commit).
            if (DocumentCommitCallbackPolicy.canBindDocument(Build.VERSION.SDK_INT)) {
                webView.commitTopLevelDocumentOnFinish(url);
            }
            webView.pushWebViewState();
            notifyPageFinished(webView, url);
        }
    }

    private void notifyPageFinished(LingXiaWebView webView, String url) {
        webView.onPageFinished(
            webView.getAppId() != null ? webView.getAppId() : "",
            webView.getCurrentPath() != null ? webView.getCurrentPath() : "",
            webView.getSessionId(),
            webView.getNativeViewId(),
            webView.currentNavigationLoadToken(),
            url != null ? url : ""
        );
    }

    @Override
    public void onPageCommitVisible(WebView view, String url) {
        super.onPageCommitVisible(view, url);
        // Commit evidence: the displayed document was replaced.
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            webView.noteDocumentDrawn(webView.documentLoadToken());
            webView.offerKeyedMailbox(url);
            webView.lookAtGround();
        }
        if (webView != null && DocumentCommitCallbackPolicy.canBindDocument(Build.VERSION.SDK_INT)) {
            webView.commitTopLevelDocument();
        }
    }

    @Override
    public void doUpdateVisitedHistory(WebView view, String url, boolean isReload) {
        super.doUpdateVisitedHistory(view, url, isReload);
        // Fires for committed navigations, redirects, and History API updates —
        // the Android signal for "URL / back-forward state changed".
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            webView.handleVisitedHistoryUpdate();
        }
    }

    @Override
    public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
        if (request == null || request.getUrl() == null) return false;
        String url = request.getUrl().toString();
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            Log.d(TAG, "Should override URL loading: " + webView.loggable(url));
            if (PersonActs.started(request)) {
                webView.reportPersonActed(true);
            }
            boolean refused = webView.checkNavigationPolicy(
                url,
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && request.hasGesture(),
                request.isForMainFrame(),
                false
            );
            if (!refused) {
                // The only word of where a redirect leads.
                webView.requestedServers.request(url, request.isForMainFrame());
            }
            return refused;
        }
        return false;
    }

    @Override
    public void onReceivedHttpAuthRequest(
            WebView view, HttpAuthHandler handler, String host, String realm) {
        LingXiaWebView webView = webViewRef.get();
        if (webView != null && host != null) {
            webView.askLogin(handler, host);
        } else {
            handler.cancel();
        }
    }

    /** A form goes out again only by the person's hand. No load comes of this one. */
    @Override
    public void onFormResubmission(WebView view, Message dontResend, Message resend) {
        dontResend.sendToTarget();
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            webView.loadingEnded();
        }
    }

    private String loggable(String url) {
        LingXiaWebView webView = webViewRef.get();
        return webView != null ? webView.loggable(url) : "(gone)";
    }

    private void reportMainFrameLoadError(
            String failingUrl, int errorCode, String description) {
        LingXiaWebView webView = webViewRef.get();
        if (webView == null) {
            return;
        }
        webView.setPageLoaded(false);
        webView.requestedServers.loaded();
        webView.noteDeadUrl(failingUrl);
        webView.recordMainFrameLoadFailure();
        webView.onLoadError(
            webView.getAppId() != null ? webView.getAppId() : "",
            webView.getCurrentPath() != null ? webView.getCurrentPath() : "",
            webView.getSessionId(),
            webView.getNativeViewId(),
            webView.currentNavigationLoadToken(),
            failingUrl,
            errorCode,
            description
        );
    }

    @Override
    @RequiresApi(api = Build.VERSION_CODES.M)
    public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
        super.onReceivedError(view, request, error);
        String failingUrl = request != null ? request.getUrl().toString() : "";
        CharSequence desc = error.getDescription();
        String description = desc != null ? desc.toString() : "unknown error";
        int errorCode = error.getErrorCode();
        Log.e(TAG, "Error loading page, code: " + errorCode +
              ", failing URL: " + loggable(failingUrl));

        // Only report main-frame errors to Rust; sub-resource errors are not actionable.
        if (request != null && request.isForMainFrame()) {
            reportMainFrameLoadError(failingUrl, errorCode, description);
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onReceivedError(WebView view, int errorCode, String description, String failingUrl) {
        super.onReceivedError(view, errorCode, description, failingUrl);
        String safeUrl = failingUrl != null ? failingUrl : "";
        String safeDescription = description != null ? description : "unknown error";
        Log.e(TAG, "Error loading page (legacy callback), code: " + errorCode +
              ", failing URL: " + loggable(safeUrl));
        reportMainFrameLoadError(safeUrl, errorCode, safeDescription);
    }

    @Override
    @RequiresApi(api = Build.VERSION_CODES.O)
    public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
        LingXiaWebView webView = webViewRef.get();
        if (webView != null) {
            webView.handleRendererProcessGone();
        }
        // This WebView is no longer reusable. The owner will replace or close it.
        return true;
    }

    @Override
    public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
        if (request == null || request.getUrl() == null) {
            return null;
        }
        String url = request.getUrl().toString();
        String method = request.getMethod();
        LingXiaWebView webView = webViewRef.get();
        // Before any proxy short-circuit or network send, so that a refused address gets nothing.
        if (webView != null) {
            WebResourceResponse refusal = UnaskedNavigations.refusal(request, new UnaskedNavigations.Judge() {
                @Override
                public void personActed() {
                    webView.reportPersonActed(true);
                }

                @Override
                public boolean loads(boolean sendsForm) {
                    return !webView.checkNavigationPolicy(
                            url,
                            Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && request.hasGesture(),
                            request.isForMainFrame(),
                            sendsForm);
                }
            });
            if (refusal != null) {
                return refusal;
            }
        }
        if (webView != null) {
            webView.requestedServers.request(url, request.isForMainFrame());
        }
        if (webView != null && webView.shouldSkipRustIntercept(url)) {
            return null;
        }

        // Convert headers to flat array: [key1, value1, key2, value2, ...]
        java.util.List<String> headerList = new java.util.ArrayList<>();
        try {
            for (java.util.Map.Entry<String, String> entry : request.getRequestHeaders().entrySet()) {
                headerList.add(entry.getKey());
                headerList.add(entry.getValue());
            }
        } catch (Exception e) {
            Log.e(TAG, "Error converting headers to array", e);
        }
        String[] headerArray = headerList.toArray(new String[0]);

        if (webView != null) {
            // Call native to handle request
            LingXiaWebView.WebResourceResponseData response = webView.interceptSchemeRequest(
                url,
                method,
                headerArray,
                request.isForMainFrame()
            );

            if (response == null) {
                return null;
            }

            try {
                InputStream inputStream = null;
                if (response.pipeFd > 0) {
                    ParcelFileDescriptor pfd = ParcelFileDescriptor.adoptFd(response.pipeFd);
                    inputStream = new ParcelFileDescriptor.AutoCloseInputStream(pfd);
                } else if (response.data != null) {
                    inputStream = new ByteArrayInputStream(response.data);
                } else if (response.filePath != null && !response.filePath.isEmpty()) {
                    File file = new File(response.filePath);
                    // Buffered stream helps large cached assets (images) load more smoothly.
                    inputStream = new BufferedInputStream(new FileInputStream(file));
                } else {
                    return null;
                }

                KeyedMailbox.Served served = webView.withKeyedMailbox(
                        url, response, request.isForMainFrame(), inputStream);
                return new WebResourceResponse(
                    response.mimeType,
                    response.encoding,
                    response.statusCode,
                    response.reasonPhrase,
                    KeyedMailbox.lengthened(response.responseHeaders, served.added),
                    served.body
                );
            } catch (IOException e) {
                Log.e(TAG, "Failed to open intercepted body", e);
            }
        }

        return null;
    }
}
