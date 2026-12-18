package com.lingxia.lxapp.APIs.file

import com.lingxia.lxapp.APIs.file.GrantLedger.Companion.READ
import com.lingxia.lxapp.APIs.file.GrantLedger.Companion.RW
import com.lingxia.lxapp.APIs.file.GrantLedger.Companion.WRITE
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Persisted grants as Android keeps them: one entry per uri, its halves taken and released apart. */
private class FakeGrants : UriGrants {
    val flags = mutableMapOf<String, Int>()

    override fun held() = flags.filterValues { it != 0 }
        .mapValues { (_, f) -> (f and READ != 0) to (f and WRITE != 0) }

    override fun take(uri: String, flags: Int) {
        this.flags[uri] = (this.flags[uri] ?: 0) or flags
    }

    override fun release(uri: String, flags: Int) {
        val now = this.flags[uri] ?: throw SecurityException("no persisted grant for $uri")
        this.flags[uri] = now and flags.inv()
    }
}

private class FakeStore : LedgerStore {
    val values = mutableMapOf<String, Any>()
    override fun all(): Map<String, Any?> = values.toMap()
    override fun put(key: String, value: Any) {
        values[key] = value
    }
    override fun remove(keys: Collection<String>) {
        keys.forEach { values.remove(it) }
    }
}

class GrantLedgerTest {
    private val uri = "content://docs/document/a"
    private val grants = FakeGrants()
    private val ledger = GrantLedger(grants, FakeStore())

    @Test
    fun a_handle_over_the_hosts_read_grant_gives_back_only_the_write_it_took() {
        grants.take(uri, READ)
        assertTrue(ledger.retainHandle(uri))
        assertEquals(RW, grants.flags[uri])
        assertEquals(listOf(uri), ledger.handleGrants())
        ledger.releaseHandle(uri)
        assertEquals("the host keeps its read", READ, grants.flags[uri])
    }

    @Test
    fun a_handle_that_took_both_halves_gives_both_back() {
        assertTrue(ledger.retainHandle(uri))
        ledger.releaseHandle(uri)
        assertEquals(0, grants.flags[uri])
        // A grant the host holds whole is never the ledger's.
        grants.take(uri, RW)
        assertTrue(ledger.retainHandle(uri))
        ledger.releaseHandle(uri)
        assertEquals(RW, grants.flags[uri])
    }

    @Test
    fun a_read_only_pick_of_a_handled_file_keeps_read_after_the_handle_goes() {
        assertTrue(ledger.retainHandle(uri))
        ledger.retainReadOnly(uri, now = 1)
        ledger.releaseHandle(uri)
        assertEquals(READ, grants.flags[uri])
        // And the other order: a pick first, then a handle that takes only write.
        val other = "content://docs/document/b"
        ledger.retainReadOnly(other, now = 2)
        assertTrue(ledger.retainHandle(other))
        ledger.releaseHandle(other)
        assertEquals(READ, grants.flags[other])
    }

    @Test
    fun a_read_only_pick_never_claims_the_hosts_read_under_a_handle() {
        grants.take(uri, READ)
        assertTrue(ledger.retainHandle(uri))
        ledger.retainReadOnly(uri, now = 1)
        ledger.releaseHandle(uri)
        // Pushing the pick out of the bound releases nothing of the host's.
        for (n in 0..GrantLedger.MAX_READ_ONLY) ledger.retainReadOnly("content://docs/document/x$n", now = 10L + n)
        assertEquals(READ, grants.flags[uri])
    }
}
