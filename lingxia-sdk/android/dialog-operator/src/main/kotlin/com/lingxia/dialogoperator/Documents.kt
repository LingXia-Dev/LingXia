package com.lingxia.dialogoperator

import org.json.JSONArray
import org.json.JSONObject
import java.security.SecureRandom

/** A MediaStore Downloads row as the operator reports it. */
data class DocumentRow(val id: Long, val name: String, val owner: String?) {
    fun json(): JSONObject = JSONObject().put("id", id).put("name", name).put("owner", owner ?: JSONObject.NULL)
}

/**
 * The content provider calls the document ops need, Android-free so tests can fake MediaStore.
 * Uris are strings; values are column to String/Int.
 */
interface Provider {
    fun query(uri: String, projection: List<String>, selection: String?, args: List<String>, sort: String?, limit: Int?): List<Map<String, String?>>
    /** The inserted row's uri, or null. */
    fun insert(uri: String, values: Map<String, Any>): String?
    fun update(uri: String, values: Map<String, Any>): Int
    fun delete(uri: String): Int
    /** Replaces the row's bytes, or appends to them. */
    fun write(uri: String, bytes: ByteArray, append: Boolean)
}

/**
 * Test fixtures in the phone's MediaStore Downloads, made as the shell user. Every act names its
 * row by id; nothing is written that this process did not make, and nothing another app owns is
 * removed unless it is the app under test's.
 */
class Documents(private val provider: Provider, private val random: () -> String = ::token) {
    companion object {
        const val DOWNLOADS = "content://media/external/downloads"
        /** The owner MediaStore records for a row the shell user inserts. */
        const val SHELL = "com.android.shell"
        private val COLUMNS = listOf("_id", "owner_package_name", "_display_name")

        private fun token(): String {
            val bytes = ByteArray(8).also { SecureRandom().nextBytes(it) }
            return bytes.joinToString("") { "%02x".format(it) }
        }

        fun mimeOf(name: String): String = when (name.substringAfterLast('.', "").lowercase()) {
            "md" -> "text/markdown"
            "json" -> "application/json"
            "html" -> "text/html"
            else -> "text/plain"
        }

        private fun pending(uri: String) = "$uri?includePending=1"
        fun rowUri(id: Long) = "$DOWNLOADS/$id"
    }

    /** A display name no other row has: a random token, the real name's extension. */
    private fun staging(name: String): String {
        val ext = name.substringAfterLast('.', "")
        return if (name.contains('.') && ext.isNotEmpty() && ext.length <= 16) "lxop-${random()}.$ext" else "lxop-${random()}"
    }

    private fun rows(selection: String, args: List<String>, sort: String? = null, limit: Int? = null): List<DocumentRow> =
        provider.query(pending(DOWNLOADS), COLUMNS, selection, args, sort, limit).mapNotNull { row ->
            val id = row["_id"]?.toLongOrNull() ?: return@mapNotNull null
            DocumentRow(id, row["_display_name"] ?: return@mapNotNull null, row["owner_package_name"])
        }

    fun named(name: String): List<DocumentRow> = rows("_display_name=?", listOf(name))

    fun row(id: Long): DocumentRow? = rows("_id=?", listOf(id.toString())).firstOrNull()

    /** The newest row, pending ones included: a save's row is newer than this. */
    fun newest(): DocumentRow? = rows("1=1", emptyList(), "_id DESC", 1).firstOrNull()

    /** Rows this process inserted: the only ones it writes. */
    private val tracked = mutableSetOf<Long>()

