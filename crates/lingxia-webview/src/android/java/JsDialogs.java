package com.lingxia.webview;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.res.Configuration;
import android.text.InputType;
import android.util.Log;
import android.view.View;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.WebView;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import com.lingxia.app.Lingxia;
import com.lingxia.lxapp.R;
import com.lingxia.lxapp.WebViews;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.Map;

/**
 * A page's alert, confirm and prompt, and our own questions about its site. The engine's own need
 * a WebView created with an Activity, and ours are not; it also leaves them on screen when the
 * WebView goes. Main thread only.
 */
final class JsDialogs {
    private static final String TAG = "LingXiaJsDialogs";

    /** Decided by the runtime, which every platform asks. */
    interface Gate {
        /** The dialog's title, or null to answer it as Cancel, unseen. */
        String admit(String frameUrl);

        /** Counts the dialog that is gone as one of a row. */
        void closed();
    }

    /** What closed a dialog; `texts` holds its fields. */
    interface Reply {
        void given(boolean accepted, boolean byPerson, String[] texts);
    }

    /** One dialog: every way it can end comes here, and the first counts. */
    private static final class Open {
        final Reply reply;
        final boolean login;
        AlertDialog dialog;
        Runnable refresh;

        Open(Reply reply, boolean login) {
            this.reply = reply;
            this.login = login;
        }
    }

    private static final class Content {
        String title;
        String message;
        int question;
        boolean unprotected;
        int ok = R.string.lx_common_ok;
        /** 0: the dialog has one button. */
        int cancel = R.string.lx_common_cancel;
        boolean login;
        /** Text the only field starts with; null without one. */
        String text;
    }

    private final WebView webView;
    private final Gate gate;
    private final Map<Open, Boolean> open = new IdentityHashMap<>();

    JsDialogs(WebView webView, Gate gate) {
        this.webView = webView;
        this.gate = gate;
    }

    void alert(String frameUrl, String message, JsResult result) {
        Content content = new Content();
        content.message = message;
        content.cancel = 0;
        show(frameUrl, content, reply(result));
    }

    void confirm(String frameUrl, String message, JsResult result) {
        Content content = new Content();
        content.message = message;
        show(frameUrl, content, reply(result));
    }

    void prompt(String frameUrl, String message, String defaultValue, JsPromptResult result) {
        Content content = new Content();
        content.message = message;
        content.text = defaultValue != null ? defaultValue : "";
        show(frameUrl, content, reply(result));
    }

    /** Our own question about a site. Running the result takes it away, answered as no. */
    Runnable permission(String origin, int message, SitePermissions.Reply reply) {
        Content content = new Content();
        content.question = message;
        content.ok = R.string.lx_browser_allow;
        content.cancel = R.string.lx_browser_dont_allow;
        return show(origin, content, (accepted, byPerson, texts) -> reply.given(accepted, byPerson));
    }

    /** Who the person is, asked for a server; the texts are the user name and the password. */
    void login(String pageUrl, LoginServer server, Reply reply) {
        Content content = new Content();
        content.title = server.name;
        content.question = server.elsewhere
                ? R.string.lx_browser_ask_login_elsewhere : R.string.lx_browser_ask_login;
        content.unprotected = server.unprotected;
        content.ok = R.string.lx_browser_sign_in;
        content.login = true;
        show(pageUrl, content, reply);
    }

    /** Takes every dialog off the screen and answers it as Cancel. */
    void dismissAll() {
        for (Open each : new ArrayList<>(open.keySet())) {
            dismiss(each);
        }
    }

    private void dismiss(Open each) {
        answer(each, false, false, new String[0]);
        if (each.dialog != null) {
            each.dialog.dismiss();
        }
    }

    private static Reply reply(JsResult result) {
        return (accepted, byPerson, texts) -> {
            if (!accepted) {
                result.cancel();
            } else if (result instanceof JsPromptResult && texts.length > 0) {
                ((JsPromptResult) result).confirm(texts[0]);
            } else {
                result.confirm();
            }
        };
    }

    private String text(int id) {
        return Lingxia.localizedString(webView.getContext(), id);
    }

    private Runnable show(String frameUrl, Content content, Reply reply) {
        Open asked = new Open(reply, content.login);
        Activity activity = WebViews.activityOf(webView);
        boolean onScreen = activity != null && !activity.isFinishing() && !activity.isDestroyed()
                && inSight();
        String title = onScreen ? gate.admit(frameUrl != null ? frameUrl : "") : null;
        if (title == null) {
            Log.i(TAG, "Answered a dialog unseen");
            reply.given(false, false, new String[0]);
            return () -> { };
        }
        configuration = new Configuration(activity.getResources().getConfiguration());
        language = Lingxia.getDisplayLanguage();
        open.put(asked, true);
        present(asked, activity, content, title, new ArrayList<>());
        return () -> dismiss(asked);
    }

