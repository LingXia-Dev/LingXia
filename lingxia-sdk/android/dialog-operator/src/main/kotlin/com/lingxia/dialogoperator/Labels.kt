package com.lingxia.dialogoperator

import android.content.res.AssetManager
import android.content.res.Configuration
import android.content.res.Resources
import android.os.LocaleList

/** Picker labels in the phone's language, read from the packages that show them. */
object Labels {
    /** `pkg`'s string `name` in the phone's locale, or null when it cannot be read. */
    fun string(pkg: String, name: String): String? = try {
        val apk = Shell.run("cmd", "package", "path", pkg)
            .lines()
            .firstOrNull { it.startsWith("package:") }
            ?.removePrefix("package:")
            ?.trim()
        if (apk == null) {
            null
        } else {
            val assets = AssetManager::class.java.getDeclaredConstructor().newInstance()
            AssetManager::class.java.getMethod("addAssetPath", String::class.java).invoke(assets, apk)
            val system = Resources.getSystem()
            val config = Configuration(system.configuration).apply { setLocales(LocaleList.getDefault()) }
            @Suppress("DEPRECATION")
            val resources = Resources(assets, system.displayMetrics, config)
            val id = resources.getIdentifier(name, "string", pkg)
            if (id == 0) null else resources.getString(id).takeIf { it.isNotBlank() }
        }
    } catch (_: Exception) {
        null
    }

    /** DocumentsUI's roots button and the Downloads root, as the picker shows them. */
    fun picker(documentsUi: String): Map<String, String?> = mapOf(
        "showRoots" to string(documentsUi, "drawer_open"),
        "downloads" to string("com.android.providers.downloads", "root_downloads"),
    )
}