    /**
     * Stages `name` pending under a name only this insert uses, with `text` as its first bytes.
     * With `publish` it is published at once; otherwise the caller appends and then publishes.
     */
    fun create(name: String, text: String, publish: Boolean = true): DocumentRow {
        if (name.isEmpty() || name.contains('/')) throw OperatorError("usage", "a document name is one path segment")
        if (named(name).isNotEmpty()) {
            throw OperatorError("usage", "Downloads already holds a file named \"$name\"; a picker would show two")
        }
        val staged = staging(name)
        val inserted = provider.insert(DOWNLOADS, mapOf("_display_name" to staged, "mime_type" to mimeOf(name), "is_pending" to 1))
        val id = inserted?.substringAfterLast('/')?.substringBefore('?')?.toLongOrNull()
        val found = named(staged)
        val only = found.singleOrNull()
        if (only == null || only.id != id || (only.owner != null && only.owner != SHELL)) {
            // Not provably this insert's row: nothing is written or removed.
            throw OperatorError("failed", "the staged document \"$staged\" is not one row of this session's (${found.size} found)")
        }
        tracked += only.id
        try {
            provider.write(rowUri(only.id), text.toByteArray(Charsets.UTF_8), append = false)
            return if (publish) publish(only.id, name) else only
        } catch (error: Throwable) {
            runCatching { delete(only.id) }
            throw error
        }
    }

    /** Renames a staged row of this process to `name` and makes it visible. */
    fun publish(id: Long, name: String): DocumentRow {
        if (id !in tracked) throw OperatorError("failed", "row $id is not a document this operator made")
        try {
            if (named(name).isNotEmpty()) throw OperatorError("failed", "a file named \"$name\" appeared in Downloads meanwhile")
            provider.update(pending(rowUri(id)), mapOf("is_pending" to 0, "_display_name" to name))
            val published = row(id)
            if (published?.name != name) {
                throw OperatorError("failed", "the published document is named \"${published?.name}\", not \"$name\"")
            }
            return published
        } catch (error: Throwable) {
            runCatching { delete(id) }
            throw error
        }
    }

    /** Replaces, or with `append` extends, the bytes of a row this process made. */
    fun write(id: Long, text: String, append: Boolean = false) {
        if (id !in tracked) throw OperatorError("failed", "row $id is not a document this operator made")
        row(id) ?: throw OperatorError("not_found", "no Downloads row $id")
        provider.write(rowUri(id), text.toByteArray(Charsets.UTF_8), append)
    }

    /**
     * Removes a row this process made, a shell row in `made` (the session's own fixtures, which
     * outlive this process), or one `app` owns (a save of the app under test). Gone is done.
     */
    fun remove(id: Long, app: String?, made: Set<Long> = emptySet()) {
        val row = row(id) ?: return
        val allowed = id in tracked ||
            (id in made && row.owner == SHELL) ||
            (!app.isNullOrEmpty() && row.owner == app)
        if (!allowed) throw OperatorError("failed", "\"${row.name}\" (${row.owner}) is not a document of this session; it was left in place")
        delete(id)
    }

    /** A row still there after its delete fails. */
    private fun delete(id: Long) {
        provider.delete(pending(rowUri(id)))
        row(id)?.let { throw OperatorError("failed", "\"${it.name}\" is still in Downloads after its delete") }
        tracked -= id
    }

    /** `document.*` frame ops. */
    fun execute(op: String, args: JSONObject): JSONObject = when (op) {
        "document.create" -> create(args.getString("name"), args.getString("text"), args.optBoolean("publish", true)).json()
        "document.publish" -> publish(args.getLong("id"), args.getString("name")).json()
        "document.write" -> JSONObject().also { write(args.getLong("id"), args.getString("text"), args.optBoolean("append")) }
        "document.remove" -> JSONObject().also {
            val made = args.optJSONArray("made")?.let { list -> (0 until list.length()).map { list.getLong(it) }.toSet() }.orEmpty()
            remove(args.getLong("id"), args.optString("app").ifEmpty { null }, made)
        }
        "document.rows" -> {
            val found = when {
                args.has("name") -> named(args.getString("name"))
                args.has("id") -> listOfNotNull(row(args.getLong("id")))
                args.optBoolean("newest") -> listOfNotNull(newest())
                else -> throw OperatorError("usage", "document.rows takes `name`, `id` or `newest`")
            }
            JSONObject().put("rows", JSONArray(found.map { it.json() }))
        }
        else -> throw OperatorError("usage", "unknown op `$op`")
    }
}
