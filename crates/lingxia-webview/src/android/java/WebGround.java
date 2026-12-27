package com.lingxia.webview;

import android.graphics.Color;

/**
 * White under a web document that paints nothing itself, as in a browser. It comes with the first
 * document that has painted, not before, so that a dark one does not flash while its styles load.
 * Over it the engine paints its own dark canvas for `color-scheme: dark`. Main thread only.
 */
final class WebGround {
    private static final String PAINTED =
            "(performance.getEntriesByType('paint').length > 0"
                    + " || document.readyState === 'complete')"
                    + " && !['about:', 'lx:', 'lingxia:'].includes(location.protocol)";

    interface Page {
        void evaluate(String script, android.webkit.ValueCallback<String> result);

        void lay(int color);
    }

    private final Page page;
    private boolean white;

    WebGround(Page page) {
        this.page = page;
    }

    boolean isWhite() {
        return white;
    }

    /** Something of a document may have been painted. */
    void look() {
        if (white) {
            return;
        }
        page.evaluate(PAINTED, result -> {
            if ("true".equals(result) && !white) {
                white = true;
                page.lay(Color.WHITE);
            }
        });
    }
}
