package com.lingxia.lxapp.APIs

import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.util.AtomicFile
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.util.readText
import androidx.core.util.writeText
import com.lingxia.app.Lingxia
import com.lingxia.app.NotificationChannels
import com.lingxia.app.PermissionGates
import com.lingxia.app.PermissionManager
import com.lingxia.app.PermissionFeature
import com.lingxia.lxapp.APIs.media.photosNeedNoPermission
import com.lingxia.lxapp.LxApp
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.FileNotFoundException
import java.util.concurrent.CountDownLatch

/**
 * Local notifications for `lx.host.notification`. Permission is requested on
 * `requestPermission` / the first `show` that reaches the OS, never at start.
 *
 * Nothing here is keyed by a hash of the id: a posted notification uses the id
 * as its tag, and an alarm carries it in the intent data, so two ids can never
 * replace each other.
 */
internal object LxAppNotification {
    private const val NOTIFY_ID = 1
    private const val PREFS = "lingxia.local.notifications"
    private const val PREF_ASKED = "asked"
    /** Carries an alarm's public notification id. Not the tap envelope below. */
    private const val ALARM_SCHEME = "lxalarm"
    /**
     * The activation envelope, as `ACTIVATION_ENVELOPE` in
     * `crates/lingxia-platform/src/traits/app_runtime.rs` spells it. A tap
     * Intent's data is the only slot that survives PendingIntent identity.
     */
    private const val ACTIVATION_SCHEME = "lxnotify"
    private const val ACTIVATION_VERSION = "v1"
    const val EXTRA_LOCAL = "lingxia.local"
    private const val EXTRA_TOKEN = "lingxia.local.token"
    private const val ACTION_FIRE = "com.lingxia.lxapp.LOCAL_NOTIFICATION_FIRE"

    /** The wall clock; a test moves it. */
    internal var now: () -> Long = System::currentTimeMillis

    @Volatile
    private var lastError = ""

    @JvmStatic
    fun takeLastError(): String {
        val value = lastError
        lastError = ""
        return value
    }

    /** `granted` / `denied` / `default`, never prompting. */
    @JvmStatic
    fun permission(): String {
        val context = appContext() ?: return "denied"
        if (notificationsEnabled(context)) return "granted"
        val promptable = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            !prefs(context).getBoolean(PREF_ASKED, false)
        return if (promptable) "default" else "denied"
    }

    /** `granted` / `denied`, once the prompt is gone; `default` when nobody answered it. */
    @JvmStatic
    fun requestPermission(): String {
        if (Looper.myLooper() == Looper.getMainLooper()) return permission()
        val context = appContext() ?: return "denied"
        if (notificationsEnabled(context)) return "granted"
        // Below Android 13 there is no prompt: the setting is the answer.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return "denied"
        val activity = promptingActivity() ?: return permission()
        val post = android.Manifest.permission.POST_NOTIFICATIONS
        val latch = CountDownLatch(1)
        var granted = false
        PermissionManager.ensurePermissions(activity, PermissionFeature.NOTIFICATION, arrayOf(post)) { ok ->
            granted = ok
            latch.countDown()
        }
        latch.await()
        granted = granted || notificationsEnabled(context)
        val refused = PermissionGates.blocked(context, post) || PermissionGates.rationale(activity, post)
        if (!granted && !refused) return "default"
        prefs(context).edit().putBoolean(PREF_ASKED, true).apply()
        return if (granted) "granted" else "denied"
    }

    /** At launch, waits for the first. Null in the background, where a prompt reaches nobody. */
    private fun promptingActivity(): Activity? {
        if (Lingxia.inBackground) return null
        return (LxApp.getCurrentActivity() ?: Lingxia.getLastResumedActivity())
            ?.takeUnless { it.isFinishing || it.isDestroyed }
            ?: LxApp.awaitCurrentActivity()
    }

