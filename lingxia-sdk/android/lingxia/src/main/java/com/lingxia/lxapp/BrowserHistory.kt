package com.lingxia.lxapp

/** What a browser tab's history says to Back. */
internal object BrowserHistory {
    /**
     * How far back the page before [current] lies; 0 without one. The error page has an entry of
     * its own after the address that failed, one of [dead], and its Retry puts the address there
     * once more: Back to any of them would fail again and end where it began.
     */
    fun stepBack(entries: List<String>, current: Int, dead: Set<String>): Int {
        if (current !in entries.indices) return 0
        val urls = entries.map { it.trimEnd('/') }
        val failed = dead.mapTo(HashSet()) { it.trimEnd('/') }
        fun isErrorPage(at: Int) = at > 0 && standsForAnother(entries[at]) && urls[at - 1] in failed
        var at = if (isErrorPage(current)) current - 1 else current
        while (true) {
            val url = urls[at--]
            while (at >= 0 && url in failed && urls[at] == url) at--
            if (!isErrorPage(at)) break
            at--
        }
        return if (at < 0) 0 else at - current
    }

    /** The engine keeps a document it was handed under its text or under the blank address. */
    private fun standsForAnother(url: String): Boolean =
        url.isEmpty() || url.startsWith("about:blank", ignoreCase = true) || url.startsWith("data:", ignoreCase = true)
}
