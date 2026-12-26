package com.lingxia.webview;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.ContextWrapper;
import android.text.InputType;
import android.util.Log;
import android.view.View;
import android.view.ViewParent;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.WebView;
import android.widget.EditText;
import android.widget.FrameLayout;
import com.lingxia.app.Lingxia;
import com.lingxia.lxapp.R;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.Map;

/**
 * A page's alert, confirm and prompt. The engine's own need a WebView created with an Activity,
 * and ours are not; it also leaves them on screen when the WebView goes. Main thread only.
 */
final class JsDialogs {
    private static final String TAG = "LingXiaJsDialogs";

    /** Decided by the runtime, which every platform asks. */
    interface Gate {
        /** The dialog's title, or null to answer it as Cancel, unseen. */
        String admit(String frameUrl);

        /** An admitted dialog was answered. */
        void closed();
    }

    private final WebView webView;
    private final Gate gate;
    private final Map<JsResult, AlertDialog> open = new IdentityHashMap<>();

    JsDialogs(WebView webView, Gate gate) {
        this.webView = webView;
        this.gate = gate;
    }

    void alert(String frameUrl, String message, JsResult result) {
        show(frameUrl, message, null, false, result);
    }

    void confirm(String frameUrl, String message, JsResult result) {
        show(frameUrl, message, null, true, result);
    }

    void prompt(String frameUrl, String message, String defaultValue, JsPromptResult result) {
        show(frameUrl, message, defaultValue != null ? defaultValue : "", true, result);
    }

    /** Takes every dialog off the screen and answers it as Cancel. */
    void dismissAll() {
        for (JsResult result : new ArrayList<>(open.keySet())) {
            AlertDialog dialog = open.get(result);
            answer(result, false, null);
            if (dialog != null) {
                dialog.dismiss();
            }
        }
    }

    private void show(
            String frameUrl, String message, String text, boolean cancelable, JsResult result) {
        Activity activity = activityOf(webView);
        boolean onScreen = activity != null && !activity.isFinishing() && !activity.isDestroyed()
                && webView.isAttachedToWindow();
        String title = onScreen ? gate.admit(frameUrl != null ? frameUrl : "") : null;
        if (title == null) {
            Log.i(TAG, "Answered a JavaScript dialog unseen");
            result.cancel();
            return;
        }
        AlertDialog.Builder builder = new AlertDialog.Builder(activity)
                .setTitle(title)
                .setMessage(message);
        EditText field = text != null ? new EditText(activity) : null;
        if (field != null) {
            field.setInputType(InputType.TYPE_CLASS_TEXT);
            field.setText(text);
            field.setSelection(field.length());
            FrameLayout frame = new FrameLayout(activity);
            int inset = Math.round(20 * activity.getResources().getDisplayMetrics().density);
            frame.setPadding(inset, 0, inset, 0);
            frame.addView(field);
            builder.setView(frame);
        }
        builder.setPositiveButton(
                Lingxia.localizedString(activity, R.string.lx_common_ok),
                (dialog, which) ->
                        answer(result, true, field != null ? field.getText().toString() : null));
        if (cancelable) {
            builder.setNegativeButton(
                    Lingxia.localizedString(activity, R.string.lx_common_cancel), null);
        }
        AlertDialog dialog = builder.create();
        dialog.setCanceledOnTouchOutside(false);
        // Back, Cancel, or taken away: whatever OK did not answer.
        dialog.setOnDismissListener(dismissed -> answer(result, false, null));
        open.put(result, dialog);
        try {
            dialog.show();
        } catch (RuntimeException e) {
            Log.w(TAG, "Could not show a JavaScript dialog", e);
            answer(result, false, null);
        }
    }

    private void answer(JsResult result, boolean accepted, String text) {
        if (open.remove(result) == null) {
            return;
        }
        gate.closed();
        if (!accepted) {
            result.cancel();
        } else if (result instanceof JsPromptResult && text != null) {
            ((JsPromptResult) result).confirm(text);
        } else {
            result.confirm();
        }
    }

    /** The activity a view is in: its own context is the application's, its parents' are not. */
    private static Activity activityOf(View view) {
        View current = view;
        while (current != null) {
            for (Context context = current.getContext(); context instanceof ContextWrapper;
                    context = ((ContextWrapper) context).getBaseContext()) {
                if (context instanceof Activity) {
                    return (Activity) context;
                }
            }
            ViewParent parent = current.getParent();
            current = parent instanceof View ? (View) parent : null;
        }
        return null;
    }
}
