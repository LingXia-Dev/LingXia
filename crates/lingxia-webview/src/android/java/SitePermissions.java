package com.lingxia.webview;

import android.Manifest;
import android.webkit.GeolocationPermissions;
import android.webkit.PermissionRequest;
import android.webkit.ValueCallback;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * The browser's questions before a site gets the camera, the microphone or the location: the
 * person first, the system's permission after a yes. Main thread only.
 */
final class SitePermissions {
    static final String CAMERA = "camera";
    static final String MICROPHONE = "microphone";
    static final String CAMERA_AND_MICROPHONE = "camera_microphone";
    static final String LOCATION = "location";

    private static final List<String> LOCATION_PERMISSIONS = Collections.unmodifiableList(
            Arrays.asList(
                    Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION));

    interface Host {
        /** What the person answered before; null when nothing holds. */
        Boolean known(String origin, String question);

        void keep(String origin, String question, boolean yes);

        /** The permissions the app declares: any other can never be had. */
        Set<String> declared();

        /** Asks the person. The result takes the question away, answered as no. */
        Runnable ask(String origin, String question, Reply reply);

        /** The system's own permission. */
        void system(String[] permissions, ValueCallback<Boolean> granted);
    }

    interface Reply {
        void given(boolean yes, boolean byPerson);
    }

    /** One call of the engine; answered once, or never when the engine took it back. */
    private static final class Waiter {
        private ValueCallback<Boolean> answer;
        final Object request;

        Waiter(Object request, ValueCallback<Boolean> answer) {
            this.request = request;
            this.answer = answer;
        }

        void answer(boolean yes) {
            ValueCallback<Boolean> once = answer;
            answer = null;
            if (once != null) {
                once.onReceiveValue(yes);
            }
        }
    }

    private static final class Question {
        final List<Waiter> waiting = new ArrayList<>();
        Runnable close;
    }

    private final Host host;
    private final List<Waiter> waiters = new ArrayList<>();
    private final Map<String, Question> questions = new HashMap<>();

    SitePermissions(Host host) {
        this.host = host;
    }

    static boolean isLocation(String[] permissions) {
        return LOCATION_PERMISSIONS.containsAll(Arrays.asList(permissions));
    }

    void capture(PermissionRequest request) {
        List<String> resources = new ArrayList<>();
        List<String> permissions = new ArrayList<>();
        String[] asked = request.getResources();
        for (String resource : asked != null ? asked : new String[0]) {
            if (PermissionRequest.RESOURCE_VIDEO_CAPTURE.equals(resource)) {
                resources.add(resource);
                permissions.add(Manifest.permission.CAMERA);
            } else if (PermissionRequest.RESOURCE_AUDIO_CAPTURE.equals(resource)) {
                resources.add(resource);
                permissions.add(Manifest.permission.RECORD_AUDIO);
            }
        }
        boolean camera = permissions.contains(Manifest.permission.CAMERA);
        String question = !camera ? MICROPHONE
                : permissions.contains(Manifest.permission.RECORD_AUDIO)
                        ? CAMERA_AND_MICROPHONE : CAMERA;
        Waiter waiter = new Waiter(request, yes -> {
            if (yes) {
                request.grant(resources.toArray(new String[0]));
            } else {
                request.deny();
            }
        });
        boolean possible = !permissions.isEmpty() && host.declared().containsAll(permissions);
        String origin = request.getOrigin() != null ? request.getOrigin().toString() : "";
        ask(waiter, origin, question, possible, permissions);
    }

    void location(String origin, GeolocationPermissions.Callback callback) {
        Waiter waiter = new Waiter(LOCATION, yes -> callback.invoke(origin, yes, false));
        // The rough location is enough for a page.
        boolean possible = !Collections.disjoint(host.declared(), LOCATION_PERMISSIONS);
        ask(waiter, origin != null ? origin : "", LOCATION, possible, LOCATION_PERMISSIONS);
    }

    /** The engine took the request back: it may not be answered any more. */
    void captureCanceled(PermissionRequest request) {
        for (Waiter waiter : new ArrayList<>(waiters)) {
            if (waiter.request == request) {
                waiter.answer = null;
                leave(waiter);
            }
        }
    }

    /** The page no longer waits for its location. */
    void locationCanceled() {
        for (Waiter waiter : new ArrayList<>(waiters)) {
            if (waiter.request == LOCATION) {
                waiter.answer(false);
                leave(waiter);
            }
        }
    }

    /** The page went, or its view left the screen. */
    void refuseAll() {
        for (Waiter waiter : new ArrayList<>(waiters)) {
            waiter.answer(false);
            leave(waiter);
        }
    }

    private void ask(
            Waiter waiter, String origin, String question, boolean possible,
            List<String> permissions) {
        if (origin.isEmpty() || !possible) {
            waiter.answer(false);
            return;
        }
        waiters.add(waiter);
        Boolean known = host.known(origin, question);
        if (known != null) {
            settle(Collections.singletonList(waiter), origin, question, known, permissions);
            return;
        }
        String key = question + " " + origin;
        Question open = questions.get(key);
        if (open != null) {
            open.waiting.add(waiter);
            return;
        }
        Question asked = new Question();
        asked.waiting.add(waiter);
        questions.put(key, asked);
        Runnable close = host.ask(origin, question, (yes, byPerson) -> {
            questions.remove(key);
            if (byPerson) {
                host.keep(origin, question, yes);
            }
            settle(new ArrayList<>(asked.waiting), origin, question, yes, permissions);
        });
        asked.close = close;
    }

    private void settle(
            List<Waiter> waiting, String origin, String question, boolean yes,
            List<String> permissions) {
        if (!yes) {
            answer(waiting, false);
            return;
        }
        host.system(permissions.toArray(new String[0]), granted -> {
            boolean had = Boolean.TRUE.equals(granted);
            // Else the site could bring the system's question back without end, by a reload too.
            if (!had) {
                host.keep(origin, question, false);
            }
            answer(waiting, had);
        });
    }

    private void answer(List<Waiter> waiting, boolean yes) {
        for (Waiter each : waiting) {
            each.answer(yes);
            waiters.remove(each);
        }
    }

    /** A question nobody waits for any more goes. */
    private void leave(Waiter waiter) {
        waiters.remove(waiter);
        for (Question question : new ArrayList<>(questions.values())) {
            if (question.waiting.remove(waiter) && question.waiting.isEmpty()
                    && question.close != null) {
                question.close.run();
            }
        }
    }
}
