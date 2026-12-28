package com.lingxia.webview;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.graphics.Color;
import android.webkit.ValueCallback;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;

@RunWith(RobolectricTestRunner.class)
public final class WebGroundTest {
    private final List<ValueCallback<String>> asked = new ArrayList<>();
    private final List<Integer> laid = new ArrayList<>();
    private final WebGround ground = new WebGround(new WebGround.Page() {
        @Override public void evaluate(String script, ValueCallback<String> result) {
            asked.add(result);
        }

        @Override public void lay(int color) { laid.add(color); }
    });

    @Test
    public void white_comes_once_with_the_first_document_that_painted() {
        ground.look();
        ground.look();
        asked.get(0).onReceiveValue("false");
        assertFalse("nothing painted, or not a web document", ground.isWhite());

        ground.look();
        asked.get(1).onReceiveValue("true");
        asked.get(2).onReceiveValue("true");
        assertTrue(ground.isWhite());
        assertEquals(Collections.singletonList(Color.WHITE), laid);

        ground.look();
        assertEquals("settled for good", 3, asked.size());
    }
}
