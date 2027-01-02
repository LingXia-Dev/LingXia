package com.lingxia.app

import android.app.Activity
import android.app.Application
import android.content.Context
import android.content.pm.PackageManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger

internal fun allExpectedPermissionsGranted(
    expected: Set<String>,
    permissions: Array<out String>,
    grantResults: IntArray
): Boolean {
    if (expected.isEmpty()) return true

    val resultsByPermission = HashMap<String, Int>(permissions.size)
    for (index in permissions.indices) {
        resultsByPermission[permissions[index]] = grantResults.getOrElse(index) {
            PackageManager.PERMISSION_DENIED
        }
    }
    return expected.all { permission ->
        resultsByPermission[permission] == PackageManager.PERMISSION_GRANTED
    }
}

/** Quicker than a person can answer: the system refused without showing its prompt. */
internal const val UNSHOWN_PROMPT_MS = 400L

/**
 * Whether the system has stopped prompting for a permission, judged as a prompt returns. A
 * dismissal counts as no answer: it leaves the rationale as it was, and the system prompts again.
 */
internal fun stoppedPrompting(
    granted: Boolean,
    blockedBefore: Boolean,
    rationaleBefore: Boolean,
    rationale: Boolean,
    answeredInMs: Long,
): Boolean = !granted && !rationale &&
    (blockedBefore || rationaleBefore || answeredInMs < UNSHOWN_PROMPT_MS)

/**
 * Calls [gone] when [activity] is back in front after the prompt covered it, or is destroyed: an
 * answer that has not come by then never will, as from a host activity that does not forward it.
 */
private class PromptWatch(
    private var activity: Activity,
    private val gone: () -> Unit,
) : Application.ActivityLifecycleCallbacks {
    private var covered = false
    private var replaced = false

    override fun onActivityPaused(a: Activity) {
        if (a === activity) covered = true
    }

    override fun onActivityResumed(a: Activity) {
        if (a === activity && covered) gone()
    }

    override fun onActivityDestroyed(a: Activity) {
        if (a !== activity) return
        // The system hands the answer to the activity that replaces this one.
        if (a.isChangingConfigurations) replaced = true else gone()
    }

    override fun onActivityCreated(a: Activity, s: Bundle?) {
        if (!replaced || a.javaClass != activity.javaClass) return
        activity = a
        covered = false
        replaced = false
    }

    override fun onActivityStarted(a: Activity) {}
    override fun onActivityStopped(a: Activity) {}
    override fun onActivitySaveInstanceState(a: Activity, s: Bundle) {}
}

internal object PermissionManager {
    private data class PendingRequest(
        val permissions: Array<String>,
        val callback: (Boolean) -> Unit,
        val finish: (Boolean) -> Unit,
        val activity: Activity,
        val rationaleBefore: Set<String>,
        val since: Long,
        val watch: PromptWatch,
    )

    private val pendingRequests = ConcurrentHashMap<Int, PendingRequest>()
    /** When each permission last got an answer, in elapsed time; main thread only. */
    internal val answeredAt = HashMap<String, Long>()
    private val requestCodeGenerator = AtomicInteger(10_000)
    private val mainHandler = Handler(Looper.getMainLooper())

    /** Calls [onResult] once, however the prompt goes away. */
    fun ensurePermissions(
        activity: Activity,
        feature: PermissionFeature,
        permissions: Array<String>,
        onResult: (Boolean) -> Unit
    ) {
        val (held, missing) = permissions.partition {
            ContextCompat.checkSelfPermission(activity, it) == PackageManager.PERMISSION_GRANTED
        }
        held.forEach { PermissionGates.markBlocked(activity, it, false) }

        if (missing.isEmpty()) {
            onResult(true)
            return
        }

        val requested = missing.toTypedArray()
        val asked = SystemClock.elapsedRealtime()
        PermissionGates.run(activity, feature, requested, declined = { onResult(false) }) { finish ->
            // Answered while this one waited its turn: the person is not asked twice.
            if (missing.all { (answeredAt[it] ?: -1L) >= asked }) {
                val granted = missing.all {
                    ContextCompat.checkSelfPermission(activity, it) == PackageManager.PERMISSION_GRANTED
                }
                finish(granted)
                onResult(granted)
                return@run
            }
            val rationaleBefore = missing.filter { PermissionGates.rationale(activity, it) }.toSet()
            val requestCode = requestCodeGenerator.incrementAndGet()
            // Posted: an answer arrives just before the activity resumes.
            val watch = PromptWatch(activity) { mainHandler.post { endUnanswered(requestCode) } }
            pendingRequests[requestCode] = PendingRequest(
                requested, onResult, finish, activity, rationaleBefore, SystemClock.elapsedRealtime(), watch
            )
            activity.application.registerActivityLifecycleCallbacks(watch)
            PermissionGates.markAsked(activity, missing)
            ActivityCompat.requestPermissions(activity, requested, requestCode)
        }
    }

