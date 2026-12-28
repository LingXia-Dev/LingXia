package com.lingxia.lxapp

import com.lingxia.lxapp.WebTargetMenu.Item.COPY_IMAGE
import com.lingxia.lxapp.WebTargetMenu.Item.COPY_LINK
import com.lingxia.lxapp.WebTargetMenu.Item.DOWNLOAD_IMAGE
import com.lingxia.lxapp.WebTargetMenu.Item.OPEN_IN_NEW_TAB
import org.junit.Assert.assertEquals
import org.junit.Test

class WebTargetMenuTest {
    private fun items(link: String = "", image: String = "") = WebTargetMenu.items(link, image)

    @Test
    fun aLinkOpensOnlyWhereItIsAWebAddress() {
        assertEquals(listOf(OPEN_IN_NEW_TAB, COPY_LINK), items(link = "https://a.test/"))
        assertEquals(listOf(COPY_LINK), items(link = "mailto:me@a.test"))
    }

    @Test
    fun anImageOffersWhatItsAddressAllows() {
        assertEquals(listOf(COPY_IMAGE, DOWNLOAD_IMAGE), items(image = "http://a.test/1.png"))
        assertEquals(listOf(COPY_IMAGE), items(image = "data:image/png;base64,iVBO"))
        assertEquals("known to its page alone", emptyList<Any>(), items(image = "blob:https://a.test/1"))
    }

    @Test
    fun anImageInALinkOffersBoth() {
        assertEquals(
            listOf(OPEN_IN_NEW_TAB, COPY_LINK, COPY_IMAGE, DOWNLOAD_IMAGE),
            items("https://a.test/", "https://a.test/1.png")
        )
        assertEquals(emptyList<Any>(), items())
    }
}
