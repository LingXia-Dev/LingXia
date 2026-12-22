package com.lingxia.view;

import android.graphics.Rect;
import android.os.Build;
import android.util.Log;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import com.lingxia.view.generated.GpuFrame;
import com.lingxia.view.generated.GpuSemantics;
import org.json.JSONArray;
import org.json.JSONObject;

/** Maps the shared semantic projection onto AccessibilityNodeInfo; no role or state inference here. */
final class GpuAccessibility {
    /** A swipe row's `aria-actions` entries, by position. */
    static final int CUSTOM_ACTION = 0x02020000;
    static final int SET_PROGRESS = 16908349;
    /** An `onPinch` element's "Zoom in" and "Zoom out", past the `aria-actions` range. */
    static final int ZOOM_IN_ACTION = CUSTOM_ACTION + 8, ZOOM_OUT_ACTION = CUSTOM_ACTION + 9;
    /** A reorder handle's "Move earlier" and "Move later". */
    static final int MOVE_BACKWARD_ACTION = CUSTOM_ACTION + 10, MOVE_FORWARD_ACTION = CUSTOM_ACTION + 11;
    /** AndroidX `AccessibilityNodeInfoCompat.setRoleDescription` key, read by TalkBack. */
    static final String ROLE_DESCRIPTION = "AccessibilityNodeInfo.roleDescription";

    // Rust action opcodes; see the JNI accessibility codec.
    static final int FOCUS = 0, CLEAR_FOCUS = 1, CLICK = 2, SHOW_ON_SCREEN = 3, SCROLL_FORWARD = 4, SCROLL_BACKWARD = 5,
        PROGRESS = 6, SET_TEXT = 7, SET_SELECTION = 8, COPY = 11, CUT = 12, PASTE = 13,
        CUSTOM = 14, DISMISS = 15, ZOOM_IN = 16, ZOOM_OUT = 17, MOVE_BACKWARD = 18, MOVE_FORWARD = 19;

    /** Roles already reported as unmapped, so each is logged once. */
    private static final java.util.Set<String> UNMAPPED_ROLES = java.util.Collections.synchronizedSet(new java.util.HashSet<>());