    private fun devicePermissionSpec(name: String): Pair<PermissionFeature, Array<String>>? = when (name) {
        "location" -> PermissionFeature.LOCATION to arrayOf(
            android.Manifest.permission.ACCESS_FINE_LOCATION,
            android.Manifest.permission.ACCESS_COARSE_LOCATION
        )
        "camera" -> PermissionFeature.CAMERA to arrayOf(android.Manifest.permission.CAMERA)
        "microphone" -> PermissionFeature.MICROPHONE to arrayOf(android.Manifest.permission.RECORD_AUDIO)
        "photos" -> PermissionFeature.MEDIA_LIBRARY to if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            arrayOf(
                android.Manifest.permission.READ_MEDIA_IMAGES,
                android.Manifest.permission.READ_MEDIA_VIDEO
            )
        } else {
            arrayOf(android.Manifest.permission.READ_EXTERNAL_STORAGE)
        }
        else -> null
    }

    private fun hasDevicePermission(context: Context, name: String, perms: Array<String>): Boolean {
        val granted = PackageManager.PERMISSION_GRANTED
        if (name == "photos" && photosNeedNoPermission(context)) return true
        if (name == "photos" && Build.VERSION.SDK_INT >= 34) {
            if (ContextCompat.checkSelfPermission(
                    context,
                    android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED
                ) == granted
            ) {
                return true
            }
        }
        return perms.any {
            ContextCompat.checkSelfPermission(context, it) == granted
        }
    }

    /** `granted` / `denied` / `default`, never prompting. */
    @JvmStatic
    fun devicePermission(name: String): String {
        val context = appContext() ?: return "denied"
        val (_, perms) = devicePermissionSpec(name) ?: return "denied"
        if (hasDevicePermission(context, name, perms)) {
            perms.forEach { PermissionGates.markBlocked(context, it, false) }
            return "granted"
        }
        if (perms.none { PermissionGates.blocked(context, it) }) return "default"
        val activity = LxApp.getCurrentActivity() ?: Lingxia.getLastResumedActivity()
        if (activity != null && perms.any {
                androidx.core.app.ActivityCompat.shouldShowRequestPermissionRationale(activity, it)
            }
        ) {
            return "default"
        }
        return "denied"
    }

    /** As [devicePermission], once the prompt is gone. */
    @JvmStatic
    fun deviceRequestPermission(name: String): String {
        if (Looper.myLooper() == Looper.getMainLooper()) return "denied"
        val (feature, perms) = devicePermissionSpec(name) ?: return "denied"
        if (devicePermission(name) == "granted") return "granted"
        val activity = promptingActivity() ?: return devicePermission(name)
        val latch = CountDownLatch(1)
        PermissionManager.ensurePermissions(activity, feature, perms) { latch.countDown() }
        latch.await()
        return devicePermission(name)
    }

    /** The system page where the person changes [name]: this app's details, or its notifications. */
    @JvmStatic
    fun openPermissionSettings(name: String): Boolean {
        val context = appContext() ?: return false
        val details = Intent(
            android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            android.net.Uri.fromParts("package", context.packageName, null)
        )
        val intent = if (name == "notifications" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName)
        } else {
            details
        }
        return runCatching {
            context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }.isSuccess
    }

    /** `posted` / `scheduled` / `suppressed` / `unasked`; empty on failure. */
    @JvmStatic
    fun show(
        id: String,
        title: String,
        body: String,
        activationToken: String,
        deliverAtMs: Long,
        silent: Boolean,
        postWhenFrontmost: Boolean,
        mayPrompt: Boolean
    ): String {
        val context = appContext()
        if (context == null) {
            lastError = "no application context"
            return ""
        }
        val scheduled = deliverAtMs > now() + 500L
        if (!scheduled && !postWhenFrontmost && isFrontmost()) {
            // Still an upsert: whatever the id held must not outlive this call.
            return if (cancel(id)) "suppressed" else ""
        }
        val current = permission()
        if (!mayPrompt && current == "default") return "unasked"
        val permission = if (current == "default") requestPermission() else current
        if (permission != "granted") {
            lastError = if (permission == "default") {
                "the notification permission prompt was not answered"
            } else {
                "notification permission is $permission"
            }
            return ""
        }
        val ok = withSchedules(context) { file, entries ->
            notificationManager(context)?.cancel(id, NOTIFY_ID)
            if (scheduled) {
                val entry = JSONObject()
                    .put("at", deliverAtMs)
                    .put("title", title)
                    .put("body", body)
                    .put("token", activationToken)
                    .put("silent", silent)
                file.writeText(entries.put(id, entry).toString())
                try {
                    arm(context, id, activationToken, deliverAtMs)
                } catch (error: Exception) {
                    entries.remove(id)
                    file.writeText(entries.toString())
                    throw error
                }
            } else {
                cancelScheduled(context, file, entries, id)
                publishNow(context, id, title, body, activationToken, silent)
            }
        }
        if (!ok) return ""
        return if (scheduled) "scheduled" else "posted"
    }

    @JvmStatic
    fun cancel(id: String): Boolean {
        val context = appContext() ?: return true
        return withSchedules(context) { file, entries ->
            cancelScheduled(context, file, entries, id)
            notificationManager(context)?.cancel(id, NOTIFY_ID)
        }
    }

    @JvmStatic
    fun cancelAll(): Boolean {
        val context = appContext() ?: return true
        return withSchedules(context) { file, entries ->
            file.delete()
            for (id in entries.keys()) cancelAlarm(context, id)
            val manager = notificationManager(context) ?: return@withSchedules
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                for (posted in manager.activeNotifications) {
                    if (posted.notification.extras?.getBoolean(EXTRA_LOCAL, false) == true) {
                        manager.cancel(posted.tag, posted.id)
                    }
                }
            }
        }
    }

    private fun publishNow(
        context: Context,
        id: String,
        title: String,
        body: String,
        activationToken: String,
        silent: Boolean
    ) {
        val channel = if (silent) NotificationChannels.LOCAL_SILENT else NotificationChannels.LOCAL
        NotificationChannels.ensure(context, channel)
        // The token lives in the data URI, not an extra: PendingIntent identity
        // ignores extras, so a replacement would otherwise rewrite the banner
        // that is already on screen and send an old tap to the new target.
        val tap = Intent(context, LxLocalNotificationTapActivity::class.java).apply {
            action = Intent.ACTION_VIEW
            data = tokenUri(activationToken)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val content = PendingIntent.getActivity(context, 0, tap, pendingFlags())
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            // From Android 8 the channel decides sound, so silence is a channel.
            Notification.Builder(context, channel)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context).setPriority(Notification.PRIORITY_HIGH).apply {
                if (!silent) setDefaults(Notification.DEFAULT_SOUND)
            }
        }
        val icon = context.applicationInfo.icon.takeIf { it != 0 }
            ?: android.R.drawable.stat_notify_chat
        val notification = builder
            .setSmallIcon(icon)
            .setContentTitle(title)
            .setContentText(body)
            .setContentIntent(content)
            .setAutoCancel(true)
            .addExtras(Bundle().apply { putBoolean(EXTRA_LOCAL, true) })
            .build()
        notificationManager(context)?.notify(id, NOTIFY_ID, notification)
    }

    private fun idFromFireIntent(intent: Intent): String? {
        val data = intent.data ?: return null
        if (data.scheme != ALARM_SCHEME) return null
        return data.schemeSpecificPart?.takeIf { it.isNotEmpty() }
    }

    private fun idUri(id: String): Uri = Uri.fromParts(ALARM_SCHEME, id, null)

    /** `lxnotify:v1:<token>` — the same envelope every other platform uses. */
    private fun tokenUri(token: String): Uri =
        Uri.fromParts(ACTIVATION_SCHEME, "$ACTIVATION_VERSION:$token", null)

    fun tokenFromTapIntent(intent: Intent): String {
        val data = intent.data ?: return ""
        if (data.scheme != ACTIVATION_SCHEME) return ""
        return data.schemeSpecificPart
            ?.removePrefix("$ACTIVATION_VERSION:")
            ?.takeIf { it.isNotEmpty() }
            .orEmpty()
    }

    /** Intent equality ignores extras, so the id has to live in the data. */
    private fun fireIntent(context: Context, id: String): Intent {
        return Intent(context, LxLocalNotificationReceiver::class.java).apply {
            action = ACTION_FIRE
            data = idUri(id)
        }
    }

    private fun arm(context: Context, id: String, token: String, deliverAtMs: Long) {
        val intent = fireIntent(context, id).putExtra(EXTRA_TOKEN, token)
        val pending = PendingIntent.getBroadcast(context, 0, intent, pendingFlags())
        val alarms = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        // Battery saver defers a plain `set` indefinitely once the app is backgrounded.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, deliverAtMs, pending)
        } else {
            alarms.set(AlarmManager.RTC_WAKEUP, deliverAtMs, pending)
        }
    }

    private fun cancelAlarm(context: Context, id: String) {
        val pending = PendingIntent.getBroadcast(context, 0, fireIntent(context, id), pendingFlags())
        val alarms = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        alarms.cancel(pending)
    }

    private fun prefs(context: Context) =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    // A boot broadcast, an alarm already in flight and a replacement can race.
    // Keep the file and the corresponding OS operation under the same lock.
    @Synchronized
    private fun withSchedules(context: Context, block: (AtomicFile, JSONObject) -> Unit): Boolean {
        return try {
            val file = AtomicFile(File(context.noBackupFilesDir, "lingxia.local.notifications.json"))
            val entries = try {
                JSONObject(file.readText())
            } catch (_: FileNotFoundException) {
                JSONObject()
            } catch (_: JSONException) {
                Log.w("LingXia.Notification", "Unreadable notification schedule")
                JSONObject()
            }
            block(file, entries)
            true
        } catch (error: Exception) {
            lastError = "notification schedule failed (${error.javaClass.simpleName})"
            false
        }
    }

    private fun cancelScheduled(context: Context, file: AtomicFile, entries: JSONObject, id: String) {
        if (entries.remove(id) != null) {
            file.writeText(entries.toString())
            cancelAlarm(context, id)
        }
    }

    fun receive(context: Context, intent: Intent) {
        val fired = when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> null
            ACTION_FIRE -> idFromFireIntent(intent) ?: return
            else -> return
        }
        val ok = withSchedules(context) { file, entries ->
            val ids = if (fired == null) entries.keys().asSequence().toList() else listOf(fired)
            for (id in ids) {
                val entry = entries.optJSONObject(id) ?: continue
                try {
                    val token = entry.getString("token")
                    if (fired != null && intent.getStringExtra(EXTRA_TOKEN) != token) continue
                    val at = entry.getLong("at")
                    if (at > now()) {
                        arm(context, id, token, at)
                        continue
                    }
                    // Claim it before posting so a queued alarm cannot replay a boot delivery.
                    entries.remove(id)
                    file.writeText(entries.toString())
                    if (fired == null) cancelAlarm(context, id)
                    publishNow(
                        context, id, entry.getString("title"), entry.getString("body"),
                        token, entry.getBoolean("silent")
                    )
                } catch (error: Exception) {
                    Log.w("LingXia.Notification", "Scheduled notification failed (${error.javaClass.simpleName})")
                }
            }
        }
        if (!ok) Log.w("LingXia.Notification", "Could not deliver or restore scheduled notifications")
    }

    private fun notificationsEnabled(context: Context): Boolean {
        val manager = notificationManager(context) ?: return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && !manager.areNotificationsEnabled()) {
            return false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            return ContextCompat.checkSelfPermission(
                context,
                android.Manifest.permission.POST_NOTIFICATIONS
            ) == PackageManager.PERMISSION_GRANTED
        }
        return true
    }

    private fun isFrontmost(): Boolean {
        val activity = Lingxia.getLastResumedActivity() ?: return false
        return !activity.isFinishing && activity.hasWindowFocus()
    }

    private fun notificationManager(context: Context): NotificationManager? {
        return context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
    }

    private fun appContext(): Context? {
        return Lingxia.applicationContext() ?: LxApp.getCurrentActivity()
    }

    private fun pendingFlags(): Int {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
    }
}

