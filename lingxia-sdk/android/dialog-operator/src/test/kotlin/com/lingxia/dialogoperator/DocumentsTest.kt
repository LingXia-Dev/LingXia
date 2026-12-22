package com.lingxia.dialogoperator

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** MediaStore Downloads as the shell user sees it, with the hooks the races need. */
private class FakeMediaStore : Provider {
    class Row(val id: Long, var name: String, var owner: String?, var pending: Boolean, var bytes: ByteArray = ByteArray(0))

    val rows = mutableListOf<Row>()
    private var next = 100L
    /** Runs after the next insert, before the operator looks again. */
    var afterInsert: (() -> Unit)? = null
    /** Runs after the next write. */
    var afterWrite: (() -> Unit)? = null
    /** The provider renames a publish under a taken name, as MediaStore does. */
    var renameOnPublish = false
    var deletesNothing = false
    val calls = mutableListOf<String>()

    fun add(name: String, owner: String? = "com.other.app"): Row = Row(next++, name, owner, false).also { rows += it }

    private fun idOf(uri: String): Long? = uri.substringBefore('?').removePrefix("${Documents.DOWNLOADS}/").toLongOrNull()

    override fun query(uri: String, projection: List<String>, selection: String?, args: List<String>, sort: String?, limit: Int?): List<Map<String, String?>> {
        calls += "query"
        assertTrue("pending rows are always included", uri.endsWith("?includePending=1"))
        var found = when (selection) {
            "_display_name=?" -> rows.filter { it.name == args[0] }
            "_id=?" -> rows.filter { it.id == args[0].toLong() }
            "1=1" -> rows.toList()
            else -> error("selection $selection")
        }
        if (sort == "_id DESC") found = found.sortedByDescending { it.id }
        if (limit != null) found = found.take(limit)
        return found.map { mapOf("_id" to it.id.toString(), "owner_package_name" to it.owner, "_display_name" to it.name) }
    }

    override fun insert(uri: String, values: Map<String, Any>): String? {
        calls += "insert"
        val row = Row(next++, values["_display_name"] as String, Documents.SHELL, values["is_pending"] == 1)
        rows += row
        afterInsert?.invoke().also { afterInsert = null }
        return "${Documents.DOWNLOADS}/${row.id}"
    }

    override fun update(uri: String, values: Map<String, Any>): Int {
        calls += "update"
        val row = rows.firstOrNull { it.id == idOf(uri) } ?: return 0
        (values["_display_name"] as String?)?.let { name ->
            row.name = if (renameOnPublish) name.replace(".", " (1).") else name
        }
        if (values["is_pending"] == 0) row.pending = false
        return 1
    }

    override fun delete(uri: String): Int {
        calls += "delete"
        if (deletesNothing) return 0
        return if (rows.removeIf { it.id == idOf(uri) }) 1 else 0
    }

    override fun write(uri: String, bytes: ByteArray, append: Boolean) {
        calls += "write"
        val row = rows.firstOrNull { it.id == idOf(uri) } ?: throw OperatorError("failed", "no row")
        row.bytes = if (append) row.bytes + bytes else bytes
        afterWrite?.invoke().also { afterWrite = null }
    }
}

class DocumentsTest {
    private val store = FakeMediaStore()
    private val documents = Documents(store) { "0123456789abcdef" }

    private fun failure(code: String, body: () -> Unit): OperatorError {
        try {
            body()
        } catch (error: OperatorError) {
            assertEquals(error.message, code, error.code)
            return error
        }
        fail("expected $code")
        throw AssertionError()
    }

    @Test
    fun a_created_document_is_published_under_its_name_with_its_bytes() {
        val row = documents.create("fixture.md", "# 夹具\n")
        val stored = store.rows.single()
        assertEquals(row.id, stored.id)
        assertEquals("fixture.md", stored.name)
        assertEquals(Documents.SHELL, stored.owner)
        assertEquals(false, stored.pending)
        assertEquals("# 夹具\n", stored.bytes.toString(Charsets.UTF_8))
        assertEquals(listOf(row), documents.named("fixture.md"))
        assertEquals(row, documents.newest())
    }

    @Test
    fun a_name_already_in_downloads_is_refused_before_anything_is_inserted() {
        store.add("fixture.md")
        failure("usage") { documents.create("fixture.md", "x") }
        assertEquals(listOf("query"), store.calls)
        failure("usage") { documents.create("a/b.md", "x") }
    }

    @Test
    fun a_staged_row_not_provably_this_inserts_is_neither_written_nor_removed() {
        // Another writer takes the staging name at once: two rows answer to it.
        store.afterInsert = { store.add("lxop-0123456789abcdef.md", owner = Documents.SHELL) }
        failure("failed") { documents.create("fixture.md", "x") }
        assertEquals(2, store.rows.size)
        assertTrue("nothing was written or deleted", "write" !in store.calls && "delete" !in store.calls)
    }

    @Test
    fun a_name_taken_while_publishing_removes_only_the_staged_row() {
        store.afterWrite = { store.add("fixture.md") }
        failure("failed") { documents.create("fixture.md", "x") }
        assertEquals(listOf("fixture.md"), store.rows.map { it.name })
        assertEquals("com.other.app", store.rows.single().owner)
    }

    @Test
    fun a_publish_the_provider_renamed_is_removed_and_reported() {
        store.renameOnPublish = true
        failure("failed") { documents.create("fixture.md", "x") }
        assertTrue(store.rows.isEmpty())
    }

