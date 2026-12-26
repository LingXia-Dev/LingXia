package com.lingxia.webview;

import static org.junit.Assert.assertEquals;

import java.util.Arrays;
import java.util.Collections;
import org.junit.Test;

public final class OwnStoreTest {
    @Test
    public void only_sign_ins_of_an_earlier_run_are_left_over() {
        assertEquals(
                Collections.singletonList("lingxia_ephemeral_1700000000000_2"),
                OwnStore.leftOver(
                        Arrays.asList("Default", "lingxia_ephemeral_1700000000000_2", "app_news")));
    }
}
