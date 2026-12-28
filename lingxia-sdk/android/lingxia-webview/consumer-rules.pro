# Found by name: the runtime core loads this module through it when the app includes it.
-keep class com.lingxia.webview.AndroidWebViewModule { public static ** INSTANCE; }

# The Rust runtime constructs this and hands it back across JNI.
-keep class com.lingxia.webview.LingXiaWebView$WebResourceResponseData { <init>(...); }

# WebView methods the Rust runtime calls on the instance it was handed.
-keep class com.lingxia.webview.LingXiaWebView {
    public static void requestWebView(...);
    public static java.lang.String applyHttpProxy(...);
    public static void clearSharedData(boolean, long);
    void captureScreenshot(long);
    void clearBrowsingData();
    void dismissJsDialogs();
    void completeFileChooserRequest(long, java.lang.String[]);
    void dispatchClickAt(float, float);
    void evaluateForResult(long, java.lang.String, java.lang.String);
    void exitWebFullscreen();
    void forgetHistory();
    void goBack();
    void loadHtmlData(java.lang.String, java.lang.String, java.lang.String);
    boolean postDocumentMessageNow(long, java.lang.String);
    void postMessageToWebView(java.lang.String);
    void reload();
    void scheduleDocumentMessage(long);
    void scrollByPixels(int, int);
    void setNativeViewId(long);
    void setUserAgentOverride(boolean, java.lang.String);
}

# Looked up reflectively by LingXiaWebView.
-keep class com.lingxia.lxapp.WebView { <init>(android.content.Context); }
-keepclassmembers class com.lingxia.lxapp.LxApp {
    public static java.lang.Boolean appearanceDarkFor(java.lang.String);
}
-keep class com.lingxia.webview.AndroidMessagePortBridge {
    public static com.lingxia.webview.AndroidMessagePortBridge create(...);
    public *** sendMessagePortToWebView();
    public *** renewWebViewPort();
    public *** postMessageToWebView(java.lang.String);
    public *** cleanup();
}
