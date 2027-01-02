package com.lingxia.lxapp.APIs

import android.Manifest
import android.app.AlarmManager
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import com.lingxia.app.Lingxia
import com.lingxia.app.NotificationChannels
import com.lingxia.lxapp.LxApp
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.util.ReflectionHelpers
import java.time.Duration

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35])
class LxAppNotificationTest {
    private val app: Application = RuntimeEnvironment.getApplication()
    private val alarms = app.getSystemService(Context.ALARM_SERVICE) as AlarmManager
    private val notifications = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    private val due = System.currentTimeMillis() + 60_000

    private var passed = 0L

    /** Robolectric's clock moves only the system's classes. */
    private fun pass(time: Duration) {
        passed += time.toMillis()
    }

    @Before
    fun allowNotifications() {
        LxAppNotification.now = { System.currentTimeMillis() + passed }
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        ReflectionHelpers.setStaticField(Lingxia::class.java, "appContext", app)
    }

    @After
    fun giveTheClockBack() {
        LxAppNotification.now = System::currentTimeMillis
    }

    @After
    fun dropRuntimeContext() {
        ReflectionHelpers.setStaticField(Lingxia::class.java, "appContext", null)
        // Another test class of this process may have left its home open.
        LxApp.homeAppId = null
    }

    private fun schedule(id: String, at: Long = due, token: String = id) {
        assertEquals("scheduled", LxAppNotification.show(id, "Title $id", "Body $id", token, at, true, false, true))
    }

    @Suppress("DEPRECATION")
    private fun takeAlarm(): Intent {
        val pending = requireNotNull(shadowOf(alarms).scheduledAlarms.single().operation)
        alarms.cancel(pending)
        return Intent(shadowOf(pending).savedIntent)
    }

    @Test
    fun bootAndUpdateRestoreOneAlarmWithItsOriginalTimeAndTapTarget() {
        schedule("a/b #1", token = "target")
        takeAlarm()
        dropRuntimeContext()
        LxAppNotification.receive(app, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertEquals(due, shadowOf(alarms).scheduledAlarms.single().triggerAtMs)
        takeAlarm()
        LxAppNotification.receive(app, Intent(Intent.ACTION_MY_PACKAGE_REPLACED))
        LxAppNotification.receive(app, Intent(Intent.ACTION_MY_PACKAGE_REPLACED))
        assertEquals(due, shadowOf(alarms).scheduledAlarms.single().triggerAtMs)
        assertTrue(notifications.activeNotifications.isEmpty())

        val fire = takeAlarm()
        pass(Duration.ofMinutes(1))
        LxAppNotification.receive(app, fire)
        val posted = notifications.activeNotifications.single()
        assertEquals("a/b #1", posted.tag)
        assertEquals("Title a/b #1", posted.notification.extras.getString(Notification.EXTRA_TITLE))
        assertEquals("Body a/b #1", posted.notification.extras.getString(Notification.EXTRA_TEXT))
        assertEquals(NotificationChannels.LOCAL_SILENT, posted.notification.channelId)
        val tap = shadowOf(posted.notification.contentIntent).savedIntent
        assertEquals("target", LxAppNotification.tokenFromTapIntent(tap))
        assertNull(Lingxia.applicationContext())
        assertNull(LxApp.homeAppId)

        notifications.cancelAll()
        LxAppNotification.receive(app, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertTrue(notifications.activeNotifications.isEmpty())
        assertTrue(shadowOf(alarms).scheduledAlarms.isEmpty())
    }

    @Test
    fun overduePostsOnceEvenIfTheOldAlarmArrivesAfterBoot() {
        schedule("missed")
        val fire = takeAlarm()
        schedule("later", due + 60_000)
        takeAlarm()
        dropRuntimeContext()
        pass(Duration.ofSeconds(90))
        LxAppNotification.receive(app, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertEquals("missed", notifications.activeNotifications.single().tag)
        notifications.cancelAll()
        LxAppNotification.receive(app, fire)
        LxAppNotification.receive(app, Intent(Intent.ACTION_MY_PACKAGE_REPLACED))
        assertTrue(notifications.activeNotifications.isEmpty())
        assertEquals(due + 60_000, shadowOf(alarms).scheduledAlarms.single().triggerAtMs)
    }

    @Test
    fun staleAlarmCannotConsumeAReplacementAndCancellationSurvivesBoot() {
        schedule("Aa", token = "old")
        val old = takeAlarm()
        schedule("Aa", token = "new")
        schedule("BB")
        assertTrue(LxAppNotification.cancel("BB"))
        val replacement = takeAlarm()
        pass(Duration.ofMinutes(2))
        LxAppNotification.receive(app, old)
        assertTrue(notifications.activeNotifications.isEmpty())
        LxAppNotification.receive(app, Intent(Intent.ACTION_BOOT_COMPLETED))
        val tap = notifications.activeNotifications.single().notification.contentIntent
        assertEquals("new", LxAppNotification.tokenFromTapIntent(shadowOf(tap).savedIntent))
        LxAppNotification.receive(app, replacement)
        assertTrue(shadowOf(alarms).scheduledAlarms.isEmpty())
    }

    @Test
    fun cancelAllRetiresEvenAnAlarmAlreadyInFlight() {
        schedule("one")
        val fire = takeAlarm()
        schedule("two")
        assertTrue(LxAppNotification.cancelAll())
        dropRuntimeContext()
        pass(Duration.ofMinutes(2))
        LxAppNotification.receive(app, fire)
        LxAppNotification.receive(app, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertTrue(notifications.activeNotifications.isEmpty())
        assertTrue(shadowOf(alarms).scheduledAlarms.isEmpty())
    }
}
