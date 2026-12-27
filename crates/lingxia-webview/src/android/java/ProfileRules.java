package com.lingxia.webview;

import org.json.JSONObject;

/**
 * What the WebView's security profile permits. The table is owned by Rust and
 * arrives in the create-options token; this side reads it and holds none.
 */
final class ProfileRules {
    /** Before the token is applied nothing is permitted. */
    static final ProfileRules NONE =
            new ProfileRules(
                    false, false, false, false, false, false, false, false, false, false, false,
                    false, false, false, false, false);

    final boolean bridgeTransport;
    final boolean embedMailbox;
    final boolean nativeComponentBridge;
    final boolean nativeConsole;
    final boolean logsUrls;
    final boolean newWindowsWithoutHandler;
    final boolean scriptedWindows;
    final boolean downloads;
    final boolean reportsBlockedDownloads;
    final boolean persistentData;
    final boolean siteStorage;
    final boolean proxy;
    final boolean scrollbars;
    final boolean provenDocumentBinding;
    final boolean browser;
    final boolean whiteGround;

    private ProfileRules(
            boolean bridgeTransport,
            boolean embedMailbox,
            boolean nativeComponentBridge,
            boolean nativeConsole,
            boolean logsUrls,
            boolean newWindowsWithoutHandler,
            boolean scriptedWindows,
            boolean downloads,
            boolean reportsBlockedDownloads,
            boolean persistentData,
            boolean siteStorage,
            boolean proxy,
            boolean scrollbars,
            boolean provenDocumentBinding,
            boolean browser,
            boolean whiteGround) {
        this.bridgeTransport = bridgeTransport;
        this.embedMailbox = embedMailbox;
        this.nativeComponentBridge = nativeComponentBridge;
        this.nativeConsole = nativeConsole;
        this.logsUrls = logsUrls;
        this.newWindowsWithoutHandler = newWindowsWithoutHandler;
        this.scriptedWindows = scriptedWindows;
        this.downloads = downloads;
        this.reportsBlockedDownloads = reportsBlockedDownloads;
        this.persistentData = persistentData;
        this.siteStorage = siteStorage;
        this.proxy = proxy;
        this.scrollbars = scrollbars;
        this.provenDocumentBinding = provenDocumentBinding;
        this.browser = browser;
        this.whiteGround = whiteGround;
    }

    /** A missing or non-boolean rule rejects the token: no rule has a default. */
    static ProfileRules fromJson(JSONObject rules) {
        if (rules == null) {
            throw new IllegalArgumentException("create options carry no profile rules");
        }
        return new ProfileRules(
                rule(rules, "bridge_transport"),
                rule(rules, "embed_mailbox"),
                rule(rules, "native_component_bridge"),
                rule(rules, "native_console"),
                rule(rules, "logs_urls"),
                rule(rules, "new_windows_without_handler"),
                rule(rules, "scripted_windows"),
                rule(rules, "downloads"),
                rule(rules, "reports_blocked_downloads"),
                rule(rules, "persistent_data"),
                rule(rules, "site_storage"),
                rule(rules, "proxy"),
                rule(rules, "scrollbars"),
                rule(rules, "proven_document_binding"),
                rule(rules, "browser"),
                rule(rules, "white_ground"));
    }

    private static boolean rule(JSONObject rules, String name) {
        Object value = rules.opt(name);
        if (!(value instanceof Boolean)) {
            throw new IllegalArgumentException("profile rule is missing from create options: " + name);
        }
        return (Boolean) value;
    }
}
