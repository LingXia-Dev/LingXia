package com.lingxia.lxapp.APIs

/**
 * The strip above a web document native code owns: it holds the close button, so that this lies on
 * nothing of the page. The surface keeps its size and the document gets what is left.
 */
internal object DocumentStrip {
    /** The button's touch area too. */
    const val HEIGHT_DP = 48

    /** The strip's top in a surface that starts at [surfaceTop]: below what the system covers down to [safeTop]. */
    fun top(surfaceTop: Int, safeTop: Int): Int = (safeTop - surfaceTop).coerceAtLeast(0)
}
