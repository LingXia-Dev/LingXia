package com.lingxia.view;

import java.util.ArrayList;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.annotation.Config;
import static org.junit.Assert.assertEquals;

/** Navigation and chrome both wait on a page's next frame; neither may lose the other's wait. */
@RunWith(RobolectricTestRunner.class)
@Config(manifest = Config.NONE, sdk = 28)
public class GpuPresentationWaitersTest {
    @Test public void everyWaiterIsAnsweredAndADisposedPageAnswersAtOnce() {
        GpuNative.load();
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:waiters", null);
        ArrayList<String> answers = new ArrayList<>();
        view.afterNextPresentation(ok -> answers.add("navigation " + ok));
        view.afterNextPresentation(ok -> answers.add("chrome " + ok));
        view.dispose();
        assertEquals(java.util.Arrays.asList("navigation false", "chrome false"), answers);
        view.afterNextPresentation(ok -> answers.add("late " + ok));
        assertEquals("late false", answers.get(2));
    }

    @Test public void pausingOrParkingAPageReleasesPendingPresentationAndFrameWaiters() {
        GpuNative.load();
        GpuView view = new GpuView(RuntimeEnvironment.getApplication(), "", "test:waiters:park", null);
        view.resume();
        ArrayList<String> answers = new ArrayList<>();
        view.afterNextPresentation(ok -> answers.add("next " + ok));
        view.afterCurrentFrame(ok -> answers.add("current " + ok));
        view.pause();
        assertEquals(java.util.Arrays.asList("next false", "current false"), answers);

        view.resume();
        view.afterNextPresentation(ok -> answers.add("park-next " + ok));
        view.afterCurrentFrame(ok -> answers.add("park-current " + ok));
        view.park();
        assertEquals(
            java.util.Arrays.asList("next false", "current false", "park-next false", "park-current false"),
            answers
        );
        view.dispose();
    }
}
