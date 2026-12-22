package com.lingxia.view;

import org.json.JSONArray;
import org.json.JSONObject;

/** Frame pieces with every field the frame contract requires, for tests to adjust with put. */
final class GpuFixtures {
    private GpuFixtures() {}

    /** A focused editor's text and selection, with nothing to undo or redo. */
    static JSONObject edit(String text, int anchor, int focus) throws Exception {
        return new JSONObject().put("text", text).put("selection", new JSONArray(new int[]{anchor, focus}))
            .put("focused", true).put("canUndo", false).put("canRedo", false);
    }

    /** The core's keyboard configuration for a plain single-line editor. */
    static JSONObject ime() throws Exception {
        return new JSONObject().put("keyboard", "text").put("secure", false).put("multiline", false).put("capitalize", "none")
            .put("suggestions", true).put("returnKey", "done").put("returnInsertsNewline", false).put("hideOnSubmit", true)
            .put("picker", JSONObject.NULL).put("autoComplete", JSONObject.NULL).put("maxLength", JSONObject.NULL);
    }

    /** A visible, enabled semantic node with no name, children or actions. */
    static JSONObject semantic(String role) throws Exception {
        return new JSONObject().put("id", 1).put("index", 0).put("role", role).put("name", "").put("text", "")
            .put("testId", "").put("bounds", new JSONArray(new double[]{0, 0, 100, 40})).put("visible", true)
            .put("enabled", true).put("focusable", false).put("clickable", false).put("focused", false)
            .put("scrollable", false).put("children", new JSONArray()).put("actions", new JSONArray());
    }

    /** An enabled text input showing {@code edit}. */
    static JSONObject input(JSONObject edit) throws Exception {
        return new JSONObject().put("value", edit.optString("text")).put("placeholder", "").put("secure", false)
            .put("keyboard", "text").put("autoFocus", false).put("submitOnEnter", false).put("enabled", true)
            .put("scrollOffset", new JSONArray(new double[]{0, 0})).put("ime", ime()).put("edit", edit)
            .put("raiseKeyboard", false);
    }
}