    private Configuration configuration;
    private String language;

    void refresh(Configuration next) {
        if (open.isEmpty()) return;
        String display = Lingxia.getDisplayLanguage();
        if (configuration.diff(next) == 0 && display.equals(language)) return;
        configuration.setTo(next);
        language = display;
        for (Open asked : new ArrayList<>(open.keySet())) {
            if (asked.dialog.isShowing()) asked.refresh.run();
        }
    }

    private void present(Open asked, Activity activity, Content content, String title, ArrayList<EditText> previous) {
        String message = content.question == 0 ? content.message : text(content.question);
        if (content.unprotected) message += "\n\n" + text(R.string.lx_browser_login_unprotected);
        AlertDialog.Builder builder = new AlertDialog.Builder(activity)
                .setTitle(content.title != null ? content.title : title)
                .setMessage(message);
        ArrayList<EditText> fields = new ArrayList<>();
        if (content.login) {
            fields.add(field(activity, InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS,
                    text(R.string.lx_browser_user_name)));
            fields.add(field(activity, InputType.TYPE_TEXT_VARIATION_PASSWORD,
                    text(R.string.lx_browser_password)));
        } else if (content.text != null) {
            EditText field = field(activity, 0, null);
            field.setText(content.text);
            field.setSelection(field.length());
            fields.add(field);
        }
        if (!fields.isEmpty()) {
            LinearLayout column = new LinearLayout(activity);
            column.setOrientation(LinearLayout.VERTICAL);
            int inset = Math.round(20 * activity.getResources().getDisplayMetrics().density);
            column.setPadding(inset, 0, inset, 0);
            for (EditText field : fields) {
                column.addView(field, new LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT));
            }
            builder.setView(column);
        }
        builder.setPositiveButton(text(content.ok), (dialog, which) -> {
            String[] texts = new String[fields.size()];
            for (int i = 0; i < texts.length; i++) {
                texts[i] = fields.get(i).getText().toString();
            }
            answer(asked, true, true, texts);
        });
        if (content.cancel != 0) {
            builder.setNegativeButton(text(content.cancel),
                    (dialog, which) -> answer(asked, false, true, new String[0]));
        }
        // Back is how a person says Cancel.
        builder.setOnCancelListener(canceled -> answer(asked, false, true, new String[0]));
        AlertDialog dialog = builder.create();
        dialog.setCanceledOnTouchOutside(false);
        // Taken away: whatever the person did not answer.
        dialog.setOnDismissListener(dismissed -> answer(asked, false, false, new String[0]));
        asked.dialog = dialog;
        asked.refresh = () -> {
            // Rebuild the window without answering the question or taking another admission.
            dialog.setOnDismissListener(null);
            dialog.dismiss();
            present(asked, activity, content, title, fields);
        };
        try {
            dialog.show();
            showWholeTitle(dialog);
            for (int i = 0; i < previous.size(); i++) {
                EditText old = previous.get(i), field = fields.get(i);
                field.setText(old.getText());
                field.setSelection(old.getSelectionStart(), old.getSelectionEnd());
                if (old.hasFocus()) field.requestFocus();
            }
        } catch (RuntimeException e) {
            Log.w(TAG, "Could not show a dialog", e);
            answer(asked, false, false, new String[0]);
        }
    }

    /**
     * Neither the view nor what it is in is hidden. The view alone may be `INVISIBLE`: the start
     * page still lies over a tab when the server of its first load asks for a password.
     */
    private boolean inSight() {
        return webView.isAttachedToWindow() && webView.getVisibility() != View.GONE
                && webView.getParent() instanceof View && ((View) webView.getParent()).isShown();
    }

    private static EditText field(Activity activity, int variation, String hint) {
        EditText field = new EditText(activity);
        field.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        field.setHint(hint);
        return field;
    }

    /** Cut off, a long host would hide its end, which says whose it is. */
    private static void showWholeTitle(AlertDialog dialog) {
        int id = dialog.getContext().getResources().getIdentifier("alertTitle", "id", "android");
        TextView title = id != 0 ? dialog.findViewById(id) : null;
        if (title != null) {
            title.setSingleLine(false);
            title.setMaxLines(Integer.MAX_VALUE);
            title.setEllipsize(null);
        }
    }

    private void answer(Open asked, boolean accepted, boolean byPerson, String[] texts) {
        if (open.remove(asked) == null) {
            return;
        }
        // Who typed a password is not being held in a row of dialogs, wrong as it may be.
        if (!asked.login || !accepted) {
            gate.closed();
        }
        asked.reply.given(accepted, byPerson, texts);
    }
}
