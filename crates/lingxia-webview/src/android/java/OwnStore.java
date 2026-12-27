package com.lingxia.webview;

import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.webkit.CookieManager;
import android.webkit.WebView;
import androidx.webkit.ProfileStore;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;

/** The website data of one web view that keeps nothing. */
final class OwnStore {
    private static final String TAG = "LingXia.WebView";
    private static final String PREFIX = "lingxia_ephemeral_";
    // Not by the process id: Android gives that out again, and a store with it.
    private static final String RUN = System.currentTimeMillis() + "_";
    private static int given;

    private final String profile;

    private OwnStore(String profile) {
        this.profile = profile;
    }

    /**
     * Gives {@code view} a store of its own, before anything else uses the view. An engine without
     * profiles has one store for the whole app, which the app's other web pages live in: the view
     * uses that one, nobody clears it, and the answer is null.
     */
    static OwnStore give(WebView view) {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            CookieManager.getInstance().setAcceptThirdPartyCookies(view, false);
            return null;
        }
        if (given == 0) {
            deleteLeftOver();
        }
        String profile = PREFIX + RUN + ++given;
        ProfileStore.getInstance().getOrCreateProfile(profile);
        WebViewCompat.setProfile(view, profile);
        return new OwnStore(profile);
    }

    /** Stores of a run that Android ended before it could delete them. */
    private static void deleteLeftOver() {
        ProfileStore profiles = ProfileStore.getInstance();
        for (String profile : leftOver(profiles.getAllProfileNames())) {
            try {
                profiles.deleteProfile(profile);
            } catch (RuntimeException error) {
                Log.w(TAG, "Failed to delete left-over WebView profile " + profile, error);
            }
        }
    }

    /** The stores of ours among {@code profiles}, asked for before this run has any. */
    static List<String> leftOver(Collection<String> profiles) {
        List<String> found = new ArrayList<>();
        for (String profile : profiles) {
            if (profile.startsWith(PREFIX)) {
                found.add(profile);
            }
        }
        return found;
    }

    /** Once the view is destroyed. */
    void delete() {
        delete(5);
    }

    private void delete(int attemptsRemaining) {
        try {
            if (ProfileStore.getInstance().deleteProfile(profile)) {
                return;
            }
        } catch (Throwable error) {
            Log.w(TAG, "Failed to delete ephemeral WebView profile " + profile, error);
        }
        if (attemptsRemaining > 0) {
            new Handler(Looper.getMainLooper())
                    .postDelayed(() -> delete(attemptsRemaining - 1), 100L);
        } else {
            Log.w(TAG, "Ephemeral WebView profile remains in use: " + profile);
        }
    }
}
