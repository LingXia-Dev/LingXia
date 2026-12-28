package com.lingxia.webview;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import android.Manifest;
import android.net.Uri;
import android.webkit.PermissionRequest;
import android.webkit.ValueCallback;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;

@RunWith(RobolectricTestRunner.class)
public final class SitePermissionsTest {
    private static final String SITE = "https://a.test/";
    private static final String VIDEO = PermissionRequest.RESOURCE_VIDEO_CAPTURE;
    private static final String AUDIO = PermissionRequest.RESOURCE_AUDIO_CAPTURE;

    private final FakeHost host = new FakeHost();
    private final SitePermissions permissions = new SitePermissions(host);

    private static final class FakeHost implements SitePermissions.Host {
        final Map<String, Boolean> kept = new HashMap<>();
        final Set<String> declared = new HashSet<>(Arrays.asList(
                Manifest.permission.CAMERA,
                Manifest.permission.RECORD_AUDIO,
                Manifest.permission.ACCESS_COARSE_LOCATION));
        final List<String> asked = new ArrayList<>();
        final List<ValueCallback<Boolean>> system = new ArrayList<>();
        SitePermissions.Reply reply;
        int closed;

        @Override public Boolean known(String origin, String question) {
            return kept.get(origin + question);
        }

        @Override public void keep(String origin, String question, boolean yes) {
            kept.put(origin + question, yes);
        }

        @Override public Set<String> declared() {
            return declared;
        }

        @Override public Runnable ask(
                String origin, String question, SitePermissions.Reply reply) {
            asked.add(question);
            this.reply = reply;
            return () -> {
                closed++;
                reply.given(false, false);
            };
        }

        @Override public void system(String[] permissions, ValueCallback<Boolean> granted) {
            system.add(granted);
        }
    }

    /** As the engine's: a second answer is an error. */
    private static final class Capture extends PermissionRequest {
        private final String[] resources;
        String answer = "";

        Capture(String... resources) {
            this.resources = resources;
        }

        @Override public Uri getOrigin() { return Uri.parse(SITE); }
        @Override public String[] getResources() { return resources; }
        @Override public void grant(String[] granted) {
            answer += "grant" + Arrays.toString(granted);
        }
        @Override public void deny() { answer += "deny"; }
    }

    @Test
    public void the_system_is_asked_only_after_the_person_said_yes() {
        Capture request = new Capture(VIDEO, AUDIO, PermissionRequest.RESOURCE_MIDI_SYSEX);
        permissions.capture(request);
        assertEquals(
                Collections.singletonList(SitePermissions.CAMERA_AND_MICROPHONE), host.asked);
        assertTrue(host.system.isEmpty());

        host.reply.given(true, true);
        assertEquals("", request.answer);
        host.system.get(0).onReceiveValue(true);
        assertEquals("only what was asked about",
                "grant" + Arrays.toString(new String[] {VIDEO, AUDIO}), request.answer);
    }

    @Test
    public void an_answer_of_the_person_holds_for_its_own_question() {
        permissions.capture(new Capture(VIDEO));
        host.reply.given(true, true);
        host.system.get(0).onReceiveValue(true);

        Capture again = new Capture(VIDEO);
        permissions.capture(again);
        assertEquals(1, host.asked.size());
        host.system.get(1).onReceiveValue(true);
        assertTrue(again.answer.startsWith("grant"));

        permissions.capture(new Capture(AUDIO));
        assertEquals("another question is asked", 2, host.asked.size());
        host.reply.given(false, true);
        Capture refused = new Capture(AUDIO);
        permissions.capture(refused);
        assertEquals("deny", refused.answer);
        assertEquals(2, host.asked.size());
    }

    @Test
    public void a_no_of_the_system_holds_as_one_of_the_person() {
        permissions.capture(new Capture(VIDEO));
        host.reply.given(true, true);
        host.system.get(0).onReceiveValue(false);

        Capture again = new Capture(VIDEO);
        permissions.capture(again);
        assertEquals("deny", again.answer);
        assertEquals("nobody is asked", 1, host.asked.size());
        assertEquals(1, host.system.size());

        host.kept.clear();
        permissions.capture(new Capture(VIDEO));
        assertEquals("the person loaded something", 2, host.asked.size());
        host.reply.given(true, true);
        permissions.refuseAll();
        host.system.get(1).onReceiveValue(false);
        assertEquals("also when the page that asked is gone", false, host.kept.get(SITE + "camera"));
    }

    @Test
    public void a_question_the_person_never_answered_leaves_nothing_behind() {
        Capture request = new Capture(VIDEO);
        permissions.capture(request);
        host.reply.given(false, false);
        assertEquals("deny", request.answer);
        assertTrue(host.kept.isEmpty());
    }

    @Test
    public void what_the_app_does_not_declare_is_refused_unasked() {
        host.declared.clear();
        Capture camera = new Capture(VIDEO);
        permissions.capture(camera);
        List<Boolean> location = new ArrayList<>();
        permissions.location(SITE, (origin, allow, retain) -> location.add(allow));
        Capture nothing = new Capture(PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID);
        permissions.capture(nothing);

        assertEquals("deny", camera.answer);
        assertEquals("deny", nothing.answer);
        assertEquals(Collections.singletonList(false), location);
        assertTrue(host.asked.isEmpty());
    }

    @Test
    public void requests_for_the_same_share_one_question() {
        Capture first = new Capture(VIDEO);
        Capture second = new Capture(VIDEO);
        permissions.capture(first);
        permissions.capture(second);
        assertEquals(1, host.asked.size());
        host.reply.given(true, true);
        assertEquals("the system too is asked once", 1, host.system.size());
        host.system.get(0).onReceiveValue(false);
        assertEquals("deny", first.answer);
        assertEquals("deny", second.answer);
    }

    @Test
    public void a_request_the_engine_took_back_is_never_answered() {
        Capture gone = new Capture(VIDEO);
        Capture stays = new Capture(VIDEO);
        permissions.capture(gone);
        permissions.capture(stays);
        permissions.captureCanceled(gone);
        assertEquals("another one waits", 0, host.closed);
        permissions.captureCanceled(stays);
        assertEquals("nobody waits: the question goes", 1, host.closed);
        assertEquals("", gone.answer + stays.answer);

        Capture atTheSystem = new Capture(AUDIO);
        permissions.capture(atTheSystem);
        host.reply.given(true, true);
        permissions.captureCanceled(atTheSystem);
        host.system.get(0).onReceiveValue(true);
        assertEquals("", atTheSystem.answer);
    }

    @Test
    public void a_location_no_longer_wanted_is_answered_once() {
        List<Boolean> answers = new ArrayList<>();
        permissions.location(SITE, (origin, allow, retain) -> answers.add(allow));
        permissions.locationCanceled();
        assertEquals(1, host.closed);
        host.reply.given(true, true);
        assertEquals(Collections.singletonList(false), answers);
    }

    @Test
    public void the_end_of_the_page_refuses_whatever_waits_once() {
        Capture asked = new Capture(VIDEO);
        permissions.capture(asked);
        Capture atTheSystem = new Capture(AUDIO);
        permissions.capture(atTheSystem);
        host.reply.given(true, true);

        permissions.refuseAll();
        host.system.get(0).onReceiveValue(true);
        assertEquals("deny", asked.answer);
        assertEquals("deny", atTheSystem.answer);
        assertEquals(1, host.closed);
    }
}
