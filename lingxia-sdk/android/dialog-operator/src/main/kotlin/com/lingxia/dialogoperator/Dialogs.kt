package com.lingxia.dialogoperator

import android.graphics.Rect
import android.os.Bundle
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest

/**
 * The app's dialog on screen: binding it (ownership from the activity dump, then its one
 * accessibility window), snapshots with refs, and acts that revalidate everything first.
 */
class Dialogs(
    private val automation: Automation,
    private val components: DialogComponents,
    private val appPackage: String,
    private val appUid: Int,
    private val user: Int,
) {
    private class Bound(val record: ActivityRecordInfo, val dialogClass: DialogClass, val window: AccessibilityWindowInfo)

    private class NodeRecord(val path: IntArray, val className: String, val id: String?, val bounds: Rect)

    private class Snapshot(
        val seq: Long,
        val generation: Long,
        val token: String,
        val windowId: Int,
        val dialogClass: DialogClass,
        val fingerprint: String,
        val refs: Map<String, NodeRecord>,
    )

    private var signature: String? = null
    private var generation = 0L
    private var snapshotSeq = 0L
    private var last: Snapshot? = null

    /** Bumps when the window set or the dialog's activity record changes. */
    private fun currentGeneration(token: String?): Long {
        // The IME comes and goes with focus; covering is checked at each tap instead.
        val windows = automation.windows()
            .filter { it.type != AccessibilityWindowInfo.TYPE_INPUT_METHOD }
            .map { "${it.id}:${it.type}:${Automation.rootPackage(it)}" }
            .sorted()
        val now = (windows + "record:$token").joinToString(",")
        if (now != signature) {
            signature = now
            generation += 1
        }
        return generation
    }

    private fun expect(args: JSONObject): Expect {
        val expect = args.optJSONObject("expect") ?: JSONObject()
        val dialogClass = if (expect.isNull("class")) null else {
            DialogClass.parse(expect.optString("class"))
                ?: throw OperatorError("usage", "unknown dialog class ${expect.optString("class")}")
        }
        val action = if (expect.isNull("action")) null else expect.optString("action")
        return Expect(dialogClass, appPackage, appUid, action, user)
    }

    private fun expectAny() = Expect(null, appPackage, appUid, null, user)

    private fun verdict(expect: Expect): Verdict =
        Ownership.verdict(Ownership.parse(Shell.run("dumpsys", "activity", "activities")), expect, components)

    private fun bind(expect: Expect): Bound {
        val owned = when (val verdict = verdict(expect)) {
            is Verdict.Owned -> verdict
            is Verdict.NotOwned -> throw OperatorError("system_dialog_not_owned", verdict.reason)
            Verdict.NoDialog -> throw OperatorError("not_found", "no dialog of $appPackage is on screen")
        }
        val windows = automation.windows().filter {
            it.type == AccessibilityWindowInfo.TYPE_APPLICATION && Automation.rootPackage(it) == owned.record.packageName
        }
        val window = windows.singleOrNull() ?: throw OperatorError(
            "system_dialog_not_owned",
            "${windows.size} windows of ${owned.record.packageName} are on screen, not one",
        )
        return Bound(owned.record, owned.dialogClass, window)
    }

    private fun info(bound: Bound, generation: Long, snapshot: Long): JSONObject = JSONObject().apply {
        put("class", bound.dialogClass.wire)
        when (bound.dialogClass) {
            DialogClass.SAVE_PICKER -> put("kind", "pick.saveFile")
            DialogClass.SHARE -> put("kind", "share")
            else -> {}
        }
        put("package", bound.record.packageName)
        put("generation", generation)
        put("snapshot", snapshot)
        put("record", bound.record.token)
        put("window", bound.window.id)
    }

    fun snapshot(args: JSONObject): JSONObject {
        val bound = bind(expect(args))
        val generation = currentGeneration(bound.record.token)
        val root = bound.window.root ?: throw OperatorError("not_found", "the dialog's window has no content yet")
        val refs = LinkedHashMap<String, NodeRecord>()
        val nodes = JSONArray()
        walk(root, IntArray(0), refs, nodes)
        snapshotSeq += 1
        last = Snapshot(snapshotSeq, generation, bound.record.token, bound.window.id, bound.dialogClass, fingerprint(root), refs)
        return JSONObject().put("dialog", info(bound, generation, snapshotSeq)).put("nodes", nodes)
    }

    private fun walk(node: AccessibilityNodeInfo, path: IntArray, refs: MutableMap<String, NodeRecord>, out: JSONArray) {
        if (!node.isVisibleToUser) return
        val text = node.text?.toString()?.takeIf { it.isNotEmpty() }
        val label = node.contentDescription?.toString()?.takeIf { it.isNotEmpty() }
        val shown = text != null || label != null || node.isClickable || node.isEditable || node.isCheckable || node.isScrollable
        fun children(into: JSONArray) {
            for (index in 0 until node.childCount) {
                val child = node.getChild(index) ?: continue
                walk(child, path + index, refs, into)
            }
        }
        // A node with nothing to say is skipped; its children take its place.
        if (!shown) return children(out)
        val bounds = Rect().also(node::getBoundsInScreen)
        val ref = "e${refs.size + 1}"
        refs[ref] = NodeRecord(path, node.className?.toString().orEmpty(), node.viewIdResourceName, bounds)
        val children = JSONArray().also(::children)
        out.put(JSONObject().apply {
            put("ref", ref)
            put("role", role(node))
            text?.let { put("text", it) }
            label?.let { put("label", it) }
            node.viewIdResourceName?.let { put("id", it) }
            put("editable", node.isEditable)
            put("enabled", node.isEnabled)
            put("bounds", JSONArray(listOf(bounds.left, bounds.top, bounds.width(), bounds.height())))
            if (children.length() > 0) put("children", children)
        })
    }

    private fun role(node: AccessibilityNodeInfo): String {
        val name = node.className?.toString().orEmpty()
        val parent = node.parent?.className?.toString().orEmpty()
        return when {
            node.isEditable || name.endsWith("EditText") -> "textField"
            name.endsWith("CheckBox") -> "checkbox"
            name.endsWith("Switch") -> "switch"
            name.endsWith("Button") -> "button"
            name.endsWith("RecyclerView") || name.endsWith("ListView") || name.endsWith("GridView") -> "list"
            parent.endsWith("RecyclerView") || parent.endsWith("ListView") || parent.endsWith("GridView") -> "cell"
            node.isClickable -> "button"
            name.endsWith("ImageView") -> "image"
            name.endsWith("TextView") -> "text"
            else -> "other"
        }
    }

    /** Every node's identity; a field's own text is left out, so a fill does not stale its snapshot. */
    private fun fingerprint(root: AccessibilityNodeInfo): String {
        val digest = MessageDigest.getInstance("SHA-256")
        fun visit(node: AccessibilityNodeInfo, depth: Int) {
            val bounds = Rect().also(node::getBoundsInScreen)
            val text = if (node.isEditable) "" else node.text?.toString().orEmpty()
            digest.update(
                "$depth|${node.className}|${node.viewIdResourceName}|$text|${node.contentDescription}|${node.isVisibleToUser}|$bounds\n"
                    .toByteArray(),
            )
            for (index in 0 until node.childCount) node.getChild(index)?.let { visit(it, depth + 1) }
        }
        visit(root, 0)
        return Frames.hex(digest.digest())
    }

    private class Target(val bound: Bound, val node: AccessibilityNodeInfo, val snapshot: Snapshot)

    /** A ref is usable only while the dialog, its window, the generation and the whole tree are as snapshotted. */
    private fun resolve(args: JSONObject): Target {
        val snapshot = last ?: throw OperatorError("stale", "no snapshot of this operator start; take one first")
        val dialog = args.optJSONObject("dialog") ?: throw OperatorError("usage", "`dialog` is required")
        if (dialog.optLong("snapshot") != snapshot.seq || dialog.optLong("generation") != snapshot.generation) {
            throw OperatorError("stale", "the ref is from snapshot ${dialog.optLong("snapshot")}; the latest is ${snapshot.seq}")
        }
        val ref = args.optJSONObject("node")?.optString("ref").orEmpty()
        val record = snapshot.refs[ref] ?: throw OperatorError("stale", "snapshot ${snapshot.seq} has no ref `$ref`")
        val bound = bind(Expect(snapshot.dialogClass, appPackage, appUid, null, user))
        if (bound.record.token != snapshot.token || bound.window.id != snapshot.windowId) {
            throw OperatorError("stale", "the dialog of snapshot ${snapshot.seq} is gone")
        }
        if (currentGeneration(bound.record.token) != snapshot.generation) {
            throw OperatorError("stale", "the windows changed since snapshot ${snapshot.seq}")
        }
        val root = bound.window.root ?: throw OperatorError("stale", "the dialog's window has no content")
        if (fingerprint(root) != snapshot.fingerprint) {
            throw OperatorError("stale", "the dialog changed since snapshot ${snapshot.seq}; take a new one")
        }
        val node = Automation.childPath(root, record.path)
        val bounds = node?.let { Rect().also(it::getBoundsInScreen) }
        if (node == null || node.className?.toString() != record.className || node.viewIdResourceName != record.id || bounds != record.bounds) {
            throw OperatorError("stale", "`$ref` is no longer the node snapshot ${snapshot.seq} saw")
        }
        if (bound.dialogClass.dismissOnly) {
            throw OperatorError("unsupported", "a ${bound.dialogClass.wire} dialog can only be dismissed")
        }
        return Target(bound, node, snapshot)
    }

    /**
     * Global input (a tap, Back) goes to whatever is on top: the bound window must be the focused,
     * active one and, at [x],[y], no higher window may cover it.
     */
    private fun requireFront(bound: Bound, x: Int? = null, y: Int? = null) {
        val windows = automation.windows()
        val window = windows.firstOrNull { it.id == bound.window.id }
            ?: throw OperatorError("stale", "the dialog's window is gone")
        if (!window.isFocused || !window.isActive) {
            throw OperatorError("failed", "the dialog's window is not the focused one; the operator does not send it input")
        }
        if (x != null && y != null) {
            val over = windows.firstOrNull {
                it.id != window.id && it.layer > window.layer && Rect().also(it::getBoundsInScreen).contains(x, y)
            }
            if (over != null) {
                throw OperatorError("failed", "a ${Automation.typeName(over.type)} window covers the node; the operator does not tap through it")
            }
        }
    }

    fun setText(args: JSONObject, cancel: () -> Unit): JSONObject {
        val target = resolve(args)
        val text = args.optString("text")
        if (!target.node.isEditable) throw OperatorError("usage", "the ref is not a text field")
        cancel()
        if (!target.node.performAction(AccessibilityNodeInfo.ACTION_FOCUS) && !target.node.isFocused) {
            throw OperatorError("failed", "the text field refused focus")
        }
        // Focus can relayout or replace the dialog: everything the ref stood for is checked again.
        val focused = resolve(args)
        val node = focused.node
        if (!node.refresh()) throw OperatorError("stale", "the text field is gone")
        if (!node.isEditable) throw OperatorError("stale", "the field is no longer editable")
        val window = automation.windows().firstOrNull { it.id == focused.bound.window.id }
        if (!node.isFocused || window?.isFocused != true) {
            throw OperatorError("failed", "the text field did not take focus in the dialog's focused window")
        }
        val arguments = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        cancel()
        if (!node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, arguments)) {
            throw OperatorError("failed", "the text field refused the text")
        }
        if (!node.refresh()) throw OperatorError("failed", "the text field is gone after setting the text")
        val now = node.text?.toString().orEmpty()
        if (now != text) throw OperatorError("failed", "the field reads `$now` after setting `$text`")
        return JSONObject().put("text", now)
    }

    /** Something an act could have caused: another record on top, other windows, another tree. */
    private fun changed(snapshot: Snapshot): Boolean {
        val top = runCatching { bind(expectAny()) }.getOrNull() ?: return true
        if (top.record.token != snapshot.token || top.window.id != snapshot.windowId) return true
        if (currentGeneration(top.record.token) != snapshot.generation) return true
        val root = top.window.root ?: return true
        return fingerprint(root) != snapshot.fingerprint
    }

    private fun awaitChange(snapshot: Snapshot, withinMs: Long, cancel: () -> Unit): Boolean {
        val until = SystemClock.uptimeMillis() + withinMs
        while (true) {
            if (changed(snapshot)) return true
            if (SystemClock.uptimeMillis() >= until) return false
            cancel()
            SystemClock.sleep(100)
        }
    }

    fun click(args: JSONObject, cancel: () -> Unit): JSONObject {
        var target = resolve(args)
        val name = target.node.className?.toString().orEmpty()
        var acted = false
        if (target.node.isClickable && name.endsWith("Button")) {
            cancel()
            target.node.performAction(AccessibilityNodeInfo.ACTION_CLICK)
            acted = awaitChange(target.snapshot, 300, cancel)
        }
        if (!acted) {
            if (Shell.touchExploration()) {
                throw OperatorError("unavailable", "a screen reader is on: one tap only moves its focus, so the operator does not tap")
            }
            // The checks above took time: bind and resolve again right before the tap.
            target = resolve(args)
            val bounds = Rect().also(target.node::getBoundsInScreen)
            val window = Rect().also(target.bound.window::getBoundsInScreen)
            if (!window.contains(bounds.centerX(), bounds.centerY())) {
                throw OperatorError("failed", "the node's centre is outside the dialog's window")
            }
            requireFront(target.bound, bounds.centerX(), bounds.centerY())
            cancel()
            if (!Input.tap(automation.ui, bounds.exactCenterX(), bounds.exactCenterY())) {
                throw OperatorError("failed", "the tap was not injected")
            }
        }
        awaitChange(target.snapshot, 1500, cancel)
        return JSONObject().put("dialog", after())
    }

    /** The app's dialog now, or null when none is up; a dialog not provably the app's is ambiguous. */
    private fun after(): Any = try {
        val bound = bind(expectAny())
        info(bound, currentGeneration(bound.record.token), snapshotSeq)
    } catch (error: OperatorError) {
        when (error.code) {
            "not_found" -> JSONObject.NULL
            "system_dialog_not_owned" -> throw OperatorError("ambiguous", "after the act: ${error.message}")
            else -> throw error
        }
    }

    /**
     * One Back after a fresh ownership check, bound to `dialog.record` once a Back went to it.
     * The bound dialog is gone only when the dump shows no dialog or another record on top;
     * a dump that proves neither is `ambiguous`, never success.
     */
    fun back(args: JSONObject, cancel: () -> Unit): JSONObject {
        val wanted = args.optJSONObject("dialog")?.optString("record")?.takeIf { it.isNotEmpty() }
        when (val verdict = verdict(expect(args))) {
            Verdict.NoDialog -> return JSONObject().put("gone", true).put("acted", false)
            is Verdict.NotOwned -> throw OperatorError("system_dialog_not_owned", verdict.reason)
            is Verdict.Owned -> if (wanted != null && verdict.record.token != wanted) {
                return JSONObject().put("gone", true).put("acted", false)
            }
        }
        val bound = bind(expect(args))
        if (wanted != null && bound.record.token != wanted) return JSONObject().put("gone", true).put("acted", false)
        requireFront(bound)
        cancel()
        if (!automation.back()) throw OperatorError("failed", "the system refused Back")
        val until = SystemClock.uptimeMillis() + 1000
        var unclear: String? = null
        while (SystemClock.uptimeMillis() < until) {
            cancel()
            SystemClock.sleep(200)
            when (val top = verdict(expectAny())) {
                Verdict.NoDialog -> return gone(bound)
                is Verdict.Owned -> {
                    if (top.record.token != bound.record.token) return gone(bound)
                    unclear = null
                }
                is Verdict.NotOwned -> unclear = top.reason
            }
        }
        if (unclear != null) throw OperatorError("ambiguous", "after Back, whether the dialog left is unclear: $unclear")
        return JSONObject().put("gone", false).put("acted", true).put("record", bound.record.token)
    }

    private fun gone(bound: Bound) =
        JSONObject().put("gone", true).put("acted", true).put("record", bound.record.token)
}
