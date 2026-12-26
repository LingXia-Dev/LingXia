package com.lingxia.app

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner

/**
 * Opens home again when the bootstrap activity is what the user is left looking at.
 *
 * The bootstrap stays at the root of the task under LxAppActivity, so it is in front only
 * while home is starting, or when home's activity never arrived or is gone. It has nothing
 * to show but the launch cover, and nothing else would ever ask for home again.
 *
 * Main thread only.
 *
 * @param homePresent whether an LxAppActivity can present home, or none is wanted.
 * @param startPendingMs how long an activity start already under way may still take.
 */
internal class BootstrapHomeWatch(
    private val homePresent: () -> Boolean,
    private val startPendingMs: () -> Long,
    private val reopenHome: () -> Unit,
    private val clock: () -> Long = SystemClock::elapsedRealtime,
) : LifecycleEventObserver {
    private val handler = Handler(Looper.getMainLooper())
    private val check = Runnable { check() }

    // The open that precedes the watch counts as asked: an App Link's comes from the
    // runtime a moment later, and must not be overtaken by home.
    private var askedAt = clock()

    override fun onStateChanged(source: LifecycleOwner, event: Lifecycle.Event) {
        when (event) {
            Lifecycle.Event.ON_RESUME -> check()
            Lifecycle.Event.ON_PAUSE, Lifecycle.Event.ON_DESTROY -> handler.removeCallbacks(check)
            else -> Unit
        }
    }

    private fun check() {
        handler.removeCallbacks(check)
        if (homePresent()) return
        val wait = maxOf(startPendingMs(), askedAt + RETRY_MS - clock())
        if (wait <= 0L) {
            askedAt = clock()
            reopenHome()
        }
        // Still in front by then: the start was lost, so ask again.
        handler.postDelayed(check, if (wait > 0L) wait else RETRY_MS)
    }

    companion object {
        /** Between two asks, so a home that fails at once is not reopened in a tight loop. */
        const val RETRY_MS = 5_000L
    }
}
