package com.lingxia.dialogoperator

/** One `* Hist #n: ActivityRecord{…}` block of `dumpsys activity activities`. */
data class ActivityRecordInfo(
    val token: String,
    val user: Int,
    val component: String,
    val task: Int,
    val launchedFromUid: Int?,
    val action: String?,
    /** `pkg/cls` of `resultTo`, with its task; null when the dump says `resultTo=null` or omits it. */
    val resultTo: String?,
    val resultToTask: Int?,
    val state: String?,
    /** A field the verdict reads appeared twice with different values: the record is unreadable. */
    val conflict: String? = null,
) {
    val packageName: String get() = component.substringBefore('/')
}

enum class DialogClass(val wire: String, val dismissOnly: Boolean) {
    SAVE_PICKER("savePicker", false),
    OPEN_PICKER("openPicker", false),
    PERMISSION("permission", true),
    SHARE("share", true);

    companion object {
        fun parse(wire: String?): DialogClass? = values().firstOrNull { it.wire == wire }
    }
}

/** The OS components that draw each dialog class on this device, resolved at start. */
data class DialogComponents(val picker: String, val permission: String?, val chooser: String?)

/** `class: null` accepts any class (a dismiss); `action: null` any action. */
data class Expect(
    val dialogClass: DialogClass?,
    val packageName: String,
    val uid: Int,
    val action: String?,
    val user: Int = 0,
)

sealed class Verdict {
    data class Owned(val record: ActivityRecordInfo, val dialogClass: DialogClass) : Verdict()
    data class NotOwned(val reason: String) : Verdict()
    object NoDialog : Verdict()
}

/**
 * Who raised the dialog on top. Parsed from `dumpsys activity activities`; every field the
 * verdict needs must be found, so a dump this parser does not understand is never owned.
 */
object Ownership {
    // Some builds pad `Hist` and add the display (` d0`) to a record's name.
    private val HIST = Regex("""^(\s*)\* Hist\s+#\d+: ActivityRecord\{(\w+) u(\d+) (\S+) t(\d+)(?: d\d+)?\}""")
    private val LAUNCHED_FROM_UID = Regex("""^launchedFromUid=(-?\d+)\b""")
    private val INTENT_ACTION = Regex("""^Intent \{.*?\bact=(\S+)""")
    private val RESULT_TO = Regex("""^resultTo=(null|ActivityRecord\{(\w+) u(\d+) (\S+) t(\d+)(?: d\d+)?\})""")
    private val STATE = Regex("""^state=(\w+)\b""")

    const val CREATE_DOCUMENT = "android.intent.action.CREATE_DOCUMENT"
    const val OPEN_DOCUMENT = "android.intent.action.OPEN_DOCUMENT"
    const val GET_CONTENT = "android.intent.action.GET_CONTENT"

    fun expand(component: String): String {
        val pkg = component.substringBefore('/')
        val cls = component.substringAfter('/')
        return if (cls.startsWith(".")) "$pkg/$pkg$cls" else component
    }

    /**
     * Records in dump order, which is top to bottom per display. Only the record's own field
     * lines count (the first indentation under its header); nested blocks are never read.
     */
    fun parse(dump: String): List<ActivityRecordInfo> {
        val records = mutableListOf<ActivityRecordInfo>()
        val lines = dump.lines()
        var i = 0
        while (i < lines.size) {
            val hist = HIST.find(lines[i])
            if (hist == null) {
                i++
                continue
            }
            val indent = hist.groupValues[1].length
            var fieldIndent = -1
            val fields = HashMap<String, String>()
            var conflict: String? = null
            fun set(name: String, value: String) {
                val before = fields.putIfAbsent(name, value)
                if (before != null && before != value && conflict == null) conflict = name
            }
            i++
            while (i < lines.size) {
                val line = lines[i]
                val lead = line.length - line.trimStart().length
                if (line.isNotBlank() && lead <= indent) break
                if (line.isNotBlank() && fieldIndent < 0) fieldIndent = lead
                if (line.isNotBlank() && lead == fieldIndent) {
                    val text = line.trim()
                    LAUNCHED_FROM_UID.find(text)?.let { set("uid", it.groupValues[1]) }
                    if (text.startsWith("Intent {")) set("action", INTENT_ACTION.find(text)?.groupValues?.get(1) ?: "")
                    RESULT_TO.find(text)?.let { set("resultTo", it.groupValues[1]) }
                    STATE.find(text)?.let { set("state", it.groupValues[1]) }
                }
                i++
            }
            val resultTo = fields["resultTo"]?.takeIf { it != "null" }?.let(RECORD_REF::find)
            records += ActivityRecordInfo(
                token = hist.groupValues[2],
                user = hist.groupValues[3].toInt(),
                component = expand(hist.groupValues[4]),
                task = hist.groupValues[5].toInt(),
                launchedFromUid = fields["uid"]?.toIntOrNull(),
                action = fields["action"]?.takeIf { it.isNotEmpty() },
                resultTo = resultTo?.let { expand(it.groupValues[3]) },
                resultToTask = resultTo?.groupValues?.get(4)?.toIntOrNull(),
                state = fields["state"],
                conflict = conflict,
            )
        }
        return records
    }

