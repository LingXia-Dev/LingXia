package com.lingxia.lxapp.APIs

import org.junit.Assert.assertEquals
import org.junit.Test

class DocumentStripTest {
    @Test fun aFullScreenDocumentStartsItsStripBelowTheNotch() = assertEquals(96, DocumentStrip.top(0, 96))

    @Test fun aTallSheetKeepsOnlyTheRestOfTheNotchFree() = assertEquals(56, DocumentStrip.top(40, 96))

    @Test fun aSurfaceBelowTheStatusBarStartsWithItsStrip() = assertEquals(0, DocumentStrip.top(600, 96))
}
