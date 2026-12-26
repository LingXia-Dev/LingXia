package com.lingxia.lxapp

import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class LxAppNavigateTest {
    @Test
    fun aNavigationBeforeTheActivityExistsIsLeftToItsFirstScreen() {
        // onLaunch may relaunch elsewhere while the home activity is still being created.
        assertNull(LxApp.getCurrentActivity())
        assertTrue(LxApp.navigate("home", "home:pages/login#1", 0))
    }
}
