package com.lingxia.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.annotation.RequiresApi
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.R

/** The channels the SDK posts to. A person finds them by name in the system's settings. */
internal object NotificationChannels {
    const val UPDATE = "lingxia_update"
    const val LOCAL = "lingxia.local"
    const val LOCAL_SILENT = "lingxia.local.silent"

    private val names = mapOf(
        UPDATE to R.string.lx_update_notification_channel,
        LOCAL to R.string.lx_notification_channel,
        LOCAL_SILENT to R.string.lx_notification_channel_silent,
    )

    /** Before a post to [id]. */
    fun ensure(context: Context, id: String) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = manager(context) ?: return
        // A process started for an alarm alone has no runtime to ask, only the phone's language.
        if (LxApp.homeAppId == null && manager.getNotificationChannel(id) != null) return
        create(context, manager, id)
    }

    /** The app's language is another: what the person can already see is named anew. */
    fun rename(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = manager(context) ?: return
        names.keys.filter { manager.getNotificationChannel(it) != null }
            .forEach { create(context, manager, it) }
    }

    // A channel that exists takes the new name and keeps what the person set.
    @RequiresApi(Build.VERSION_CODES.O)
    private fun create(context: Context, manager: NotificationManager, id: String) {
        val name = Lingxia.localizedString(context, names.getValue(id))
        manager.createNotificationChannel(
            NotificationChannel(id, name, NotificationManager.IMPORTANCE_HIGH).apply {
                if (id == LOCAL_SILENT) {
                    setSound(null, null)
                    enableVibration(false)
                }
            }
        )
    }

    private fun manager(context: Context): NotificationManager? =
        context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
}
