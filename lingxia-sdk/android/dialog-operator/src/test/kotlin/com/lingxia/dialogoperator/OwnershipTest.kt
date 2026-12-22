package com.lingxia.dialogoperator

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Over a real `dumpsys activity activities` taken with the save picker over the dev app (Pixel 3, API 31). */
class OwnershipTest {
    private val dump = javaClass.getResource("/save-picker-activities.txt")!!.readText()
    private val app = "com.lingxia.example.lxapp.dev"
    private val picker = "com.google.android.documentsui/com.android.documentsui.picker.PickActivity"
    private val permission = "com.google.android.permissioncontroller/com.android.permissioncontroller.permission.ui.GrantPermissionsActivity"
    private val components = DialogComponents(picker, permission, "android/com.android.internal.app.ChooserActivity")
    private val save = Expect(DialogClass.SAVE_PICKER, app, 10347, Ownership.CREATE_DOCUMENT)

    private fun verdict(dump: String, expect: Expect = save) = Ownership.verdict(Ownership.parse(dump), expect, components)

    private fun reason(verdict: Verdict): String = (verdict as? Verdict.NotOwned)?.reason ?: error("expected not owned, got $verdict")

    @Test
    fun the_picker_record_is_read_whole() {
        val records = Ownership.parse(dump)
        assertEquals(6, records.size)
        val top = records.first()
        assertEquals("494bd65", top.token)
        assertEquals(picker, top.component)
        assertEquals(467, top.task)
        assertEquals(10347, top.launchedFromUid)
        assertEquals(Ownership.CREATE_DOCUMENT, top.action)
        assertEquals("$app/com.lingxia.lxapp.LxAppActivity", top.resultTo)
        assertEquals(467, top.resultToTask)
        assertEquals("RESUMED", top.state)
        assertEquals(
            "com.google.android.apps.nexuslauncher/com.google.android.apps.nexuslauncher.NexusLauncherActivity",
            records[3].component,
        )
    }

    @Test
    fun the_save_picker_raised_by_the_app_is_owned() {
        val owned = verdict(dump) as Verdict.Owned
        assertEquals(DialogClass.SAVE_PICKER, owned.dialogClass)
        assertEquals("494bd65", owned.record.token)
        // A dismiss accepts any class of the app's dialog.
        assertTrue(verdict(dump, Expect(null, app, 10347, null)) is Verdict.Owned)
    }

    @Test
    fun another_app_does_not_own_the_picker() {
        val other = Expect(DialogClass.SAVE_PICKER, "app.lingxia.lxapp.example.dev", 10262, Ownership.CREATE_DOCUMENT)
        assertTrue(reason(verdict(dump, other)).contains("launched by uid 10347"))
    }

    @Test
    fun a_record_missing_a_field_is_never_owned() {
        val noResultTo = dump.lines().filterNot { it.contains("resultTo=ActivityRecord{245ad1c") }.joinToString("\n")
        assertTrue(reason(verdict(noResultTo)).contains("resultTo"))
        val noUid = dump.replaceFirst("launchedFromUid=10347 ", "")
        assertTrue(reason(verdict(noUid)).contains("launchedFromUid"))
        assertTrue(verdict("Permission Denial: can't dump ActivityManager") is Verdict.NotOwned)
    }

    @Test
    fun a_result_into_another_task_is_not_owned() {
        val moved = dump.replace("resultTo=ActivityRecord{245ad1c u0 $app/com.lingxia.lxapp.LxAppActivity t467}",
            "resultTo=ActivityRecord{245ad1c u0 $app/com.lingxia.lxapp.LxAppActivity t999}")
        assertTrue(reason(verdict(moved)).contains("another task"))
    }

    @Test
    fun the_wrong_class_or_action_is_not_owned() {
        val open = Expect(DialogClass.OPEN_PICKER, app, 10347, Ownership.OPEN_DOCUMENT)
        assertTrue(reason(verdict(dump, open)).contains("savePicker"))
        val openDocument = dump.replace("act=android.intent.action.CREATE_DOCUMENT", "act=android.intent.action.OPEN_DOCUMENT")
        assertEquals(DialogClass.OPEN_PICKER, (verdict(openDocument, Expect(null, app, 10347, null)) as Verdict.Owned).dialogClass)
        val tree = dump.replace("act=android.intent.action.CREATE_DOCUMENT", "act=android.intent.action.OPEN_DOCUMENT_TREE")
        assertTrue(reason(verdict(tree, Expect(null, app, 10347, null))).contains("does not know"))
    }

