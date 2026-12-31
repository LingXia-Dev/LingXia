package com.lingxia.webview;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.WebView;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.TextView;
import com.lingxia.lxapp.R;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.Shadows;
import org.robolectric.android.controller.ActivityController;
import org.robolectric.shadows.ShadowAlertDialog;

@RunWith(RobolectricTestRunner.class)
public final class JsDialogsTest {
    private final ActivityController<Activity> controller =
            Robolectric.buildActivity(Activity.class);
    private final List<String> given = new ArrayList<>();
    private WebView view;
    private JsDialogs dialogs;
    private int closed;

    @Before
    public void show() {
        Activity activity = controller.setup().get();
        FrameLayout host = new FrameLayout(activity);
        // As in the app: the view's own context knows no activity.
        view = new WebView(RuntimeEnvironment.getApplication());
        host.addView(view);
        activity.setContentView(host);
        dialogs = new JsDialogs(view, new JsDialogs.Gate() {
            @Override public String admit(String frameUrl) { return "a.test"; }
            @Override public void closed() { closed++; }
        });
        idle();
    }

    @After
    public void close() {
        controller.pause().stop().destroy();
    }

    private static void idle() {
        Shadows.shadowOf(Looper.getMainLooper()).idle();
    }

    private void ask() {
        dialogs.permission("https://a.test/", R.string.lx_browser_ask_camera,
                (yes, byPerson) -> given.add(yes + " " + byPerson));
        idle();
    }

    private void press(int button) {
        ShadowAlertDialog.getLatestAlertDialog().getButton(button).performClick();
        idle();
    }

    @Test
    public void a_font_change_resizes_the_page_and_keeps_the_open_question() throws Exception {
        LingXiaWebView page = new LingXiaWebView(view.getContext()) {
            @Override String admitJsDialog(String app, String path, long session, long id, String url) {
                return "a.test";
            }
        };
        ((ViewGroup) view.getParent()).addView(page);
        page.jsDialogs.login("https://a.test/", new LoginServer(
                "{\"name\":\"a.test\",\"elsewhere\":false,\"unprotected\":false}"),
                (accepted, byPerson, texts) -> given.add(accepted ? texts[0] : "cancel"));
        idle();
        AlertDialog old = ShadowAlertDialog.getLatestAlertDialog();
        fields(old.getWindow().getDecorView()).get(0).setText("typed");
        android.content.res.Configuration next = new android.content.res.Configuration(page.getResources().getConfiguration());
        next.fontScale = 1.5f;
        page.dispatchConfigurationChanged(next);
        assertEquals(150, page.getSettings().getTextZoom());
        idle();
        assertFalse(old.isShowing());
        assertTrue(given.isEmpty());
        press(AlertDialog.BUTTON_POSITIVE);
        assertEquals(Collections.singletonList("typed"), given);
        ((ViewGroup) page.getParent()).removeView(page);
        page.destroy();
    }

    @Test
    public void only_the_person_s_own_answer_counts_as_one() {
        ask();
        press(AlertDialog.BUTTON_POSITIVE);
        ask();
        press(AlertDialog.BUTTON_NEGATIVE);
        ask();
        ShadowAlertDialog.getLatestAlertDialog().cancel();
        idle();
        ask();
        dialogs.dismissAll();
        idle();
        assertEquals(java.util.Arrays.asList(
                "true true", "false true", "false true", "false false"), given);
        assertEquals("each let go of the gate once", 4, closed);
        assertFalse(ShadowAlertDialog.getLatestAlertDialog().isShowing());
    }

    @Test
    public void a_view_off_the_screen_asks_nothing() {
        ((ViewGroup) view.getParent()).removeView(view);
        ask();
        assertEquals(Collections.singletonList("false false"), given);
        assertNull(ShadowAlertDialog.getLatestAlertDialog());
        assertEquals(0, closed);
    }

    @Test
    public void a_view_that_is_hidden_asks_nothing() {
        ((View) view.getParent()).setVisibility(View.GONE);
        ask();
        assertNull(ShadowAlertDialog.getLatestAlertDialog());
        ((View) view.getParent()).setVisibility(View.VISIBLE);
        view.setVisibility(View.INVISIBLE);
        ask();
        assertTrue("under the start page", ShadowAlertDialog.getLatestAlertDialog().isShowing());
        assertEquals(Collections.singletonList("false false"), given);
    }

    @Test
    public void a_login_names_the_server_warns_and_hands_over_both_fields() throws Exception {
        String name = "http://a-very-long-name-that-does-not-fit.on-one-line.of-the-title.test:8080";
        dialogs.login("https://a.test/", new LoginServer(
                "{\"name\":\"" + name + "\",\"elsewhere\":true,\"unprotected\":true}"),
                (accepted, byPerson, texts) -> given.add(accepted + texts[0] + "/" + texts[1]));
        idle();
        AlertDialog dialog = ShadowAlertDialog.getLatestAlertDialog();
        TextView title = dialog.findViewById(
                view.getResources().getIdentifier("alertTitle", "id", "android"));
        assertEquals(name, title.getText().toString());
        assertNull("its end says whose it is", title.getEllipsize());
        String message = Shadows.shadowOf(dialog).getMessage().toString();
        assertTrue(message.contains(
                view.getContext().getString(R.string.lx_browser_ask_login_elsewhere)));
        assertTrue(message.contains(
                view.getContext().getString(R.string.lx_browser_login_unprotected)));

        List<EditText> fields = fields(dialog.getWindow().getDecorView());
        fields.get(0).setText("me");
        fields.get(1).setText("pw");
        press(AlertDialog.BUTTON_POSITIVE);
        assertEquals(Collections.singletonList("trueme/pw"), given);
    }

    @Test
    public void a_sign_in_counts_as_one_of_a_row_only_when_it_is_canceled() throws Exception {
        LoginServer server = new LoginServer(
                "{\"name\":\"https://a.test\",\"elsewhere\":false,\"unprotected\":false}");
        JsDialogs.Reply reply = (accepted, byPerson, texts) -> given.add(accepted + " " + byPerson);
        for (int wrong = 0; wrong < 4; wrong++) {
            dialogs.login("https://a.test/", server, reply);
            idle();
            press(AlertDialog.BUTTON_POSITIVE);
        }
        assertEquals(Collections.nCopies(4, "true true"), given);
        assertEquals("a wrong password", 0, closed);

        dialogs.login("https://a.test/", server, reply);
        idle();
        press(AlertDialog.BUTTON_NEGATIVE);
        assertEquals("Cancel", 1, closed);

        dialogs.login("https://a.test/", server, reply);
        idle();
        dialogs.dismissAll();
        idle();
        assertEquals("taken away", 2, closed);
        assertEquals("false false", given.get(5));
    }

    private static List<EditText> fields(View view) {
        List<EditText> found = new ArrayList<>();
        if (view instanceof EditText) {
            found.add((EditText) view);
        } else if (view instanceof ViewGroup) {
            for (int i = 0; i < ((ViewGroup) view).getChildCount(); i++) {
                found.addAll(fields(((ViewGroup) view).getChildAt(i)));
            }
        }
        return found;
    }
}
