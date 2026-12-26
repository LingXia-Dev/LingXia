package com.lingxia.lxapp

import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.ImageButton
import androidx.activity.ComponentActivity
import com.lingxia.app.Lingxia
import com.lingxia.lxapp.chrome.CapsuleButton
import com.lingxia.lxapp.chrome.NavigationBar
import java.util.Locale
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Before the runtime is up, the app's language is the process locale. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], manifest = Config.NONE)
class AccessibleNameTest {
    private val processLocale = Locale.getDefault()

    @After fun restore() = Locale.setDefault(processLocale)

    private fun names(view: View): List<String> = listOfNotNull(view.accessibleName()) +
        ((view as? ViewGroup)?.let { group -> (0 until group.childCount).flatMap { names(group.getChildAt(it)) } }
            ?: emptyList())

    @Test
    fun chromeThatIsUpFollowsAChangeOfTheAppsLanguage() {
        Locale.setDefault(Locale.US)
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            val bar = NavigationBar(controller.get())
            val capsule = CapsuleButton(
                controller.get(),
                backgroundColor = 0,
                foregroundColor = 0,
                dividerColor = 0,
                interactionColor = 0,
            )
            assertEquals(listOf("Back", "Home"), names(bar))
            assertEquals(listOf("More", "Close"), names(capsule))
            Locale.setDefault(Locale.SIMPLIFIED_CHINESE)
            assertEquals(listOf("返回", "首页"), names(bar))
            assertEquals(listOf("更多", "关闭"), names(capsule))
        }
    }

    /** The sheet's grabber takes drags only; a double tap reaches what its name says. */
    @Test
    fun aPressBelongsToTheNameInTheLanguageOfTheMoment() {
        Locale.setDefault(Locale.US)
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            var presses = 0
            val view = View(controller.get()).also(controller.get()::setContentView)
            view.nameWhenAsked(press = { ++presses > 0 }) {
                Lingxia.localizedString(controller.get(), R.string.lx_sheet_expand)
            }
            val label = {
                view.createAccessibilityNodeInfo().actionList
                    .single { it.id == AccessibilityNodeInfo.ACTION_CLICK }.label.toString()
            }
            assertEquals("Expand", label())
            Locale.setDefault(Locale.SIMPLIFIED_CHINESE)
            assertEquals("展开", label())
            assertEquals("展开", view.accessibleName())
            assertTrue(view.performAccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, null))
            assertEquals(1, presses)
        }
    }

    @Test
    fun aViewWithoutANameHasNone() {
        Robolectric.buildActivity(ComponentActivity::class.java).setup().use { controller ->
            val view = ImageButton(controller.get()).also(controller.get()::setContentView)
            assertNull(view.accessibleName())
            view.contentDescription = "Host"
            assertEquals("Host", view.accessibleName())
        }
    }
}