    @Test
    fun a_permission_dialog_is_classified_by_its_component() {
        val prompt = dump.replace(picker, permission)
            .replace("act=android.intent.action.CREATE_DOCUMENT cat=[android.intent.category.OPENABLE] typ=text/markdown ", "")
        val owned = verdict(prompt, Expect(null, app, 10347, null)) as Verdict.Owned
        assertEquals(DialogClass.PERMISSION, owned.dialogClass)
        assertTrue(owned.dialogClass.dismissOnly)
    }

    @Test
    fun only_the_app_on_screen_is_no_dialog() {
        val gone = dump.replaceFirst("state=RESUMED", "state=DESTROYED")
            .replaceFirst("state=STOPPED", "state=RESUMED")
        assertEquals(Verdict.NoDialog, verdict(gone))
    }

    @Test
    fun only_direct_fields_of_the_record_count() {
        // A nested line naming another uid, or a duplicate direct field that disagrees.
        val nested = dump.replaceFirst(
            "          taskDescription: label",
            "            launchedFromUid=10262 nested=true\n          taskDescription: label",
        )
        assertTrue(verdict(nested) is Verdict.Owned)
        val twice = dump.replaceFirst(
            "          taskDescription: label",
            "          launchedFromUid=10262 launchedFromPackage=x\n          taskDescription: label",
        )
        assertTrue(reason(verdict(twice)).contains("two values for uid"))
        // A field name inside another field's value is not that field.
        val embedded = dump.replaceFirst("launchedFromUid=10347 ", "xlaunchedFromUid=10347 ")
        assertTrue(reason(verdict(embedded)).contains("launchedFromUid"))
    }

    @Test
    fun a_dialog_record_without_a_state_or_for_another_user_is_not_owned() {
        val stateless = dump.replaceFirst("state=RESUMED stopped=false", "stopped=false")
        assertTrue(reason(verdict(stateless)).contains("no state"))
        val otherUser = dump.replace("ActivityRecord{494bd65 u0 ", "ActivityRecord{494bd65 u10 ")
        assertTrue(reason(verdict(otherUser)).contains("user 10"))
    }

    @Test
    fun an_unknown_state_is_no_verdict_never_no_dialog() {
        val unknown = dump.replaceFirst("state=RESUMED", "state=SLEEPING")
        assertTrue(reason(verdict(unknown)).contains("unknown state SLEEPING"))
    }

    @Test
    fun an_unclassified_picker_beside_a_classified_dialog_is_not_ignored() {
        val start = dump.indexOf("      * Hist #2:")
        val end = dump.indexOf("      * Hist #", start + 1)
        val tree = dump.substring(start, end)
            .replace("494bd65", "5a5a5a5")
            .replace("act=android.intent.action.CREATE_DOCUMENT", "act=android.intent.action.OPEN_DOCUMENT_TREE")
        val both = dump.substring(0, start) + tree + dump.substring(start)
        assertTrue(reason(verdict(both, Expect(null, app, 10347, null))).contains("does not know"))
    }

    @Test
    fun an_api_34_dump_with_padded_records_and_display_ids_is_read() {
        // vivo V2157A, API 34: AOSP DocumentsUI, `* Hist  #2` and `t28 d0}`.
        val api34 = javaClass.getResource("/save-picker-activities-api34.txt")!!.readText()
        val aosp = DialogComponents("com.android.documentsui/com.android.documentsui.picker.PickActivity", null, null)
        val top = Ownership.parse(api34).first()
        assertEquals("8c9873", top.token)
        assertEquals(28, top.task)
        assertEquals(10312, top.launchedFromUid)
        assertEquals("$app/com.lingxia.lxapp.LxAppActivity", top.resultTo)
        assertEquals(28, top.resultToTask)
        val owned = Ownership.verdict(Ownership.parse(api34), Expect(DialogClass.SAVE_PICKER, app, 10312, Ownership.CREATE_DOCUMENT), aosp)
        assertTrue("$owned", owned is Verdict.Owned)
    }
}