    /**
     * A web page's request ([permissions] from its geolocation or capture prompt), gated as the
     * lx feature it amounts to: a capture with a camera is [PermissionFeature.CAMERA] with its
     * microphone in the same prompt, as lx video capture asks; microphone alone is
     * [PermissionFeature.MICROPHONE]; location is [PermissionFeature.LOCATION]. A permission
     * the host app does not declare is denied without a prompt, which the system would refuse.
     */
    fun ensureWebPermissions(
        activity: Activity,
        permissions: Array<String>,
        onResult: (Boolean) -> Unit
    ) {
        val location = setOf(
            android.Manifest.permission.ACCESS_FINE_LOCATION,
            android.Manifest.permission.ACCESS_COARSE_LOCATION
        )
        val declared = declaredPermissions(activity)
        val feature = when {
            android.Manifest.permission.CAMERA in permissions -> PermissionFeature.CAMERA
            android.Manifest.permission.RECORD_AUDIO in permissions -> PermissionFeature.MICROPHONE
            permissions.isNotEmpty() && permissions.all { it in location } -> PermissionFeature.LOCATION
            else -> null
        }
        // Coarse location alone is enough for a page; any other permission must be declared.
        val requested = if (feature == PermissionFeature.LOCATION) {
            permissions.filter { it in declared }
        } else {
            permissions.toList().takeIf { list -> list.all { it in declared } }.orEmpty()
        }
        if (feature == null || requested.isEmpty()) {
            android.util.Log.i(
                "LingXia.Permission",
                "web permission request ${permissions.joinToString()} denied: " +
                    if (feature == null) "no lx feature covers it" else "the app does not declare it"
            )
            onResult(false)
            return
        }
        ensurePermissions(activity, feature, requested.toTypedArray(), onResult)
    }

    fun declaredPermissions(context: Context): Set<String> = try {
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        info.requestedPermissions?.toSet().orEmpty()
    } catch (_: PackageManager.NameNotFoundException) {
        emptySet()
    }

    private fun endUnanswered(requestCode: Int) {
        val pending = pendingRequests.remove(requestCode) ?: return
        val activity = pending.activity
        activity.application.unregisterActivityLifecycleCallbacks(pending.watch)
        val granted = pending.permissions.all {
            ContextCompat.checkSelfPermission(activity, it) == PackageManager.PERMISSION_GRANTED
        }
        pending.finish(granted)
        pending.callback(granted)
    }

    fun handleRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ): Boolean {
        val pending = pendingRequests.remove(requestCode) ?: return false
        val expected = pending.permissions.toSet()

        val granted = allExpectedPermissionsGranted(expected, permissions, grantResults)
        val activity = pending.activity
        activity.application.unregisterActivityLifecycleCallbacks(pending.watch)
        // Empty when the system dropped the request: nobody was asked.
        for (permission in pending.permissions.takeIf { grantResults.isNotEmpty() }.orEmpty()) {
            val blocked = stoppedPrompting(
                granted = ContextCompat.checkSelfPermission(activity, permission) ==
                    PackageManager.PERMISSION_GRANTED,
                blockedBefore = PermissionGates.blocked(activity, permission),
                rationaleBefore = permission in pending.rationaleBefore,
                rationale = PermissionGates.rationale(activity, permission),
                answeredInMs = SystemClock.elapsedRealtime() - pending.since,
            )
            PermissionGates.markBlocked(activity, permission, blocked)
            answeredAt[permission] = SystemClock.elapsedRealtime()
        }

        pending.finish(granted)
        mainHandler.post { pending.callback(granted) }
        return true
    }
}
