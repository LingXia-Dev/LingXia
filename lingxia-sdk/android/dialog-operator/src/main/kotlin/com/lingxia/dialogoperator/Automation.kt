package com.lingxia.dialogoperator

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.AccessibilityServiceInfo
import android.app.UiAutomation
import android.os.HandlerThread
import android.os.Looper
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo

/**
 * The shell's UiAutomation, reached through the hidden `UiAutomationConnection` as
 * `uiautomator` does. Only one UiAutomation may be connected per device.
 */
class Automation private constructor(val ui: UiAutomation, private val thread: HandlerThread) {
    fun windows(): List<AccessibilityWindowInfo> = ui.windows

    fun back(): Boolean = ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)

    fun disconnect() {
        runCatching {
            UiAutomation::class.java.getDeclaredMethod("disconnect").apply { isAccessible = true }.invoke(ui)
        }
        thread.quitSafely()
    }

    companion object {
        /** Keeps TalkBack and other accessibility services running while connected. */
        private const val FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES = 1

        fun connect(): Automation {
            val thread = HandlerThread("lingxia-operator-ua").apply { start() }
            try {
                val connectionClass = Class.forName("android.app.UiAutomationConnection")
                val connection = connectionClass.getDeclaredConstructor().apply { isAccessible = true }.newInstance()
                val iface = Class.forName("android.app.IUiAutomationConnection")
                val constructor = try {
                    UiAutomation::class.java.getDeclaredConstructor(Looper::class.java, iface)
                } catch (_: NoSuchMethodException) {
                    throw OperatorError("unsupported_api", "UiAutomation(Looper, connection) is not on this Android")
                }
                constructor.isAccessible = true
                val ui = constructor.newInstance(thread.looper, connection)
                val connect = UiAutomation::class.java.getDeclaredMethod("connect", Int::class.javaPrimitiveType)
                connect.isAccessible = true
                try {
                    connect.invoke(ui, FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES)
                } catch (error: java.lang.reflect.InvocationTargetException) {
                    val cause = error.targetException
                    if (cause is IllegalStateException && cause.message.orEmpty().contains("already registered")) {
                        throw OperatorError("uiautomation_busy", "UiAutomation is held by another client")
                    }
                    throw cause
                }
                val info = ui.serviceInfo
                info.flags = info.flags or AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS or
                    AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS or
                    AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS
                ui.serviceInfo = info
                return Automation(ui, thread)
            } catch (error: Throwable) {
                thread.quitSafely()
                throw error
            }
        }

        fun typeName(type: Int): String = when (type) {
            AccessibilityWindowInfo.TYPE_APPLICATION -> "application"
            AccessibilityWindowInfo.TYPE_INPUT_METHOD -> "inputMethod"
            AccessibilityWindowInfo.TYPE_SYSTEM -> "system"
            AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY -> "overlay"
            else -> "t$type"
        }

        fun rootPackage(window: AccessibilityWindowInfo): String? = window.root?.packageName?.toString()

        fun childPath(root: AccessibilityNodeInfo, path: IntArray): AccessibilityNodeInfo? {
            var node: AccessibilityNodeInfo = root
            for (index in path) {
                if (index >= node.childCount) return null
                node = node.getChild(index) ?: return null
            }
            return node
        }
    }
}
