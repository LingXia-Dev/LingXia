package com.lingxia.lxapp

import android.app.Activity
import android.os.Bundle
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import com.lingxia.app.Lingxia
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], manifest = Config.NONE)
class CoverLayoutTest {
    private lateinit var controller: ActivityController<ComponentActivity>
    private lateinit var root: FrameLayout
    private lateinit var page: FrameLayout
    private lateinit var field: EditText
    private var presses = 0

    @Before
    fun openPage() {
        controller = Robolectric.buildActivity(ComponentActivity::class.java).setup()
        val activity = controller.get()
        root = FrameLayout(activity)
        page = FrameLayout(activity)
        field = EditText(activity)
        page.addView(Button(activity).apply { setOnClickListener { presses++ } })
        page.addView(field, FrameLayout.LayoutParams(100, 100))
        root.addView(page)
        activity.setContentView(root)
        settle()
    }

    @After fun close() = controller.close()

    private fun settle() {
        root.measure(
            View.MeasureSpec.makeMeasureSpec(400, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(800, View.MeasureSpec.EXACTLY),
        )
        root.layout(0, 0, 400, 800)
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
    }

    private fun press(x: Float = 200f, y: Float = 400f) {
        val at = SystemClock.uptimeMillis()
        for (action in intArrayOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            MotionEvent.obtain(at, at, action, x, y, 0).also(root::dispatchTouchEvent).recycle()
        }
        settle()
    }

    private fun outOfReach(layer: ViewGroup): Boolean {
        val hidden = layer.importantForAccessibility == View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        assertEquals(hidden, layer.descendantFocusability == ViewGroup.FOCUS_BLOCK_DESCENDANTS)
        return hidden
    }

    private fun cover(takesFocus: Boolean = true) =
        CoverLayout(controller.get(), takesFocus).also { root.addView(it); settle() }

    @Test
    fun aPressOnTheFreeAreaStaysOnTheCover() {
        press()
        assertEquals(1, presses)
        val cover = cover()
        press()
        assertEquals(1, presses)
        root.removeView(cover)
        press()
        assertEquals(2, presses)
    }

    @Test
    fun aButtonOnTheCoverStillTakesItsPress() {
        var closed = 0
        cover().addView(Button(controller.get()).apply { setOnClickListener { closed++ } })
        settle()
        press()
        assertEquals(1, closed)
        assertEquals(0, presses)
    }

    @Test
    fun browserPanelsHideThePageAndBarAndGiveFocusBackOnDismissal() {
        val activity = controller.get()
        val bar = FrameLayout(activity)
        val button = Button(activity)
        var readerReturned = false
        button.accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
                if (action != AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS) {
                    return super.performAccessibilityAction(host, action, args)
                }
                readerReturned = !outOfReach(bar)
                return true
            }
        }
        bar.addView(button)
        root.addView(bar)
        page.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
        settle()

