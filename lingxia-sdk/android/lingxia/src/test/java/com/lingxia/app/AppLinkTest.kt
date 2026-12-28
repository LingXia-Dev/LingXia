package com.lingxia.app

import android.content.Intent
import android.net.Uri
import com.lingxia.lxapp.LxApp
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.annotation.LooperMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], shadows = [AppLinkTest.Core::class], instrumentedPackages = ["com.lingxia.app"])
@LooperMode(LooperMode.Mode.PAUSED)
class AppLinkTest {
    @Implements(NativeApi::class)
    class Core {
        companion object {
            val received = mutableListOf<String>()

            @JvmStatic
            @Implementation
            fun onAppLinkReceived(url: String): Int {
                received.add(url)
                return 1
            }
        }
    }

    @Before
    fun beforeStartup() {
        Core.received.clear()
        LxApp.homeAppId = null
    }

    @Test
    fun aHostThatTakesOverLinksKeepsTheIntent() {
        val launcher = Robolectric.buildActivity(BootstrapHomeWatchTest.Bootstrap::class.java).setup()
        try {
            val original = launcher.get().intent
            Lingxia.quickStart(launcher.get(), deliverAppLinks = false)
            LxApp.homeAppId = "home"
            launcher.newIntent(Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com/orders/7")))
            assertEquals(original, launcher.get().intent)
            assertEquals(emptyList<String>(), Core.received)
        } finally {
            LxApp.homeAppId = null
            launcher.close()
        }
    }

    @Test
    fun eachNewIntentReachesTheRuntimeOnceEvenIfTheHostForwardsIt() {
        val launcher = Robolectric.buildActivity(BootstrapHomeWatchTest.Bootstrap::class.java).setup()
        val url = "https://example.com/orders/7"
        fun tap() = Intent(Intent.ACTION_VIEW, Uri.parse(url))
        try {
            Lingxia.quickStart(launcher.get())
            launcher.newIntent(tap())
            assertEquals(emptyList<String>(), Core.received)
            LxApp.homeAppId = "home"
            Lingxia.handleAppLink(launcher.get().intent)
            assertEquals(listOf(url), Core.received)

            val next = tap()
            launcher.newIntent(next)
            assertEquals(listOf(url, url), Core.received)
            Lingxia.handleAppLink(next)
            assertEquals(listOf(url, url), Core.received)
        } finally {
            LxApp.homeAppId = null
            launcher.close()
        }
    }
}
