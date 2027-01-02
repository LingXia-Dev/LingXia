package com.lingxia.webview;

import static org.junit.Assert.assertEquals;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import org.junit.Test;

public class WebAppearanceTest {
    private static List<String> told(boolean theme, boolean force, boolean... darks) {
        List<String> calls = new ArrayList<>();
        WebAppearance.Darkening webView = new WebAppearance.Darkening() {
            @Override public boolean followsTheme() { return theme; }
            @Override public boolean followsForceDark() { return force; }
            @Override public void neverInvert() { calls.add("never invert"); }
            @Override public void forceDark(boolean on) { calls.add(on ? "dark" : "light"); }
        };
        for (boolean dark : darks) WebAppearance.tell(webView, dark);
        return calls;
    }

    @Test public void anOldWebViewHearsEachAppearanceAndNeverInvertsThePage() {
        assertEquals(Arrays.asList("never invert", "dark", "never invert", "light"), told(false, true, true, false));
    }

    @Test public void aWebViewThatFollowsItsThemeIsLeftToIt() {
        assertEquals(new ArrayList<String>(), told(true, true, true, false));
    }

    @Test public void withoutAWayToForbidInvertingNothingIsForced() {
        assertEquals(new ArrayList<String>(), told(false, false, true));
    }
}