    static String className(String role) {
        switch (role) {
            case GpuSemantics.ROLE_BUTTON: return "android.widget.Button";
            case GpuSemantics.ROLE_CHECK_BOX: return "android.widget.CheckBox";
            case GpuSemantics.ROLE_SWITCH: return "android.widget.Switch";
            case GpuSemantics.ROLE_RADIO_GROUP: return "android.widget.RadioGroup";
            case GpuSemantics.ROLE_RADIO_BUTTON: return "android.widget.RadioButton";
            case GpuSemantics.ROLE_TEXT_FIELD: return "android.widget.EditText";
            case GpuSemantics.ROLE_SCROLL_VIEW: return "android.widget.ScrollView";
            case GpuSemantics.ROLE_HORIZONTAL_SCROLL_VIEW: return "android.widget.HorizontalScrollView";
            case GpuSemantics.ROLE_IMAGE: return "android.widget.ImageView";
            case GpuSemantics.ROLE_VIDEO: return "android.widget.VideoView";
            case GpuSemantics.ROLE_WEB_VIEW: return "android.webkit.WebView";
            case GpuSemantics.ROLE_SLIDER: return "android.widget.SeekBar";
            case GpuSemantics.ROLE_PROGRESS_BAR: return "android.widget.ProgressBar";
            case GpuSemantics.ROLE_LIST: return "android.widget.ListView";
            case GpuSemantics.ROLE_COMBO_BOX: return "android.widget.Spinner";
            case GpuSemantics.ROLE_GRID: return "android.widget.GridView";
            case GpuSemantics.ROLE_GRID_CELL: return "android.widget.Button";
            case GpuSemantics.ROLE_LIST_BOX: return "android.widget.ListView";
            case GpuSemantics.ROLE_OPTION: return "android.widget.CheckedTextView";
            case GpuSemantics.ROLE_MENU: return "android.widget.ListView";
            case GpuSemantics.ROLE_MENU_ITEM: return "android.widget.Button";
            case GpuSemantics.ROLE_GROUP: case GpuSemantics.ROLE_TAB_PANEL: case GpuSemantics.ROLE_ROW:
                return "android.view.ViewGroup";
            case GpuSemantics.ROLE_TAB_LIST: return "android.widget.TabWidget";
            case GpuSemantics.ROLE_TAB: case GpuSemantics.ROLE_TREE_ITEM: return "android.widget.Button";
            case GpuSemantics.ROLE_TOOLBAR: return "android.widget.Toolbar";
            case GpuSemantics.ROLE_TREE: return "android.widget.ListView";
            case GpuSemantics.ROLE_MENU_ITEM_CHECK_BOX: case GpuSemantics.ROLE_MENU_ITEM_RADIO:
                return "android.widget.CheckedTextView";
            // Links (with a role description), headings, list items, alerts, status and dialogs read as text plus their traits.
            case GpuSemantics.ROLE_TEXT: case GpuSemantics.ROLE_LINK: case GpuSemantics.ROLE_HEADING:
            case GpuSemantics.ROLE_LIST_ITEM: case GpuSemantics.ROLE_DIALOG: case GpuSemantics.ROLE_ALERT_DIALOG:
            case GpuSemantics.ROLE_ALERT: case GpuSemantics.ROLE_STATUS: case GpuSemantics.ROLE_TOOLTIP:
            case GpuSemantics.ROLE_COLUMN_HEADER: case GpuSemantics.ROLE_ROW_HEADER:
                return "android.widget.TextView";
            // A role without a case here is a bug the schema check catches; a shipping host reads it as a group.
            default:
                if (UNMAPPED_ROLES.add(role)) Log.w("LingXia.UI", "unmapped semantic role " + role);
                return "android.view.ViewGroup";
        }
    }

    static boolean hasAction(JSONObject node, String kind) {
        GpuFrame.SemanticAction[] actions = new GpuFrame.SemanticNode(node).actions();
        for (int i = 0; actions != null && i < actions.length; i++)
            if (kind.equals(actions[i].kind())) return true;
        return false;
    }

    static Rect pixels(float[] bounds, float scale) {
        if (bounds == null || bounds.length < 4) return new Rect();
        return new Rect((int)(bounds[0] * scale), (int)(bounds[1] * scale),
            (int)((bounds[0] + bounds[2]) * scale), (int)((bounds[1] + bounds[3]) * scale));
    }

    private static String text(String value) { return value == null ? "" : value; }

    private static String string(View host, int id) { return host.getContext().getString(id); }