    /** `ActivityRecord.State` names. */
    private val STATES = setOf(
        "INITIALIZING", "STARTED", "RESUMED", "PAUSING", "PAUSED", "STOPPING", "STOPPED",
        "FINISHING", "DESTROYING", "DESTROYED", "RESTARTING_PROCESS",
    )

    private val RECORD_REF = Regex("""^ActivityRecord\{(\w+) u(\d+) (\S+) t(\d+)(?: d\d+)?\}$""")

    fun classify(record: ActivityRecordInfo, components: DialogComponents): DialogClass? = when (record.component) {
        components.picker -> when (record.action) {
            CREATE_DOCUMENT -> DialogClass.SAVE_PICKER
            OPEN_DOCUMENT, GET_CONTENT -> DialogClass.OPEN_PICKER
            else -> null
        }
        components.permission -> DialogClass.PERMISSION
        components.chooser -> DialogClass.SHARE
        else -> null
    }

    fun verdict(records: List<ActivityRecordInfo>, expect: Expect, components: DialogComponents): Verdict {
        if (records.isEmpty()) return Verdict.NotOwned("the activity dump has no activity records")
        // A dialog record that cannot be read whole makes uniqueness unprovable.
        val candidates = records.filter { classify(it, components) != null || it.component == components.picker }
        candidates.firstOrNull { it.conflict != null }?.let {
            return Verdict.NotOwned("the record of ${it.component} gives two values for ${it.conflict}")
        }
        candidates.firstOrNull { it.state == null }?.let {
            return Verdict.NotOwned("the record of ${it.component} has no state")
        }
        // A state this operator does not know could be resumed: no verdict rests on it.
        records.firstOrNull { it.state != null && it.state !in STATES }?.let {
            return Verdict.NotOwned("the record of ${it.component} is in an unknown state ${it.state}")
        }
        val resumed = records.filter { it.state == "RESUMED" }
        // A picker with an action this operator does not classify is never "no dialog", nor ignored beside another.
        resumed.firstOrNull { it.component == components.picker && classify(it, components) == null }?.let {
            return Verdict.NotOwned("the picker on screen has an action the operator does not know (${it.action})")
        }
        val dialogs = resumed.mapNotNull { record -> classify(record, components)?.let { record to it } }
        if (dialogs.isEmpty()) return Verdict.NoDialog
        if (dialogs.size > 1) return Verdict.NotOwned("${dialogs.size} system dialogs are resumed at once")
        val (record, dialogClass) = dialogs.single()
        if (record.user != expect.user) return Verdict.NotOwned("the dialog runs for user ${record.user}, not ${expect.user}")
        val uid = record.launchedFromUid ?: return Verdict.NotOwned("the dialog's record has no launchedFromUid")
        if (uid != expect.uid) return Verdict.NotOwned("the dialog was launched by uid $uid, not the app's ${expect.uid}")
        if (dialogClass == DialogClass.SHARE) {
            val appInTask = records.any { it.task == record.task && it.packageName == expect.packageName }
            if (!appInTask) return Verdict.NotOwned("the share sheet is not in a task of ${expect.packageName}")
        } else {
            val resultTo = record.resultTo ?: return Verdict.NotOwned("the dialog's record has no resultTo")
            if (resultTo.substringBefore('/') != expect.packageName) {
                return Verdict.NotOwned("the dialog answers $resultTo, not ${expect.packageName}")
            }
            if (record.resultToTask != record.task) return Verdict.NotOwned("the dialog answers an activity in another task")
        }
        if (expect.dialogClass != null && expect.dialogClass != dialogClass) {
            return Verdict.NotOwned("a ${dialogClass.wire} is up, not a ${expect.dialogClass.wire}")
        }
        if (expect.action != null && expect.action != record.action) {
            return Verdict.NotOwned("the dialog's action is ${record.action}, not ${expect.action}")
        }
        return Verdict.Owned(record, dialogClass)
    }
}
