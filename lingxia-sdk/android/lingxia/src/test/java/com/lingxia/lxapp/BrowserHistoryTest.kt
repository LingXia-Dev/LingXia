package com.lingxia.lxapp

import org.junit.Assert.assertEquals
import org.junit.Test

class BrowserHistoryTest {
    private fun back(vararg entries: String, at: Int = entries.lastIndex, dead: Set<String> = setOf("d", "e")) =
        BrowserHistory.stepBack(entries.toList(), at, dead)

    @Test
    fun anOrdinaryPageGoesBackByOne() {
        assertEquals(-1, back("a", "b"))
        assertEquals(-1, back("about:blank", "b"))
        assertEquals(-1, back("a", "b", "c", at = 1))
        assertEquals(0, back("a"))
        assertEquals(0, back(at = -1))
    }

    @Test
    fun theErrorPageGoesBackToThePageBeforeTheDeadAddress() {
        assertEquals(-2, back("a", "d", "about:blank"))
        assertEquals("the engine may name it by its text", -2, back("a", "d", "data:text/html,x"))
        assertEquals("with the slash of the engine", -2, back("a", "d/", "about:blank"))
        assertEquals("nothing before", 0, back("d", "about:blank"))
        assertEquals("the tab's start", -2, back("about:blank", "d", "about:blank"))
    }

    @Test
    fun severalDeadAddressesAreAllPassed() {
        assertEquals(-4, back("a", "d", "about:blank", "e", "about:blank"))
        assertEquals("typed again", -4, back("a", "d", "about:blank", "d", "about:blank"))
    }

    @Test
    fun aRetryTakesThePlaceOfTheErrorPage() {
        assertEquals("failed again", -3, back("a", "d", "d", "about:blank"))
        assertEquals("and again", -4, back("a", "d", "d/", "d", "about:blank"))
        assertEquals("succeeded", -2, back("a", "d", "d"))
        assertEquals("nothing before", 0, back("d", "d"))
        assertEquals("from the next page", -1, back("a", "d", "d", "c"))
        assertEquals("the same page twice, never failed", -1, back("a", "b", "b"))
    }

    @Test
    fun aPageAfterTheErrorPagePassesItToo() {
        assertEquals("typed there", -3, back("a", "d", "about:blank", "c"))
        assertEquals("typed again, it came", -3, back("a", "d", "about:blank", "d"))
        assertEquals("and stays a page", -1, back("a", "d", "about:blank", "d", "c"))
    }

    @Test
    fun aBlankPageThatStandsForNothingIsAPage() {
        assertEquals(-1, back("a", "about:blank", "b"))
        assertEquals(-1, back("a", "about:blank"))
    }
}
