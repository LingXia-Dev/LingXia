package com.lingxia.webview;

import android.content.res.Configuration;
import android.view.ContextThemeWrapper;
import android.view.View;
import android.webkit.WebSettings;
import android.webkit.WebView;

import androidx.webkit.WebSettingsCompat;
import androidx.webkit.WebViewFeature;

/** The appearance a web page reads as {@code prefers-color-scheme}. */
public final class WebAppearance {
    /** What the installed WebView offers to say it with. */
    interface Darkening {
        /** The WebView follows its theme. */
        boolean followsTheme();

        /** The WebView follows its force-dark setting, and can be told never to invert a page. */
        boolean followsForceDark();

        void neverInvert();

        void forceDark(boolean on);
    }

    private WebAppearance() {}

    /** A new WebView takes the appearance of its creation context. */
    public static void start(WebView view) {
        int night = view.getContext().getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        tell(new Installed(view.getSettings()), night == Configuration.UI_MODE_NIGHT_YES);
    }

    /**
     * Changes a living WebView: it reads the appearance from its own context and theme, and
     * nothing re-dispatches a configuration to it while it lives.
     */
    public static void apply(View view, boolean dark) {
        // Chromium reads the theme's isLightTheme; the night bit alone leaves that unchanged.
        if (view.getContext() instanceof ContextThemeWrapper) {
            ((ContextThemeWrapper) view.getContext()).setTheme(dark
                ? androidx.appcompat.R.style.Theme_AppCompat
                : androidx.appcompat.R.style.Theme_AppCompat_Light);
        }
        if (view instanceof WebView) tell(new Installed(((WebView) view).getSettings()), dark);
        Configuration config = new Configuration(view.getResources().getConfiguration());
        config.uiMode = (config.uiMode & ~Configuration.UI_MODE_NIGHT_MASK)
            | (dark ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO);
        view.dispatchConfigurationChanged(config);
    }

    /** A WebView too old to follow its theme takes the appearance from its force-dark setting only. */
    static void tell(Darkening webView, boolean dark) {
        if (webView.followsTheme() || !webView.followsForceDark()) return;
        webView.neverInvert();
        webView.forceDark(dark);
    }

    @SuppressWarnings("deprecation")
    private static final class Installed implements Darkening {
        private final WebSettings settings;

        Installed(WebSettings settings) {
            this.settings = settings;
        }

        @Override public boolean followsTheme() {
            return WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING);
        }

        @Override public boolean followsForceDark() {
            return WebViewFeature.isFeatureSupported(WebViewFeature.FORCE_DARK)
                && WebViewFeature.isFeatureSupported(WebViewFeature.FORCE_DARK_STRATEGY);
        }

        @Override public void neverInvert() {
            WebSettingsCompat.setForceDarkStrategy(settings,
                WebSettingsCompat.DARK_STRATEGY_WEB_THEME_DARKENING_ONLY);
        }

        @Override public void forceDark(boolean on) {
            WebSettingsCompat.setForceDark(settings,
                on ? WebSettingsCompat.FORCE_DARK_ON : WebSettingsCompat.FORCE_DARK_OFF);
        }
    }
}