        // Install the chrome without starting a native browser session.
        val browser = LxAppBrowser
        val container = browser.javaClass.getDeclaredField("overlayContainer").apply { isAccessible = true }
        container.set(browser, root)
        try {
            fun checkPanel(title: Int, dismiss: () -> Unit) {
                settle()
                val overlay = root.getChildAt(2)
                assertEquals(Lingxia.localizedString(activity, title), overlay.accessibilityPaneTitle)
                assertTrue(outOfReach(page))
                assertTrue(outOfReach(bar))
                assertFalse(field.requestFocus())
                dismiss()
                settle()
                assertEquals(2, root.childCount)
                assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_YES, page.importantForAccessibility)
                assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO, bar.importantForAccessibility)
                assertTrue(field.isFocused)
            }
            assertTrue(field.requestFocus())
            browser.javaClass.getDeclaredMethod("showTabSwitcher", Activity::class.java)
                .apply { isAccessible = true }.invoke(browser, activity)
            checkPanel(R.string.lx_browser_tabs) { assertTrue(browser.handleBack()) }
            browser.javaClass.getDeclaredField("menuButton").apply { isAccessible = true }.set(browser, button)
            browser.javaClass.getDeclaredMethod("showOverflowMenu", Activity::class.java, View::class.java)
                .apply { isAccessible = true }.invoke(browser, activity, button)
            checkPanel(R.string.lx_capsule_more) { press(10f, 10f) }
            assertTrue(readerReturned)
        } finally {
            browser.dismiss()
        }
    }

    @Test
    fun thePageLosesItsFocusAndIsGivenBackAsItWas() {
        page.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
        page.descendantFocusability = ViewGroup.FOCUS_AFTER_DESCENDANTS
        assertTrue(field.requestFocus())
        val cover = cover()
        assertTrue(outOfReach(page))
        assertFalse(field.isFocused)
        assertFalse(field.requestFocus())
        root.removeView(cover)
        assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_YES, page.importantForAccessibility)
        assertEquals(ViewGroup.FOCUS_AFTER_DESCENDANTS, page.descendantFocusability)
        settle()
        assertTrue("the cursor is where it was", field.isFocused)
    }

    @Test
    fun focusComesBackWithTheLastCoverAndOnlyToWhatIsStillThere() {
        assertTrue(field.requestFocus())
        val album = cover()
        val camera = cover()
        root.removeView(camera)
        settle()
        assertFalse(field.isFocused)
        root.removeView(album)
        // Another one comes in the same breath.
        val preview = cover()
        assertFalse(field.isFocused)
        root.removeView(preview)
        settle()
        assertTrue(field.isFocused)

        val scanner = cover()
        page.removeView(field)
        root.removeView(scanner)
        settle()
        assertFalse(field.isFocused)
    }

    @Test
    fun aPageThatHadNoFocusGetsNone() {
        root.removeView(cover())
        settle()
        assertFalse(field.isFocused)
    }

    @Test
    fun coversLieOverEachOtherAndLeaveInAnyOrder() {
        val album = cover()
        val camera = cover()
        assertTrue(outOfReach(page))
        assertTrue(outOfReach(album))
        assertFalse(outOfReach(camera))
        root.removeView(album)
        assertTrue(outOfReach(page))
        root.removeView(camera)
        assertFalse(outOfReach(page))
    }

    @Test
    fun aHiddenOrLeavingCoverHoldsNothing() {
        val sheet = cover()
        sheet.visibility = View.GONE
        assertFalse(outOfReach(page))
        sheet.visibility = View.VISIBLE
        assertTrue(outOfReach(page))
        sheet.covers = false
        assertFalse(outOfReach(page))
        press()
        assertEquals(1, presses)
    }

    @Test
    fun aCoverBroughtForwardHoldsWhatItPassed() {
        val sheet = cover()
        val other = FrameLayout(controller.get()).also(root::addView)
        assertFalse(outOfReach(other))
        sheet.bringToFront()
        assertTrue(outOfReach(other))
        assertTrue(outOfReach(page))
    }

    /** The side panel comes to the front with every layout, under a sheet that lies higher. */
    @Test
    fun aHigherCoverStaysOnTopOfOneBroughtForward() {
        val panel = cover().apply { elevation = 8f }
        val sheet = cover().apply { elevation = 16f }
        val typed = EditText(controller.get())
        sheet.addView(typed, FrameLayout.LayoutParams(100, 100))
        settle()
        assertTrue(typed.requestFocus())
        panel.bringToFront()
        settle()
        assertFalse(outOfReach(sheet))
        assertTrue(typed.isFocused)
        assertTrue(outOfReach(panel))
        assertTrue(outOfReach(page))

        panel.elevation = 24f
        assertTrue(outOfReach(sheet))
        assertFalse(outOfReach(panel))
    }

    @Test
    fun aViewThatDrawsItsFieldsHearsThatACoverGaveItsFocusBack() {
        var returned = 0
        val drawn = object : View(controller.get()), FocusReturn {
            override fun returnFocus() {
                returned++
                requestFocus()
            }
        }
        drawn.isFocusableInTouchMode = true
        page.addView(drawn, FrameLayout.LayoutParams(100, 100))
        settle()
        assertTrue(drawn.requestFocus())
        field.requestFocus()
        drawn.requestFocus()
        assertEquals("no cover was over it", 0, returned)
        val scanner = cover()
        assertFalse(drawn.isFocused)
        root.removeView(scanner)
        settle()
        assertEquals(1, returned)
        assertTrue(drawn.isFocused)
    }

    @Test
    fun aPageLoadingUnderTheSplashMayFocusItsField() {
        cover(takesFocus = false)
        assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS, page.importantForAccessibility)
        assertTrue(field.requestFocus())
        press()
        assertEquals(0, presses)
    }

    @Test
    fun everyScreenLaidOverThePageIsACover() {
        val root = Regex("""val root = (\S+)\(""")
        val sources = listOf("lingxia", "lingxia-camera", "lingxia-scanner")
            .map { File("..", "$it/src/main/java") }
            .onEach { assertTrue("no sources in ${it.absolutePath}", it.isDirectory) }
            .flatMap { it.walkTopDown() }
            .filter { it.extension == "kt" }
        val kind = Regex("""class (\w+)\([^{]*\) : CoverLayout\(""")
        val covers = sources.mapNotNull { kind.find(it.readText())?.groupValues?.get(1) } +
            listOf("CoverLayout", "Lingxia.coverLayout")
        val screens = sources.filter { ".add(android.R.id.content" in it.readText() }
        assertTrue("found only $screens", screens.size >= 4)
        val open = screens.filter { file ->
            root.find(file.readText().substringAfter("override fun onCreateView("))?.groupValues?.get(1) !in covers
        }.map { it.name }
        assertEquals("a press would reach the page behind", emptyList<String>(), open)
    }
}
