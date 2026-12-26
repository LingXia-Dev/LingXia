package com.lingxia.lxapp

import android.os.Bundle
import android.view.View
import android.view.accessibility.AccessibilityEvent
import androidx.annotation.StringRes
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat.AccessibilityActionCompat
import com.lingxia.app.Lingxia

/**
 * Names the view for TalkBack in the app's language at the moment it is asked. Chrome outlives a
 * change of that language; a `contentDescription` would keep the old one.
 */
internal fun View.nameWhenAsked(@StringRes name: Int) =
    nameWhenAsked { Lingxia.localizedString(context, name) }

/** [press] is what a double tap does to a view that takes no click of its own; [name] says it too. */
internal fun View.nameWhenAsked(press: (() -> Boolean)? = null, name: () -> String) {
    ViewCompat.setAccessibilityDelegate(this, object : AccessibilityDelegateCompat() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            val text = name()
            info.contentDescription = text
            if (press != null) {
                info.addAction(AccessibilityActionCompat(AccessibilityNodeInfoCompat.ACTION_CLICK, text))
            }
        }

        override fun onInitializeAccessibilityEvent(host: View, event: AccessibilityEvent) {
            super.onInitializeAccessibilityEvent(host, event)
            event.contentDescription = name()
        }

        override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean =
            if (press != null && action == AccessibilityNodeInfoCompat.ACTION_CLICK) press()
            else super.performAccessibilityAction(host, action, args)
    })
    // Named anew while it shows, it is asked again, as `contentDescription` has it.
    parent?.notifySubtreeAccessibilityStateChanged(
        this, this, AccessibilityEvent.CONTENT_CHANGE_TYPE_CONTENT_DESCRIPTION)
}

/** The name TalkBack reads for this view, however it was given; null when it has none. */
internal fun View.accessibleName(): String? =
    AccessibilityNodeInfoCompat.wrap(createAccessibilityNodeInfo())
        .contentDescription?.toString()?.takeIf { it.isNotBlank() }
