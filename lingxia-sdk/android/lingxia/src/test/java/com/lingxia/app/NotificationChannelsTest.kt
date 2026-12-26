package com.lingxia.app

import android.app.NotificationManager
import android.content.Context
import com.lingxia.lxapp.LxApp
import java.util.Locale
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], manifest = Config.NONE)
class NotificationChannelsTest {
    private val processLocale = Locale.getDefault()
    private val context: Context = RuntimeEnvironment.getApplication()
    private val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    @After fun restore() = Locale.setDefault(processLocale)

    private fun name(id: String) = manager.getNotificationChannel(id)?.name

    @Test
    fun theChannelsAPersonSeesTakeTheNewLanguageAndNoOtherAppears() {
        Locale.setDefault(Locale.US)
        NotificationChannels.ensure(context, NotificationChannels.LOCAL)
        NotificationChannels.ensure(context, NotificationChannels.LOCAL_SILENT)
        assertEquals("Notifications", name(NotificationChannels.LOCAL))
        assertEquals("Silent notifications", name(NotificationChannels.LOCAL_SILENT))

        Locale.setDefault(Locale.SIMPLIFIED_CHINESE)
        NotificationChannels.rename(context)
        assertEquals("通知", name(NotificationChannels.LOCAL))
        assertEquals("静默通知", name(NotificationChannels.LOCAL_SILENT))
        assertNull(name(NotificationChannels.UPDATE))
    }

    @Test
    fun theSilentChannelMakesNoSound() {
        NotificationChannels.ensure(context, NotificationChannels.LOCAL)
        NotificationChannels.ensure(context, NotificationChannels.LOCAL_SILENT)
        assertNull(manager.getNotificationChannel(NotificationChannels.LOCAL_SILENT).sound)
        assertNotNull(manager.getNotificationChannel(NotificationChannels.LOCAL).sound)
    }

    @Test
    fun aPostWithoutTheRuntimeLeavesANameInTheAppsLanguage() {
        assertNull(LxApp.homeAppId)
        Locale.setDefault(Locale.SIMPLIFIED_CHINESE)
        NotificationChannels.ensure(context, NotificationChannels.LOCAL)
        Locale.setDefault(Locale.US)
        NotificationChannels.ensure(context, NotificationChannels.LOCAL)
        assertEquals("通知", name(NotificationChannels.LOCAL))
    }
}