    /**
     * The phrases Android has no state for, in order: value, level, sort, current, read-only.
     * Expansion is left to TalkBack, which speaks it from the expand and collapse actions.
     */
    static String phrases(View host, GpuFrame.SemanticNode node) {
        java.util.List<String> parts = new java.util.ArrayList<>();
        String value = text(node.value());
        if (!value.isEmpty()) parts.add(value);
        Long level = node.level();
        if (level != null)
            parts.add(host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_level, String.valueOf(level)));
        String sort = text(node.sort());
        if ("ascending".equals(sort)) parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_sorted_ascending));
        else if ("descending".equals(sort)) parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_sorted_descending));
        String current = node.current();
        if (current != null) {
            switch (current) {
                case "page": parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_current_page)); break;
                case "step": parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_current_step)); break;
                case "location": parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_current_location)); break;
                case "date": parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_current_date)); break;
                default: parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_current)); break;
            }
        }
        if (Boolean.TRUE.equals(node.readOnly())) parts.add(string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_read_only));
        return android.text.TextUtils.join(", ", parts);
    }

    /** The checked or on wording TalkBack would say, which a state description replaces; empty when not checkable. */
    static String checkedState(View host, GpuFrame.SemanticNode node, String role) {
        if (Boolean.TRUE.equals(node.mixed())) return string(host, com.lingxia.lxapp.R.string.lx_gpu_a11y_mixed);
        Boolean checked = node.checked() != null ? node.checked() : node.pressed();
        if (checked == null) return "";
        if (GpuSemantics.ROLE_SWITCH.equals(role))
            return string(host, checked ? com.lingxia.lxapp.R.string.lx_gpu_a11y_on : com.lingxia.lxapp.R.string.lx_gpu_a11y_off);
        return string(host, checked ? com.lingxia.lxapp.R.string.lx_gpu_a11y_checked : com.lingxia.lxapp.R.string.lx_gpu_a11y_not_checked);
    }

    /** Populate `info` for `node`; `parent` is the containing group's projection, if any. */
    static void populate(AccessibilityNodeInfo info, View host, JSONObject json, JSONObject parentJson, float scale,
            boolean accessibilityFocused, String packageName) {
        GpuFrame.SemanticNode node = new GpuFrame.SemanticNode(json);
        String role = text(node.role());
        info.setPackageName(packageName);
        // A Spinner is a button to TalkBack: an editable combobox stays an EditText.
        info.setClassName(GpuSemantics.ROLE_COMBO_BOX.equals(role) && node.textField() != null
            ? className(GpuSemantics.ROLE_TEXT_FIELD) : className(role));
        info.setText(text(node.text()));
        // TalkBack speaks this in place of the class role; a link has no widget class of its own.
        if (GpuSemantics.ROLE_LINK.equals(role))
            info.getExtras().putCharSequence(ROLE_DESCRIPTION, host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_link));
        String name = text(node.name());
        // Android has no busy state; the spoken name carries it.
        if (Boolean.TRUE.equals(node.busy())) {
            String busy = host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_busy);
            String spoken = name.isEmpty() ? text(node.text()) : name;
            name = spoken.isEmpty() ? busy : spoken + ", " + busy;
        }
        if (!name.isEmpty() && !name.equals(text(node.text()))) info.setContentDescription(name);
        // A select's chosen label, a level, sort, current item and read-only are spoken as state.
        // Android has no partly checked state before API 36: its state description says it.
        boolean mixed = Boolean.TRUE.equals(node.mixed());
        String phrases = phrases(host, node);
        if (!phrases.isEmpty() || mixed) {
            if (Build.VERSION.SDK_INT >= 30) {
                // The description replaces TalkBack's own checked wording, so it leads.
                String own = checkedState(host, node, role);
                info.setStateDescription(own.isEmpty() ? phrases : phrases.isEmpty() ? own : own + ", " + phrases);
            } else if (!name.isEmpty()) {
                String spoken = mixed ? checkedState(host, node, role) : "";
                if (!phrases.isEmpty()) spoken = spoken.isEmpty() ? phrases : spoken + ", " + phrases;
                info.setContentDescription(name + ", " + spoken);
            }
        }
        info.setVisibleToUser(node.visible());
        if (Build.VERSION.SDK_INT >= 24) info.setImportantForAccessibility(true);
        String testId = text(node.testId());
        if (!testId.isEmpty()) info.setViewIdResourceName(packageName + ":id/" + testId);
        info.setEnabled(node.enabled());
        info.setFocusable(node.focusable());
        info.setClickable(node.clickable());
        info.setFocused(node.focused());
        Boolean checked = node.checked(), pressed = node.pressed(), selectedState = node.selected(), expanded = node.expanded();
        if (mixed) { info.setCheckable(true); info.setChecked(false); }
        else if (checked != null) { info.setCheckable(true); info.setChecked(checked); }
        // A toggle button reads as checkable, the closest Android state to aria-pressed.
        else if (pressed != null) { info.setCheckable(true); info.setChecked(pressed); }
        if (selectedState != null) info.setSelected(selectedState);
        // Expanding is a click on the disclosure control; TalkBack announces the state from the action.
        if (expanded != null && node.clickable())
            info.addAction(expanded ? AccessibilityNodeInfo.ACTION_COLLAPSE : AccessibilityNodeInfo.ACTION_EXPAND);
        info.setScrollable(node.scrollable() || node.scroll() != null);
        GpuFrame.SemanticRange range = node.range();
        if (range != null) info.setRangeInfo(AccessibilityNodeInfo.RangeInfo.obtain(AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_FLOAT,
            (float)range.min(), (float)range.max(), (float)range.value()));
        GpuFrame.TextField field = node.textField();
        if (field != null) {
            info.setText(text(field.text()));
            info.setEditable(!Boolean.TRUE.equals(node.readOnly()));
            info.setPassword(field.secure());
            info.setMultiLine(field.multiline());
            long[] selection = field.selection();
            info.setTextSelection(selection == null || selection.length < 2 ? -1 : (int)selection[0],
                selection == null || selection.length < 2 ? -1 : (int)selection[1]);
            if (Build.VERSION.SDK_INT >= 26) { info.setHintText(text(field.hint())); info.setShowingHintText(false); }
        }
        long[] selected = node.textSelection();
        if (field == null && selected != null && selected.length >= 2) info.setTextSelection((int)selected[0], (int)selected[1]);
        long[] position = node.position();
        if (position != null && position.length < 2) position = null;
        if (position != null && GpuSemantics.ROLE_RADIO_GROUP.equals(role)) {
            info.setCollectionInfo(AccessibilityNodeInfo.CollectionInfo.obtain((int)position[1], 1, false,
                AccessibilityNodeInfo.CollectionInfo.SELECTION_MODE_SINGLE));
        } else if (position != null && GpuSemantics.ROLE_RADIO_BUTTON.equals(role)) {
            info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain((int)position[0], 1, 0, 1, false, Boolean.TRUE.equals(checked)));
        } else if (position != null && GpuSemantics.ROLE_LIST.equals(role)) {
            info.setCollectionInfo(AccessibilityNodeInfo.CollectionInfo.obtain((int)position[1], 1, false));
        } else if (position != null && GpuSemantics.ROLE_LIST_ITEM.equals(role)) {
            info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain((int)position[0], 1, 0, 1, false));
        } else if (position != null && GpuSemantics.ROLE_TAB_LIST.equals(role)) {
            // Tabs run across: one row, a column each.
            info.setCollectionInfo(AccessibilityNodeInfo.CollectionInfo.obtain(1, (int)position[1], false,
                AccessibilityNodeInfo.CollectionInfo.SELECTION_MODE_SINGLE));
        } else if (position != null && GpuSemantics.ROLE_TAB.equals(role)) {
            info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain(0, 1, (int)position[0], 1, false,
                Boolean.TRUE.equals(selectedState)));
        } else if (position != null && (GpuSemantics.ROLE_LIST_BOX.equals(role) || GpuSemantics.ROLE_MENU.equals(role)
                || GpuSemantics.ROLE_TREE.equals(role))) {
            info.setCollectionInfo(AccessibilityNodeInfo.CollectionInfo.obtain((int)position[1], 1, false));
        } else if (position != null && (GpuSemantics.ROLE_OPTION.equals(role) || GpuSemantics.ROLE_MENU_ITEM.equals(role)
                || GpuSemantics.ROLE_MENU_ITEM_CHECK_BOX.equals(role) || GpuSemantics.ROLE_MENU_ITEM_RADIO.equals(role)
                || GpuSemantics.ROLE_TREE_ITEM.equals(role))) {
            info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain((int)position[0], 1, 0, 1, false,
                Boolean.TRUE.equals(selectedState)));
        }
        // A table header is a heading TalkBack can jump to, and a heading cell of its grid.
        if (GpuSemantics.ROLE_COLUMN_HEADER.equals(role) || GpuSemantics.ROLE_ROW_HEADER.equals(role)) {
            int index = position == null ? 0 : (int) position[0];
            boolean column = GpuSemantics.ROLE_COLUMN_HEADER.equals(role);
            info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain(column ? 0 : index, 1,
                column ? index : 0, 1, true));
            if (Build.VERSION.SDK_INT >= 28) info.setHeading(true);
        }
        if (GpuSemantics.ROLE_HEADING.equals(role)) {
            if (Build.VERSION.SDK_INT >= 28) info.setHeading(true);
            else info.setCollectionItemInfo(AccessibilityNodeInfo.CollectionItemInfo.obtain(0, 1, 0, 1, true));
        }
        if (GpuSemantics.ROLE_DIALOG.equals(role) || GpuSemantics.ROLE_ALERT_DIALOG.equals(role)) {
            if (Build.VERSION.SDK_INT >= 28 && !name.isEmpty()) info.setPaneTitle(name);
        }
        // `aria-controls`: the field labels the list it drives, so TalkBack names that list after it.
        long[] controls = node.controls();
        if (controls != null && controls.length > 0) info.setLabelFor(host, (int) controls[0]);
        // An invalid field speaks its description as the error; otherwise it is the hint TalkBack reads last.
        String description = text(node.description());
        String autocomplete = text(node.autocomplete());
        String hint = "";
        if (controls != null && controls.length > 0 && ("list".equals(autocomplete) || "both".equals(autocomplete)))
            hint = host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_suggestions);
        if (Boolean.TRUE.equals(node.invalid())) {
            info.setContentInvalid(true);
            if (!description.isEmpty()) info.setError(description);
        } else if (!description.isEmpty()) {
            hint = hint.isEmpty() ? description : description + ", " + hint;
        }
        if (!hint.isEmpty() && Build.VERSION.SDK_INT >= 28) info.setTooltipText(hint);
        String live = node.liveRegion();
        if (GpuSemantics.LIVE_POLITE.equals(live)) info.setLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        else if (GpuSemantics.LIVE_ASSERTIVE.equals(live)) info.setLiveRegion(View.ACCESSIBILITY_LIVE_REGION_ASSERTIVE);
        GpuFrame.SemanticAction[] actions = node.actions();
        for (int i = 0; actions != null && i < actions.length; i++) {
            GpuFrame.SemanticAction action = actions[i];
            switch (text(action.kind())) {
                case GpuFrame.SEMANTIC_ACTION_CLICK: info.addAction(AccessibilityNodeInfo.ACTION_CLICK); break;
                case GpuFrame.SEMANTIC_ACTION_SCROLL_FORWARD: info.addAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD); break;
                case GpuFrame.SEMANTIC_ACTION_SCROLL_BACKWARD: info.addAction(AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD); break;
                case GpuFrame.SEMANTIC_ACTION_SET_TEXT: info.addAction(AccessibilityNodeInfo.ACTION_SET_TEXT); break;
                case GpuFrame.SEMANTIC_ACTION_SET_SELECTION: info.addAction(AccessibilityNodeInfo.ACTION_SET_SELECTION); break;
                case GpuFrame.SEMANTIC_ACTION_COPY: info.addAction(AccessibilityNodeInfo.ACTION_COPY); break;
                case GpuFrame.SEMANTIC_ACTION_CUT: info.addAction(AccessibilityNodeInfo.ACTION_CUT); break;
                case GpuFrame.SEMANTIC_ACTION_PASTE: info.addAction(AccessibilityNodeInfo.ACTION_PASTE); break;
                case GpuFrame.SEMANTIC_ACTION_SET_PROGRESS:
                    if (Build.VERSION.SDK_INT >= 24) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_PROGRESS);
                    break;
                case GpuFrame.SEMANTIC_ACTION_CUSTOM: {
                    Long index = action.index();
                    info.addAction(new AccessibilityNodeInfo.AccessibilityAction(CUSTOM_ACTION + (index == null ? 0 : index.intValue()), action.label()));
                    break;
                }
                case GpuFrame.SEMANTIC_ACTION_DISMISS:
                    info.setDismissable(true);
                    info.addAction(AccessibilityNodeInfo.ACTION_DISMISS);
                    break;
                case GpuFrame.SEMANTIC_ACTION_SHOW_ON_SCREEN:
                    if (android.os.Build.VERSION.SDK_INT >= 23) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SHOW_ON_SCREEN);
                    break;
                case "zoom-in":
                    info.addAction(new AccessibilityNodeInfo.AccessibilityAction(ZOOM_IN_ACTION,
                        host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_zoom_in)));
                    break;
                case "zoom-out":
                    info.addAction(new AccessibilityNodeInfo.AccessibilityAction(ZOOM_OUT_ACTION,
                        host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_zoom_out)));
                    break;
                case GpuFrame.SEMANTIC_ACTION_MOVE_BACKWARD:
                    info.addAction(new AccessibilityNodeInfo.AccessibilityAction(MOVE_BACKWARD_ACTION,
                        host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_move_backward)));
                    break;
                case GpuFrame.SEMANTIC_ACTION_MOVE_FORWARD:
                    info.addAction(new AccessibilityNodeInfo.AccessibilityAction(MOVE_FORWARD_ACTION,
                        host.getContext().getString(com.lingxia.lxapp.R.string.lx_gpu_a11y_move_forward)));
                    break;
                default: break;
            }
        }
        info.setAccessibilityFocused(accessibilityFocused);
        info.addAction(accessibilityFocused ? AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS : AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS);
        Rect rect = pixels(node.bounds(), scale), relative = new Rect(rect);
        if (parentJson != null) {
            GpuFrame.SemanticNode parent = new GpuFrame.SemanticNode(parentJson);
            Rect group = pixels(parent.bounds(), scale);
            relative.offset(-group.left, -group.top);
            info.setParent(host, (int) parent.id());
        } else {
            info.setParent(host);
        }
        long[] children = node.children();
        for (int i = 0; children != null && i < children.length; i++) info.addChild(host, (int) children[i]);
        info.setBoundsInParent(relative);
        int[] location = new int[2]; host.getLocationOnScreen(location); rect.offset(location[0], location[1]);
        info.setBoundsInScreen(rect);
    }

    /** Translate an Android action into the shared action opcode, or -1. */
    static int action(int action) {
        if (action == AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS) return FOCUS;
        if (action == AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS) return CLEAR_FOCUS;
        if (action == AccessibilityNodeInfo.ACTION_CLICK || action == AccessibilityNodeInfo.ACTION_EXPAND
            || action == AccessibilityNodeInfo.ACTION_COLLAPSE) return CLICK;
        if (action == android.R.id.accessibilityActionShowOnScreen) return SHOW_ON_SCREEN;
        if (action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD) return SCROLL_FORWARD;
        if (action == AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD) return SCROLL_BACKWARD;
        if (action == SET_PROGRESS) return PROGRESS;
        if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) return SET_TEXT;
        if (action == AccessibilityNodeInfo.ACTION_SET_SELECTION) return SET_SELECTION;
        if (action == AccessibilityNodeInfo.ACTION_COPY) return COPY;
        if (action == AccessibilityNodeInfo.ACTION_CUT) return CUT;
        if (action == AccessibilityNodeInfo.ACTION_PASTE) return PASTE;
        if (action >= CUSTOM_ACTION && action < CUSTOM_ACTION + 8) return CUSTOM;
        if (action == AccessibilityNodeInfo.ACTION_DISMISS) return DISMISS;
        if (action == ZOOM_IN_ACTION) return ZOOM_IN;
        if (action == ZOOM_OUT_ACTION) return ZOOM_OUT;
        if (action == MOVE_BACKWARD_ACTION) return MOVE_BACKWARD;
        if (action == MOVE_FORWARD_ACTION) return MOVE_FORWARD;
        return -1;
    }
}