/** A scheduled notification is presented even if the product is frontmost. */
internal class LxLocalNotificationReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pending = goAsync()
        Thread {
            try {
                LxAppNotification.receive(context.applicationContext, intent)
            } finally {
                pending.finish()
            }
        }.start()
    }
}

/**
 * Tap target. It brings the product forward first, then hands the activation
 * token to the runtime — so a token that no longer resolves still lands the
 * user on a visible product that can say why.
 */
internal class LxLocalNotificationTapActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val token = intent?.let { LxAppNotification.tokenFromTapIntent(it) }.orEmpty()
        val launch = packageManager.getLaunchIntentForPackage(packageName)
        val cold = Lingxia.applicationContext() == null
        if (launch != null) {
            if (cold) {
                // Nothing is listening yet, so the entry Intent carries the
                // token and the SDK delivers it once the runtime is up.
                launch.flags = Intent.FLAG_ACTIVITY_NEW_TASK
                launch.putExtra(Lingxia.NOTIFICATION_TOKEN_EXTRA, token)
                startActivity(launch)
            } else {
                // Reorder the live lxapp activity to the front rather than
                // starting the launcher Intent. That Intent does not
                // `filterEquals` the root this task was actually started with,
                // so it builds a second entry activity whose `quickStart`
                // reopens the home lxapp — burying the page this tap asked for.
                val live = LxApp.getCurrentActivity()
                if (live != null) {
                    startActivity(Intent(this, live::class.java).apply {
                        flags = Intent.FLAG_ACTIVITY_REORDER_TO_FRONT or
                            Intent.FLAG_ACTIVITY_NEW_TASK
                    })
                } else {
                    launch.flags = Intent.FLAG_ACTIVITY_NEW_TASK
                    startActivity(launch)
                }
            }
        }
        if (!cold) {
            Lingxia.deliverNotificationActivation(token)
        }
        finish()
    }
}
