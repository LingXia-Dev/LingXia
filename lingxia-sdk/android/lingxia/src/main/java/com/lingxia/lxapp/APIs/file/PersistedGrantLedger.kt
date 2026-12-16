package com.lingxia.lxapp.APIs.file

import android.content.Context
import android.content.Intent
import android.net.Uri

/**
 * The persisted URI grants LingXia took, apart from ones the host app took itself: only these are
 * ever released. Handle grants (read+write) back `FileHandle`s; read-only picks keep the newest
 * [MAX_READ_ONLY] so they and the core's 100 handles stay under Android's 128 persisted grants.
 */
object PersistedGrantLedger {
    private const val PREFS = "lingxia.persisted_grants"
    private const val HANDLE = "h:"
    private const val READ_ONLY = "r:"
    private const val MAX_READ_ONLY = 28
    private const val RW = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun persisted(context: Context, uri: Uri, write: Boolean) =
        context.contentResolver.persistedUriPermissions.any {
            it.uri == uri && it.isReadPermission && (!write || it.isWritePermission)
        }

    /**
     * Records the handle grant before taking it, so a crash in between leaves a releasable entry. A
     * grant the host app already holds stays out of the ledger: it is the host's to release.
     */
    @Synchronized
    fun retainHandle(context: Context, uri: Uri): Boolean {
        val prefs = prefs(context)
        if (!prefs.contains(HANDLE + uri) && persisted(context, uri, write = true)) return true
        prefs.edit().putBoolean(HANDLE + uri, true).commit()
        try {
            context.contentResolver.takePersistableUriPermission(uri, RW)
        } catch (_: SecurityException) {
        }
        val held = persisted(context, uri, write = true)
        if (!held) prefs.edit().remove(HANDLE + uri).commit()
        return held
    }

    /** Gives back a handle grant; a read-only pick of the same file keeps its read grant. */
    @Synchronized
    fun releaseHandle(context: Context, uri: Uri) {
        val prefs = prefs(context)
        if (!prefs.contains(HANDLE + uri)) return
        val flags = if (prefs.contains(READ_ONLY + uri)) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else RW
        try {
            context.contentResolver.releasePersistableUriPermission(uri, flags)
        } catch (_: SecurityException) {
        }
        prefs.edit().remove(HANDLE + uri).commit()
    }

    /** Handle grants LingXia holds now. */
    @Synchronized
    fun handleGrants(context: Context): List<String> {
        val held = context.contentResolver.persistedUriPermissions
            .filter { it.isReadPermission && it.isWritePermission }
            .map { it.uri.toString() }
            .toSet()
        return prefs(context).all.keys
            .filter { it.startsWith(HANDLE) }
            .map { it.removePrefix(HANDLE) }
            .filter { it in held }
    }

    /** Takes a read-only pick's read grant, releasing the oldest beyond the bound. */
    @Synchronized
    fun retainReadOnly(context: Context, uri: Uri) {
        val prefs = prefs(context)
        val owned = prefs.contains(READ_ONLY + uri) || prefs.contains(HANDLE + uri)
        if (!owned && persisted(context, uri, write = false)) return
        try {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } catch (_: Throwable) {
            // Not every provider persists; the immediate grant still serves this launch.
            return
        }
        prefs.edit().putLong(READ_ONLY + uri, System.currentTimeMillis()).commit()
        val readOnly = prefs.all.entries
            .filter { it.key.startsWith(READ_ONLY) }
            .sortedBy { it.value as? Long ?: 0L }
        val edit = prefs.edit()
        for (entry in readOnly.dropLast(MAX_READ_ONLY)) {
            val key = entry.key.removePrefix(READ_ONLY)
            // A handle on the same file still needs the read half.
            if (!prefs.contains(HANDLE + key)) {
                try {
                    context.contentResolver.releasePersistableUriPermission(
                        Uri.parse(key),
                        Intent.FLAG_GRANT_READ_URI_PERMISSION,
                    )
                } catch (_: SecurityException) {
                }
            }
            edit.remove(entry.key)
        }
        edit.commit()
    }
}
