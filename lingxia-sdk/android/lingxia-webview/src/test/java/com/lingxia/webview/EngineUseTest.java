package com.lingxia.webview;

import static org.junit.Assert.assertEquals;

import android.content.ComponentName;
import android.content.Context;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import androidx.appcompat.app.AppCompatDelegate;
import androidx.webkit.WebViewFeature;
import com.lingxia.lxapp.LxApp;
import com.lingxia.lxapp.LxAppActivity;
import kotlin.Unit;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.Shadows;
import org.robolectric.annotation.Config;
import org.robolectric.annotation.Implementation;
import org.robolectric.annotation.Implements;
import org.robolectric.util.ReflectionHelpers;

/** The engine's first use may give a dark app's activity light resources, whoever makes that use. */
@RunWith(RobolectricTestRunner.class)
@Config(qualifiers = "notnight", shadows = EngineUseTest.NoWebViewFeatures.class,
        instrumentedPackages = {"com.lingxia.webview", "androidx.webkit"})
public final class EngineUseTest {
    /** Robolectric has no WebView APK, yet features the framework itself knows count as supported. */
    @Implements(WebViewFeature.class)
    public static final class NoWebViewFeatures {
        @Implementation
        protected static boolean isFeatureSupported(String feature) { return false; }
    }

    private final Context context = RuntimeEnvironment.getApplication();
    private LxAppActivity activity;

    @Before
    public void show_a_dark_app() {
        ActivityInfo info = new ActivityInfo();
        ComponentName name = new ComponentName(context, LxAppActivity.class);
        info.name = name.getClassName();
        info.packageName = name.getPackageName();
        info.applicationInfo = context.getApplicationInfo();
        info.configChanges = ActivityInfo.CONFIG_UI_MODE;
        Shadows.shadowOf(context.getPackageManager()).addOrUpdateActivity(info);
        activity = Robolectric.buildActivity(LxAppActivity.class).get();
        ReflectionHelpers.setField(activity, "presenterReady", true);
        ReflectionHelpers.setStaticField(LxApp.class, "currentActivity", activity);
        activity.getDelegate().setLocalNightMode(AppCompatDelegate.MODE_NIGHT_YES);
        AndroidWebViewModule.INSTANCE.initialize(context, (permissions, done) -> Unit.INSTANCE);
    }

    @After
    public void forget() {
        ReflectionHelpers.setStaticField(LxApp.class, "currentActivity", null);
    }

    private void stays_dark_after(Runnable use) {
        activity.getResources().updateConfiguration(light(), null);
        assertEquals(Configuration.UI_MODE_NIGHT_NO, night());
        use.run();
        assertEquals(Configuration.UI_MODE_NIGHT_YES, night());
    }

    private Configuration light() {
        Configuration light = new Configuration(activity.getResources().getConfiguration());
        light.uiMode = (light.uiMode & ~Configuration.UI_MODE_NIGHT_MASK) | Configuration.UI_MODE_NIGHT_NO;
        return light;
    }

    private int night() {
        return activity.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
    }

    @Test
    public void making_a_page() {
        stays_dark_after(() -> new com.lingxia.lxapp.WebView(context));
    }

    @Test
    public void clearing_website_data() {
        stays_dark_after(() -> LingXiaWebView.clearSharedData(false, 1));
        stays_dark_after(() -> LingXiaWebView.clearSharedData(true, 2));
    }

    @Test
    public void a_web_view_in_a_dark_page_hears_dark_from_a_light_tree() {
        com.lingxia.lxapp.WebView web = new com.lingxia.lxapp.WebView(context);
        Configuration heard = new Configuration();
        web.addView(new android.view.View(context) {
            @Override protected void onConfigurationChanged(Configuration configuration) { heard.setTo(configuration); }
        });
        web.setPageDark(true);
        web.dispatchConfigurationChanged(light());
        assertEquals(Configuration.UI_MODE_NIGHT_YES, heard.uiMode & Configuration.UI_MODE_NIGHT_MASK);
    }
}