    @Test
    fun write_and_remove_act_on_the_row_by_id_and_prove_it_gone() {
        val row = documents.create("fixture.md", "one")
        documents.write(row.id, "two")
        documents.write(row.id, " three", append = true)
        assertEquals("two three", store.rows.single().bytes.toString(Charsets.UTF_8))
        documents.remove(row.id, null)
        assertNull(documents.row(row.id))
        // Gone is done; a write to it is refused.
        documents.remove(row.id, null)
        failure("failed") { documents.write(row.id, "three") }

        val kept = documents.create("kept.md", "x")
        store.deletesNothing = true
        failure("failed") { documents.remove(kept.id, null) }
    }

    @Test
    fun only_this_processs_rows_are_written_and_another_apps_are_never_removed() {
        val foreign = store.add("theirs.md", owner = "com.other.app")
        failure("failed") { documents.write(foreign.id, "x") }
        failure("failed") { documents.remove(foreign.id, "com.example.app") }
        assertEquals(ByteArray(0).size, foreign.bytes.size)
        // A shell row this session did not make is a stranger, whoever the shell ran it for.
        val stranger = store.add("stranger.md", owner = Documents.SHELL)
        failure("failed") { documents.remove(stranger.id, "com.example.app") }
        // Named as made, a row another app owns is still not taken.
        failure("failed") { documents.remove(foreign.id, null, setOf(foreign.id)) }
        // A save of the app under test, reclaimed late.
        val save = store.add("save.md", owner = "com.example.app")
        documents.remove(save.id, "com.example.app")
        assertEquals(listOf("theirs.md", "stranger.md"), store.rows.map { it.name })
    }

    @Test
    fun a_fixture_made_before_an_operator_restart_is_removed_when_the_session_names_it() {
        val made = documents.create("fixture.md", "x")
        // A new operator process: its own set is empty; the session still knows the row.
        val restarted = Documents(store) { "fedcba9876543210" }
        failure("failed") { restarted.write(made.id, "y") }
        failure("failed") { restarted.remove(made.id, null) }
        restarted.remove(made.id, null, setOf(made.id))
        assertTrue(store.rows.isEmpty())
    }

    @Test
    fun a_body_sent_in_pieces_stays_pending_until_it_is_published() {
        val staged = documents.create("big.md", "one ", publish = false)
        assertTrue(store.rows.single().pending)
        assertEquals("lxop-0123456789abcdef.md", staged.name)
        assertTrue("a reader never sees it by its name", documents.named("big.md").isEmpty())
        documents.write(staged.id, "two", append = true)
        val published = documents.publish(staged.id, "big.md")
        assertEquals("big.md", published.name)
        assertEquals(false, store.rows.single().pending)
        assertEquals("one two", store.rows.single().bytes.toString(Charsets.UTF_8))
        // Only a row this process staged is published.
        val foreign = store.add("x.md")
        failure("failed") { documents.publish(foreign.id, "y.md") }
        assertEquals("x.md", foreign.name)
    }

    @Test
    fun rows_are_found_by_name_id_and_newest_pending_ones_included() {
        val older = store.add("a.md")
        val made = documents.create("f.md", "x")
        store.rows += FakeMediaStore.Row(made.id + 1, "draft.md", "com.other.app", pending = true)
        assertEquals(listOf(made), documents.named("f.md"))
        assertEquals(older.id, documents.row(older.id)!!.id)
        assertEquals(made.id + 1, documents.newest()!!.id)
    }

}

/** A provider interface the way a ROM may declare it. */
@Suppress("unused")
private interface ElevenStyle {
    fun query(callingPkg: String, tag: String?, uri: CharSequence, projection: Array<String>, extras: Map<*, *>, cancel: Any?): Any?
    fun delete(callingPkg: String, tag: String?, uri: CharSequence, extras: Map<*, *>?): Int
}

class GuardedTest {
    private fun code(body: () -> Unit): String = try {
        MediaStoreProvider.guarded(body)
        "ok"
    } catch (error: OperatorError) {
        error.code
    }

    @Test
    fun a_hidden_api_this_rom_lacks_or_guards_is_unsupported_and_a_failed_call_is_not() {
        assertEquals("unsupported_api", code { throw NullPointerException() })
        assertEquals("unsupported_api", code { throw SecurityException("hidden api") })
        assertEquals("unsupported_api", code { throw NoClassDefFoundError("android/os/Oem") })
        assertEquals("unsupported_api", code { throw NoSuchMethodException("getService") })
        assertEquals("unsupported_api", code { throw java.lang.reflect.InvocationTargetException(SecurityException("denied")) })
        assertEquals("failed", code { throw java.lang.reflect.InvocationTargetException(IllegalStateException("dead")) })
        assertEquals("usage", code { throw OperatorError("usage", "x") })
    }
}

class BindingTest {
    @Test
    fun a_method_is_found_by_its_leading_parameters_and_the_rest_are_filled() {
        val leading = listOf(String::class.java, String::class.java)
        val query = Binding.find(ElevenStyle::class.java, "query", leading + listOf(CharSequence::class.java, Array<String>::class.java, Map::class.java))!!
        assertEquals(6, query.parameterTypes.size)
        // A convention whose leading types differ finds nothing: the op is unsupported, never guessed.
        assertNull(Binding.find(ElevenStyle::class.java, "query", listOf(String::class.java, CharSequence::class.java)))
        assertNull(Binding.find(ElevenStyle::class.java, "insert", leading))

        var seen: List<Any?>? = null
        val target = java.lang.reflect.Proxy.newProxyInstance(javaClass.classLoader, arrayOf(ElevenStyle::class.java)) { _, _, args ->
            seen = args.toList()
            7
        }
        val delete = Binding.find(ElevenStyle::class.java, "delete", leading + listOf(CharSequence::class.java))!!
        val extras = mapOf("pending" to 1)
        assertEquals(7, Binding.invoke(delete, target, arrayOf("com.android.shell", null, "content://x"), extras))
        assertEquals(listOf("com.android.shell", null, "content://x", extras), seen)
    }
}
