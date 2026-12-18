package com.lingxia.lxapp.APIs.file

import android.content.Context
import android.content.Intent
import android.net.Uri

/** The app's persisted URI grants, as [GrantLedger] reads and changes them. */
internal interface UriGrants {
    /** Every persisted grant: uri to (read, write). */
    fun held(): Map<String, Pair<Boolean, Boolean>>
    fun take(uri: String, flags: Int)
    fun release(uri: String, flags: Int)
}

/** Where the ledger keeps what it took: a key to an Int (flags) or a Long (time). */
internal interface LedgerStore {
    fun all(): Map<String, Any?>
    fun put(key: String, value: Any)
    fun remove(keys: Collection<String>)
}

/**
 * The persisted URI grants LingXia took, apart from ones the host app took itself: only these are
 * ever released, half by half. Handle grants (read+write) back `FileHandle`s; read-only picks keep
 * the newest [MAX_READ_ONLY] so they and the core's 100 handles stay under Android's 128 persisted
 * grants.
 */
internal class GrantLedger(private val grants: UriGrants, private val store: LedgerStore) {
    companion object {
        const val HANDLE = "h:"
        const val READ_ONLY = "r:"
        const val MAX_READ_ONLY = 28
        const val READ = Intent.FLAG_GRANT_READ_URI_PERMISSION
        const val WRITE = Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        const val RW = READ or WRITE
    }

    private fun held(uri: String): Int {
        val (read, write) = grants.held()[uri] ?: return 0
        return (if (read) READ else 0) or (if (write) WRITE else 0)
    }

    /** The halves a handle on `uri` took, which are LingXia's to release. */
    private fun handleOwns(uri: String): Int = store.all()[HANDLE + uri] as? Int ?: 0

    /**
     * Takes read+write for a handle. Only the halves not already held are recorded, before they are
     * taken, so a crash in between leaves a releasable entry and the host's own grant stays its own.
     */
    fun retainHandle(uri: String): Boolean {
        val key = HANDLE + uri
        val owned = handleOwns(uri)
        val missing = RW and held(uri).inv()
        if (owned == 0 && missing == 0) return true
        store.put(key, owned or missing)
        try {
            grants.take(uri, RW)
        } catch (_: SecurityException) {
        }
        val ok = held(uri) and RW == RW
        if (!ok) {
            if (owned == 0) store.remove(listOf(key)) else store.put(key, owned)
        }
        return ok
    }

    /** Gives back what the handle took; a read-only pick of the same file keeps its read grant. */
    fun releaseHandle(uri: String) {
        val owned = handleOwns(uri)
        if (owned == 0) return
        val all = store.all()
        val flags = if (all.containsKey(READ_ONLY + uri)) owned and READ.inv() else owned
        if (flags != 0) {
            try {
                grants.release(uri, flags)
            } catch (_: SecurityException) {
            }
        }
        store.remove(listOf(HANDLE + uri))
    }

    /** Handle grants LingXia holds now. */
    fun handleGrants(): List<String> {
        val held = grants.held().filterValues { (read, write) -> read && write }.keys
        return store.all().keys
            .filter { it.startsWith(HANDLE) }
            .map { it.removePrefix(HANDLE) }
            .filter { it in held }
    }

    /** Takes a read-only pick's read grant, releasing the oldest beyond the bound. */
    fun retainReadOnly(uri: String, now: Long) {
        val all = store.all()
        val owned = all.containsKey(READ_ONLY + uri) || handleOwns(uri) and READ != 0
        if (!owned && held(uri) and READ != 0) return
        try {
            grants.take(uri, READ)
        } catch (_: Throwable) {
            // Not every provider persists; the immediate grant still serves this launch.
            return
        }
        store.put(READ_ONLY + uri, now)
        val readOnly = store.all().entries
            .filter { it.key.startsWith(READ_ONLY) }
            .sortedBy { it.value as? Long ?: 0L }
        val evicted = readOnly.dropLast(MAX_READ_ONLY)
        for (entry in evicted) {
            val key = entry.key.removePrefix(READ_ONLY)
            // A handle that took the read half still needs it.
            if (handleOwns(key) and READ == 0) {
                try {
                    grants.release(key, READ)
                } catch (_: SecurityException) {
                }
            }
        }
        store.remove(evicted.map { it.key })
    }
}

object PersistedGrantLedger {
    private const val PREFS = "lingxia.persisted_grants"

    private fun ledger(context: Context): GrantLedger {
        val resolver = context.contentResolver
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val grants = object : UriGrants {
            override fun held() = resolver.persistedUriPermissions
                .associate { it.uri.toString() to (it.isReadPermission to it.isWritePermission) }
            override fun take(uri: String, flags: Int) = resolver.takePersistableUriPermission(Uri.parse(uri), flags)
            override fun release(uri: String, flags: Int) = resolver.releasePersistableUriPermission(Uri.parse(uri), flags)
        }
        val store = object : LedgerStore {
            override fun all(): Map<String, Any?> = prefs.all
            override fun put(key: String, value: Any) {
                val edit = prefs.edit()
                when (value) {
                    is Int -> edit.putInt(key, value)
                    is Long -> edit.putLong(key, value)
                    else -> error("ledger value $value")
                }
                edit.commit()
            }
            override fun remove(keys: Collection<String>) {
                val edit = prefs.edit()
                keys.forEach { edit.remove(it) }
                edit.commit()
            }
        }
        return GrantLedger(grants, store)
    }

    @Synchronized
    fun retainHandle(context: Context, uri: Uri): Boolean = ledger(context).retainHandle(uri.toString())

    @Synchronized
    fun releaseHandle(context: Context, uri: Uri) = ledger(context).releaseHandle(uri.toString())

    @Synchronized
    fun handleGrants(context: Context): List<String> = ledger(context).handleGrants()

    @Synchronized
    fun retainReadOnly(context: Context, uri: Uri) =
        ledger(context).retainReadOnly(uri.toString(), System.currentTimeMillis())
}
