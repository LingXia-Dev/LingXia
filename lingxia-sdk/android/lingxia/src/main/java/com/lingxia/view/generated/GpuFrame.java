// Generated from contracts/view/schema.json; do not edit.
package com.lingxia.view.generated;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Typed readers over the frame contract (schema.json `frame`): Every message the core hands a platform adapter.
 * Messages: snapshot = FrameSnapshot, semanticNode = SemanticNode, automationRequest = AutomationRequest, automationElement = AutomationElement, automationQueryAll = AutomationQueryAll, automationTree = AutomationTree, automationFrame = AutomationFrame, automationCall = AutomationCall, automationResult = AutomationResult, inputRequest = InputRequest, inputReply = InputReply, copySelection = CopyReply, semanticRoots = SemanticRoots, textMenu = TextMenu.
 */
public final class GpuFrame {
    private GpuFrame() {}

    /** Largest integer magnitude JSON frame messages carry losslessly across IEEE-754 double and signed 64-bit decoders. */
    public static final long MAX_SAFE_INTEGER = 9007199254740991L;

    public static final String VIDEO_ORIENTATION_LANDSCAPE = "landscape";
    public static final String VIDEO_ORIENTATION_PORTRAIT = "portrait";
    public static final String SCROLL_AXIS_HORIZONTAL = "horizontal";
    public static final String SCROLL_AXIS_VERTICAL = "vertical";
    public static final String KEYBOARD_TEXT = "text";
    public static final String KEYBOARD_NUMBER = "number";
    public static final String KEYBOARD_EMAIL = "email";
    public static final String KEYBOARD_PHONE = "phone";
    public static final String KEYBOARD_SEARCH = "search";
    public static final String KEYBOARD_DECIMAL = "decimal";
    public static final String CAPITALIZE_NONE = "none";
    public static final String CAPITALIZE_SENTENCES = "sentences";
    public static final String CAPITALIZE_WORDS = "words";
    public static final String CAPITALIZE_CHARACTERS = "characters";
    public static final String RETURN_KEY_NEWLINE = "newline";
    public static final String RETURN_KEY_DONE = "done";
    public static final String RETURN_KEY_GO = "go";
    public static final String RETURN_KEY_NEXT = "next";
    public static final String RETURN_KEY_PREVIOUS = "previous";
    public static final String RETURN_KEY_SEARCH = "search";
    public static final String RETURN_KEY_SEND = "send";
    public static final String PICKER_KIND_DATE = "date";
    public static final String PICKER_KIND_TIME = "time";
    public static final String SEMANTIC_ACTION_CLICK = "click";
    public static final String SEMANTIC_ACTION_SCROLL_FORWARD = "scroll-forward";
    public static final String SEMANTIC_ACTION_SCROLL_BACKWARD = "scroll-backward";
    public static final String SEMANTIC_ACTION_SET_TEXT = "set-text";
    public static final String SEMANTIC_ACTION_SET_SELECTION = "set-selection";
    public static final String SEMANTIC_ACTION_SET_PROGRESS = "set-progress";
    public static final String SEMANTIC_ACTION_SHOW_ON_SCREEN = "show-on-screen";
    public static final String SEMANTIC_ACTION_COPY = "copy";
    public static final String SEMANTIC_ACTION_CUT = "cut";
    public static final String SEMANTIC_ACTION_PASTE = "paste";
    public static final String SEMANTIC_ACTION_CUSTOM = "custom";
    public static final String SEMANTIC_ACTION_DISMISS = "dismiss";
    public static final String SEMANTIC_ACTION_ZOOM_IN = "zoom-in";
    public static final String SEMANTIC_ACTION_ZOOM_OUT = "zoom-out";
    public static final String SEMANTIC_ACTION_MOVE_BACKWARD = "move-backward";
    public static final String SEMANTIC_ACTION_MOVE_FORWARD = "move-forward";
    public static final String AUTOMATION_REQUEST_QUERY = "query";
    public static final String AUTOMATION_REQUEST_ACT = "act";
    public static final String AUTOMATION_REQUEST_TREE = "tree";
    public static final String AUTOMATION_REQUEST_FRAME = "frame";
    public static final String AUTOMATION_REQUEST_HUD = "hud";
    public static final String AUTOMATION_REQUEST_ACTION = "action";
    public static final String AUTOMATION_REQUEST_DATA = "data";
    public static final String AUTOMATION_REQUEST_RESULT = "result";
    public static final String INPUT_REQUEST_DRAG_HIT_TEST = "dragHitTest";
    public static final String INPUT_REQUEST_HIT_TEST = "hitTest";
    public static final String INPUT_REQUEST_FOCUS = "focus";
    public static final String INPUT_REQUEST_QUERY = "query";
    public static final String INPUT_REQUEST_BLUR = "blur";
    public static final String INPUT_REQUEST_EDIT = "edit";
    public static final String INPUT_REQUEST_PASTE = "paste";
    public static final String INPUT_EDIT_SELECTION = "selection";
    public static final String INPUT_EDIT_COMPOSITION = "composition";
    public static final String INPUT_EDIT_REPLACE = "replace";
    public static final String INPUT_EDIT_MOVE = "move";
    public static final String INPUT_EDIT_SELECT_ALL = "selectAll";
    public static final String INPUT_EDIT_FINISH_COMPOSITION = "finishComposition";
    public static final String INPUT_EDIT_RETURN_KEY = "returnKey";
    public static final String INPUT_EDIT_UNDO = "undo";
    public static final String INPUT_EDIT_REDO = "redo";
    public static final String INPUT_EDIT_COPY = "copy";
    public static final String INPUT_EDIT_CUT = "cut";
    public static final String INPUT_EDIT_DELETE_SURROUNDING = "deleteSurrounding";
    public static final String AUTOMATION_ACTION_CLICK = "click";
    public static final String AUTOMATION_ACTION_FILL = "fill";
    public static final String AUTOMATION_ACTION_TYPE = "type";
    public static final String AUTOMATION_ACTION_SCROLL = "scroll";
    public static final String AUTOMATION_ACTION_PRESS = "press";
    public static final String AUTOMATION_ACTION_SELECT = "select";
    public static final String AUTOMATION_ACTION_DBLCLICK = "dblclick";
    public static final String AUTOMATION_ACTION_ACTION = "action";
    public static final String TEXT_MENU_TARGET_TEXT = "text";
    public static final String TEXT_MENU_TARGET_EDITOR = "editor";
    public static final String MENU_ACTION_CUT = "cut";
    public static final String MENU_ACTION_COPY = "copy";
    public static final String MENU_ACTION_PASTE = "paste";
    public static final String MENU_ACTION_SELECT_ALL = "selectAll";
    public static final String MENU_ACTION_UNDO = "undo";
    public static final String MENU_ACTION_REDO = "redo";
    public static final String GLASS_TIER_SOLID = "solid";
    public static final String GLASS_TIER_GLASS = "glass";
    public static final String GLASS_SOLID_BY_CPU = "cpu";
    public static final String GLASS_SOLID_BY_ACCESSIBILITY = "accessibility";
    public static final String GLASS_SOLID_BY_THEME = "theme";
    public static final String GLASS_SOLID_BY_TEST = "test";
    public static final String GLASS_SOLID_BY_DEVICE = "device";
    public static final String GLASS_SOLID_BY_SIZE = "size";

    public static final class FrameSnapshot {
        public final JSONObject json;
        public FrameSnapshot(JSONObject json) { this.json = json; }
        /** `generation`: u64 */
        public long generation() { return GpuFrame.readLong(json, "generation", true, true); }
        /** `nodes`: Node[] */
        public Node[] nodes() { return (Node[]) GpuFrame.array(GpuFrame.readArray(json, "nodes", true), 1, "Node", false); }
        /** `images`: ImageSource[] */
        public ImageSource[] images() { return (ImageSource[]) GpuFrame.array(GpuFrame.readArray(json, "images", true), 1, "ImageSource", false); }
        /** `metrics`: FrameMetrics */
        public FrameMetrics metrics() { JSONObject o = GpuFrame.readObject(json, "metrics", true); return o == null ? null : new FrameMetrics(o); }
        /** `feedback`: FeedbackStyle */
        public FeedbackStyle feedback() { JSONObject o = GpuFrame.readObject(json, "feedback", true); return o == null ? null : new FeedbackStyle(o); }
    }

    public static final class ImageSource {
        public final JSONObject json;
        public ImageSource(JSONObject json) { this.json = json; }
        /** `source`: string */
        public String source() { return GpuFrame.readString(json, "source", true); }
        /** `retryKey`: string */
        public String retryKey() { return GpuFrame.readString(json, "retryKey", true); }
    }

    public static final class FrameMetrics {
        public final JSONObject json;
        public FrameMetrics(JSONObject json) { this.json = json; }
        /** `generation`: u64 */
        public long generation() { return GpuFrame.readLong(json, "generation", true, true); }
        /** `totalUs`: u64 */
        public long totalUs() { return GpuFrame.readLong(json, "totalUs", true, true); }
        /** `viewUs`: u64 */
        public long viewUs() { return GpuFrame.readLong(json, "viewUs", true, true); }
        /** `viewEvalUs`: u64 */
        public long viewEvalUs() { return GpuFrame.readLong(json, "viewEvalUs", true, true); }
        /** `viewTransferUs`: u64 */
        public long viewTransferUs() { return GpuFrame.readLong(json, "viewTransferUs", true, true); }
        /** `viewDecodeUs`: u64 */
        public long viewDecodeUs() { return GpuFrame.readLong(json, "viewDecodeUs", true, true); }
        /** `wireValues`: usize */
        public long wireValues() { return GpuFrame.readLong(json, "wireValues", true, true); }
        /** `layoutUs`: u64 */
        public long layoutUs() { return GpuFrame.readLong(json, "layoutUs", true, true); }
        /** `textUs`: u64 */
        public long textUs() { return GpuFrame.readLong(json, "textUs", true, true); }
        /** `composeUs`: u64 */
        public long composeUs() { return GpuFrame.readLong(json, "composeUs", true, true); }
        /** `buildUs`: u64 */
        public long buildUs() { return GpuFrame.readLong(json, "buildUs", true, true); }
        /** `viewPasses`: u32 */
        public long viewPasses() { return GpuFrame.readLong(json, "viewPasses", true, true); }
        /** `layoutPasses`: u32 */
        public long layoutPasses() { return GpuFrame.readLong(json, "layoutPasses", true, true); }
        /** `nodes`: usize */
        public long nodes() { return GpuFrame.readLong(json, "nodes", true, true); }
        /** `paints`: usize */
        public long paints() { return GpuFrame.readLong(json, "paints", true, true); }
        /** `animationFrames`: usize */
        public long animationFrames() { return GpuFrame.readLong(json, "animationFrames", true, true); }
        /** `frameCallbacks`: usize */
        public long frameCallbacks() { return GpuFrame.readLong(json, "frameCallbacks", true, true); }
        /** `ghosts`: usize? */
        public Long ghosts() { return GpuFrame.readLong(json, "ghosts", false, true); }
        /** `layoutMotions`: usize? */
        public Long layoutMotions() { return GpuFrame.readLong(json, "layoutMotions", false, true); }
        /** `cost`: FrameCost */
        public FrameCost cost() { JSONObject o = GpuFrame.readObject(json, "cost", true); return o == null ? null : new FrameCost(o); }
        /** `imageCacheBytes`: u64? */
        public Long imageCacheBytes() { return GpuFrame.readLong(json, "imageCacheBytes", false, true); }
        /** `imageBitmapBytes`: u64? */
        public Long imageBitmapBytes() { return GpuFrame.readLong(json, "imageBitmapBytes", false, true); }
        /** `presenterSingleTarget`: bool? */
        public Boolean presenterSingleTarget() { return GpuFrame.readBoolean(json, "presenterSingleTarget", false); }
        /** `activations`: u64? */
        public Long activations() { return GpuFrame.readLong(json, "activations", false, true); }
        /** `droppedActivations`: u64? */
        public Long droppedActivations() { return GpuFrame.readLong(json, "droppedActivations", false, true); }
        /** `composite`: CompositeStats? */
        public CompositeStats composite() { JSONObject o = GpuFrame.readObject(json, "composite", false); return o == null ? null : new CompositeStats(o); }
        /** `backdropCache`: BackdropCacheStats? */
        public BackdropCacheStats backdropCache() { JSONObject o = GpuFrame.readObject(json, "backdropCache", false); return o == null ? null : new BackdropCacheStats(o); }
        /** `viewPhases`: ViewPhases? */
        public ViewPhases viewPhases() { JSONObject o = GpuFrame.readObject(json, "viewPhases", false); return o == null ? null : new ViewPhases(o); }
        /** `videoOrientation`: VideoOrientation? */
        public String videoOrientation() { return GpuFrame.readString(json, "videoOrientation", false); }
        /** `videoFullscreen`: bool? */
        public Boolean videoFullscreen() { return GpuFrame.readBoolean(json, "videoFullscreen", false); }
        /** `topLayerOpen`: bool? */
        public Boolean topLayerOpen() { return GpuFrame.readBoolean(json, "topLayerOpen", false); }
        /** `chromeSnapshot`: u64? */
        public Long chromeSnapshot() { return GpuFrame.readLong(json, "chromeSnapshot", false, true); }
        /** `renderer`: string? */
        public String renderer() { return GpuFrame.readString(json, "renderer", false); }
        /** `renderThread`: bool? */
        public Boolean renderThread() { return GpuFrame.readBoolean(json, "renderThread", false); }
        /** `backend`: string? */
        public String backend() { return GpuFrame.readString(json, "backend", false); }
    }

    public static final class ViewPhases {
        public final JSONObject json;
        public ViewPhases(JSONObject json) { this.json = json; }
        /** `render`: u64 */
        public long render() { return GpuFrame.readLong(json, "render", true, true); }
        /** `resolve`: u64 */
        public long resolve() { return GpuFrame.readLong(json, "resolve", true, true); }
        /** `recall`: u64 */
        public long recall() { return GpuFrame.readLong(json, "recall", true, true); }
        /** `rows`: u64 */
        public long rows() { return GpuFrame.readLong(json, "rows", true, true); }
        /** `encode`: u64 */
        public long encode() { return GpuFrame.readLong(json, "encode", true, true); }
        /** `windows`: u64 */
        public long windows() { return GpuFrame.readLong(json, "windows", true, true); }
        /** `commit`: u64 */
        public long commit() { return GpuFrame.readLong(json, "commit", true, true); }
        /** `h`: u64 */
        public long h() { return GpuFrame.readLong(json, "h", true, true); }
    }

    public static final class FrameCost {
        public final JSONObject json;
        public FrameCost(JSONObject json) { this.json = json; }
        /** `nodes`: usize */
        public long nodes() { return GpuFrame.readLong(json, "nodes", true, true); }
        /** `paints`: usize */
        public long paints() { return GpuFrame.readLong(json, "paints", true, true); }
        /** `glyphs`: usize */
        public long glyphs() { return GpuFrame.readLong(json, "glyphs", true, true); }
        /** `vectorElements`: usize */
        public long vectorElements() { return GpuFrame.readLong(json, "vectorElements", true, true); }
        /** `layers`: usize */
        public long layers() { return GpuFrame.readLong(json, "layers", true, true); }
        /** `backdrops`: usize */
        public long backdrops() { return GpuFrame.readLong(json, "backdrops", true, true); }
        /** `shadows`: usize */
        public long shadows() { return GpuFrame.readLong(json, "shadows", true, true); }
        /** `images`: usize */
        public long images() { return GpuFrame.readLong(json, "images", true, true); }
        /** `imagePixels`: u64 */
        public long imagePixels() { return GpuFrame.readLong(json, "imagePixels", true, true); }
        /** `outlineGlyphs`: usize */
        public long outlineGlyphs() { return GpuFrame.readLong(json, "outlineGlyphs", true, true); }
    }

    public static final class FeedbackStyle {
        public final JSONObject json;
        public FeedbackStyle(JSONObject json) { this.json = json; }
        /** `pressOverlay`: u32 */
        public long pressOverlay() { return GpuFrame.readLong(json, "pressOverlay", true, true); }
        /** `focusRing`: u32 */
        public long focusRing() { return GpuFrame.readLong(json, "focusRing", true, true); }
        /** `focusRingWidth`: f32 */
        public float focusRingWidth() { return GpuFrame.readDouble(json, "focusRingWidth", true).floatValue(); }
        /** `selectionHandle`: u32 */
        public long selectionHandle() { return GpuFrame.readLong(json, "selectionHandle", true, true); }
        /** `noticeBackground`: u32 */
        public long noticeBackground() { return GpuFrame.readLong(json, "noticeBackground", true, true); }
        /** `noticeText`: u32 */
        public long noticeText() { return GpuFrame.readLong(json, "noticeText", true, true); }
    }

    public static final class Node {
        public final JSONObject json;
        public Node(JSONObject json) { this.json = json; }
        /** `identity`: string */
        public String identity() { return GpuFrame.readString(json, "identity", true); }
        /** `tag`: string */
        public String tag() { return GpuFrame.readString(json, "tag", true); }
        /** `testId`: string */
        public String testId() { return GpuFrame.readString(json, "testId", true); }
        /** `text`: string */
        public String text() { return GpuFrame.readString(json, "text", true); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "bounds", true), 1, "float", false); }
        /** `visibleBounds`: f32[4] */
        public float[] visibleBounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "visibleBounds", true), 1, "float", false); }
        /** `selectable`: string? */
        public String selectable() { return GpuFrame.readString(json, "selectable", false); }
        /** `textSelection`: InputGeometry? */
        public InputGeometry textSelection() { JSONObject o = GpuFrame.readObject(json, "textSelection", false); return o == null ? null : new InputGeometry(o); }
        /** `selectionRange`: u32[2]? */
        public long[] selectionRange() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "selectionRange", false), 1, "long", true); }
        /** `hitRects`: f32[4][]? */
        public float[][] hitRects() { return (float[][]) GpuFrame.array(GpuFrame.readArray(json, "hitRects", false), 2, "float", false); }
        /** `clips`: Clip[]? */
        public Clip[] clips() { return (Clip[]) GpuFrame.array(GpuFrame.readArray(json, "clips", false), 1, "Clip", false); }
        /** `scroll`: Scroll? */
        public Scroll scroll() { JSONObject o = GpuFrame.readObject(json, "scroll", false); return o == null ? null : new Scroll(o); }
        /** `onClick`: u64? */
        public Long onClick() { return GpuFrame.readLong(json, "onClick", false, true); }
        /** `checked`: bool? */
        public Boolean checked() { return GpuFrame.readBoolean(json, "checked", false); }
        /** `mixed`: bool? */
        public Boolean mixed() { return GpuFrame.readBoolean(json, "mixed", false); }
        /** `range`: Slider? */
        public Slider range() { JSONObject o = GpuFrame.readObject(json, "range", false); return o == null ? null : new Slider(o); }
        /** `scrollParent`: string? */
        public String scrollParent() { return GpuFrame.readString(json, "scrollParent", false); }
        /** `accessibilityLabel`: string? */
        public String accessibilityLabel() { return GpuFrame.readString(json, "accessibilityLabel", false); }
        /** `accessibilityHidden`: bool? */
        public Boolean accessibilityHidden() { return GpuFrame.readBoolean(json, "accessibilityHidden", false); }
        /** `role`: string? */
        public String role() { return GpuFrame.readString(json, "role", false); }
        /** `headingLevel`: u8? */
        public Long headingLevel() { return GpuFrame.readLong(json, "headingLevel", false, true); }
        /** `ariaLevel`: u8? */
        public Long ariaLevel() { return GpuFrame.readLong(json, "ariaLevel", false, true); }
        /** `ariaCurrent`: string? */
        public String ariaCurrent() { return GpuFrame.readString(json, "ariaCurrent", false); }
        /** `liveRegion`: string? */
        public String liveRegion() { return GpuFrame.readString(json, "liveRegion", false); }
        /** `select`: Select? */
        public Select select() { JSONObject o = GpuFrame.readObject(json, "select", false); return o == null ? null : new Select(o); }
        /** `buttonContent`: string? */
        public String buttonContent() { return GpuFrame.readString(json, "buttonContent", false); }
        /** `radii`: f32[2][4]? */
        public float[][] radii() { return (float[][]) GpuFrame.array(GpuFrame.readArray(json, "radii", false), 2, "float", false); }
        /** `radius`: f32 */
        public float radius() { return GpuFrame.readDouble(json, "radius", true).floatValue(); }
        /** `contentClip`: Clip? */
        public Clip contentClip() { JSONObject o = GpuFrame.readObject(json, "contentClip", false); return o == null ? null : new Clip(o); }
        /** `controlBounds`: f32[4]? */
        public float[] controlBounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "controlBounds", false), 1, "float", false); }
        /** `input`: Input? */
        public Input input() { JSONObject o = GpuFrame.readObject(json, "input", false); return o == null ? null : new Input(o); }
        /** `clipsChildren`: bool? */
        public Boolean clipsChildren() { return GpuFrame.readBoolean(json, "clipsChildren", false); }
        /** `pressedStyle`: bool? */
        public Boolean pressedStyle() { return GpuFrame.readBoolean(json, "pressedStyle", false); }
        /** `focusStyle`: bool? */
        public Boolean focusStyle() { return GpuFrame.readBoolean(json, "focusStyle", false); }
        /** `order`: u32 */
        public long order() { return GpuFrame.readLong(json, "order", true, true); }
    }

    public static final class Clip {
        public final JSONObject json;
        public Clip(JSONObject json) { this.json = json; }
        /** `radii`: f32[2][4]? */
        public float[][] radii() { return (float[][]) GpuFrame.array(GpuFrame.readArray(json, "radii", false), 2, "float", false); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "bounds", true), 1, "float", false); }
        /** `radius`: f32 */
        public float radius() { return GpuFrame.readDouble(json, "radius", true).floatValue(); }
        /** `transform`: f64[6]? */
        public double[] transform() { return (double[]) GpuFrame.array(GpuFrame.readArray(json, "transform", false), 1, "double", false); }
    }

    public static final class Scroll {
        public final JSONObject json;
        public Scroll(JSONObject json) { this.json = json; }
        /** `rtl`: bool? */
        public Boolean rtl() { return GpuFrame.readBoolean(json, "rtl", false); }
        /** `contain`: bool? */
        public Boolean contain() { return GpuFrame.readBoolean(json, "contain", false); }
        /** `axis`: ScrollAxis */
        public String axis() { return GpuFrame.readString(json, "axis", true); }
        /** `id`: string */
        public String id() { return GpuFrame.readString(json, "id", true); }
        /** `parent`: string? */
        public String parent() { return GpuFrame.readString(json, "parent", false); }
        /** `offset`: f32 */
        public float offset() { return GpuFrame.readDouble(json, "offset", true).floatValue(); }
        /** `maxOffset`: f32 */
        public float maxOffset() { return GpuFrame.readDouble(json, "maxOffset", true).floatValue(); }
    }

    public static final class InputGeometry {
        public final JSONObject json;
        public InputGeometry(JSONObject json) { this.json = json; }
        /** `anchor`: f32[4] */
        public float[] anchor() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "anchor", true), 1, "float", false); }
        /** `caret`: f32[4] */
        public float[] caret() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "caret", true), 1, "float", false); }
        /** `contentBounds`: f32[4] */
        public float[] contentBounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "contentBounds", true), 1, "float", false); }
        /** `selection`: f32[4][] */
        public float[][] selection() { return (float[][]) GpuFrame.array(GpuFrame.readArray(json, "selection", true), 2, "float", false); }
        /** `composition`: f32[4][] */
        public float[][] composition() { return (float[][]) GpuFrame.array(GpuFrame.readArray(json, "composition", true), 2, "float", false); }
    }

    public static final class Slider {
        public final JSONObject json;
        public Slider(JSONObject json) { this.json = json; }
        /** `min`: f64 */
        public double min() { return GpuFrame.readDouble(json, "min", true); }
        /** `max`: f64 */
        public double max() { return GpuFrame.readDouble(json, "max", true); }
        /** `step`: f64 */
        public double step() { return GpuFrame.readDouble(json, "step", true); }
        /** `value`: f64 */
        public double value() { return GpuFrame.readDouble(json, "value", true); }
        /** `inset`: f32[2] */
        public float[] inset() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "inset", true), 1, "float", false); }
        /** `enabled`: bool */
        public boolean enabled() { return GpuFrame.readBoolean(json, "enabled", true); }
        /** `onChange`: u64? */
        public Long onChange() { return GpuFrame.readLong(json, "onChange", false, true); }
        /** `secondary`: f64? */
        public Double secondary() { return GpuFrame.readDouble(json, "secondary", false); }
        /** `text`: string? */
        public String text() { return GpuFrame.readString(json, "text", false); }
    }

    public static final class Select {
        public final JSONObject json;
        public Select(JSONObject json) { this.json = json; }
        /** `options`: SelectOption[] */
        public SelectOption[] options() { return (SelectOption[]) GpuFrame.array(GpuFrame.readArray(json, "options", true), 1, "SelectOption", false); }
        /** `selected`: usize? */
        public Long selected() { return GpuFrame.readLong(json, "selected", false, true); }
        /** `onSelect`: u64? */
        public Long onSelect() { return GpuFrame.readLong(json, "onSelect", false, true); }
    }

    public static final class SelectOption {
        public final JSONObject json;
        public SelectOption(JSONObject json) { this.json = json; }
        /** `value`: string */
        public String value() { return GpuFrame.readString(json, "value", true); }
        /** `label`: string */
        public String label() { return GpuFrame.readString(json, "label", true); }
        /** `enabled`: bool */
        public boolean enabled() { return GpuFrame.readBoolean(json, "enabled", true); }
        /** `group`: string? */
        public String group() { return GpuFrame.readString(json, "group", false); }
    }

    public static final class Input {
        public final JSONObject json;
        public Input(JSONObject json) { this.json = json; }
        /** `value`: string */
        public String value() { return GpuFrame.readString(json, "value", true); }
        /** `placeholder`: string */
        public String placeholder() { return GpuFrame.readString(json, "placeholder", true); }
        /** `secure`: bool */
        public boolean secure() { return GpuFrame.readBoolean(json, "secure", true); }
        /** `keyboard`: string */
        public String keyboard() { return GpuFrame.readString(json, "keyboard", true); }
        /** `autoFocus`: bool */
        public boolean autoFocus() { return GpuFrame.readBoolean(json, "autoFocus", true); }
        /** `submitOnEnter`: bool */
        public boolean submitOnEnter() { return GpuFrame.readBoolean(json, "submitOnEnter", true); }
        /** `enabled`: bool */
        public boolean enabled() { return GpuFrame.readBoolean(json, "enabled", true); }
        /** `onInput`: u64? */
        public Long onInput() { return GpuFrame.readLong(json, "onInput", false, true); }
        /** `onSubmit`: u64? */
        public Long onSubmit() { return GpuFrame.readLong(json, "onSubmit", false, true); }
        /** `onPaste`: u64? */
        public Long onPaste() { return GpuFrame.readLong(json, "onPaste", false, true); }
        /** `maxLength`: u32? */
        public Long maxLength() { return GpuFrame.readLong(json, "maxLength", false, true); }
        /** `autoComplete`: string? */
        public String autoComplete() { return GpuFrame.readString(json, "autoComplete", false); }
        /** `enterKeyHint`: string? */
        public String enterKeyHint() { return GpuFrame.readString(json, "enterKeyHint", false); }
        /** `autoCapitalize`: string? */
        public String autoCapitalize() { return GpuFrame.readString(json, "autoCapitalize", false); }
        /** `spellCheck`: bool? */
        public Boolean spellCheck() { return GpuFrame.readBoolean(json, "spellCheck", false); }
        /** `min`: any? */
        public Object min() { return GpuFrame.readAny(json, "min", false); }
        /** `max`: any? */
        public Object max() { return GpuFrame.readAny(json, "max", false); }
        /** `step`: f64? */
        public Double step() { return GpuFrame.readDouble(json, "step", false); }
        /** `readOnly`: bool? */
        public Boolean readOnly() { return GpuFrame.readBoolean(json, "readOnly", false); }
        /** `picker`: string? */
        public String picker() { return GpuFrame.readString(json, "picker", false); }
        /** `edit`: Edit? */
        public Edit edit() { JSONObject o = GpuFrame.readObject(json, "edit", false); return o == null ? null : new Edit(o); }
        /** `editToken`: u64? */
        public Long editToken() { return GpuFrame.readLong(json, "editToken", false, true); }
        /** `geometry`: InputGeometry? */
        public InputGeometry geometry() { JSONObject o = GpuFrame.readObject(json, "geometry", false); return o == null ? null : new InputGeometry(o); }
        /** `scrollOffset`: f32[2] */
        public float[] scrollOffset() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "scrollOffset", true), 1, "float", false); }
        /** `ime`: Ime */
        public Ime ime() { JSONObject o = GpuFrame.readObject(json, "ime", true); return o == null ? null : new Ime(o); }
        /** `raiseKeyboard`: bool */
        public boolean raiseKeyboard() { return GpuFrame.readBoolean(json, "raiseKeyboard", true); }
    }

    public static final class Edit {
        public final JSONObject json;
        public Edit(JSONObject json) { this.json = json; }
        /** `text`: string */
        public String text() { return GpuFrame.readString(json, "text", true); }
        /** `selection`: u32[2] */
        public long[] selection() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "selection", true), 1, "long", true); }
        /** `composition`: u32[2]? */
        public long[] composition() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "composition", false), 1, "long", true); }
        /** `focused`: bool */
        public boolean focused() { return GpuFrame.readBoolean(json, "focused", true); }
        /** `canUndo`: bool */
        public boolean canUndo() { return GpuFrame.readBoolean(json, "canUndo", true); }
        /** `canRedo`: bool */
        public boolean canRedo() { return GpuFrame.readBoolean(json, "canRedo", true); }
        /** `canCopy`: bool? */
        public Boolean canCopy() { return GpuFrame.readBoolean(json, "canCopy", false); }
        /** `canCut`: bool? */
        public Boolean canCut() { return GpuFrame.readBoolean(json, "canCut", false); }
    }

    public static final class Ime {
        public final JSONObject json;
        public Ime(JSONObject json) { this.json = json; }
        /** `keyboard`: Keyboard */
        public String keyboard() { return GpuFrame.readString(json, "keyboard", true); }
        /** `secure`: bool */
        public boolean secure() { return GpuFrame.readBoolean(json, "secure", true); }
        /** `multiline`: bool */
        public boolean multiline() { return GpuFrame.readBoolean(json, "multiline", true); }
        /** `capitalize`: Capitalize */
        public String capitalize() { return GpuFrame.readString(json, "capitalize", true); }
        /** `suggestions`: bool */
        public boolean suggestions() { return GpuFrame.readBoolean(json, "suggestions", true); }
        /** `returnKey`: ReturnKey */
        public String returnKey() { return GpuFrame.readString(json, "returnKey", true); }
        /** `returnInsertsNewline`: bool */
        public boolean returnInsertsNewline() { return GpuFrame.readBoolean(json, "returnInsertsNewline", true); }
        /** `hideOnSubmit`: bool */
        public boolean hideOnSubmit() { return GpuFrame.readBoolean(json, "hideOnSubmit", true); }
        /** `picker`: PickerKind? */
        public String picker() { return GpuFrame.readString(json, "picker", false); }
        /** `autoComplete`: string? */
        public String autoComplete() { return GpuFrame.readString(json, "autoComplete", false); }
        /** `maxLength`: u32? */
        public Long maxLength() { return GpuFrame.readLong(json, "maxLength", false, true); }
    }

    public static final class SemanticNode {
        public final JSONObject json;
        public SemanticNode(JSONObject json) { this.json = json; }
        /** `id`: u32 */
        public long id() { return GpuFrame.readLong(json, "id", true, true); }
        /** `index`: usize */
        public long index() { return GpuFrame.readLong(json, "index", true, true); }
        /** `role`: string */
        public String role() { return GpuFrame.readString(json, "role", true); }
        /** `name`: string */
        public String name() { return GpuFrame.readString(json, "name", true); }
        /** `text`: string */
        public String text() { return GpuFrame.readString(json, "text", true); }
        /** `testId`: string */
        public String testId() { return GpuFrame.readString(json, "testId", true); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "bounds", true), 1, "float", false); }
        /** `visible`: bool */
        public boolean visible() { return GpuFrame.readBoolean(json, "visible", true); }
        /** `enabled`: bool */
        public boolean enabled() { return GpuFrame.readBoolean(json, "enabled", true); }
        /** `focusable`: bool */
        public boolean focusable() { return GpuFrame.readBoolean(json, "focusable", true); }
        /** `clickable`: bool */
        public boolean clickable() { return GpuFrame.readBoolean(json, "clickable", true); }
        /** `focused`: bool */
        public boolean focused() { return GpuFrame.readBoolean(json, "focused", true); }
        /** `checked`: bool? */
        public Boolean checked() { return GpuFrame.readBoolean(json, "checked", false); }
        /** `mixed`: bool? */
        public Boolean mixed() { return GpuFrame.readBoolean(json, "mixed", false); }
        /** `scrollable`: bool */
        public boolean scrollable() { return GpuFrame.readBoolean(json, "scrollable", true); }
        /** `range`: SemanticRange? */
        public SemanticRange range() { JSONObject o = GpuFrame.readObject(json, "range", false); return o == null ? null : new SemanticRange(o); }
        /** `textField`: TextField? */
        public TextField textField() { JSONObject o = GpuFrame.readObject(json, "textField", false); return o == null ? null : new TextField(o); }
        /** `parent`: u32? */
        public Long parent() { return GpuFrame.readLong(json, "parent", false, true); }
        /** `children`: u32[] */
        public long[] children() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "children", true), 1, "long", true); }
        /** `position`: usize[2]? */
        public long[] position() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "position", false), 1, "long", true); }
        /** `actions`: SemanticAction[] */
        public SemanticAction[] actions() { return (SemanticAction[]) GpuFrame.array(GpuFrame.readArray(json, "actions", true), 1, "SemanticAction", false); }
        /** `headingLevel`: u8? */
        public Long headingLevel() { return GpuFrame.readLong(json, "headingLevel", false, true); }
        /** `level`: u8? */
        public Long level() { return GpuFrame.readLong(json, "level", false, true); }
        /** `current`: string? */
        public String current() { return GpuFrame.readString(json, "current", false); }
        /** `liveRegion`: string? */
        public String liveRegion() { return GpuFrame.readString(json, "liveRegion", false); }
        /** `textSelection`: u32[2]? */
        public long[] textSelection() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "textSelection", false), 1, "long", true); }
        /** `pressed`: bool? */
        public Boolean pressed() { return GpuFrame.readBoolean(json, "pressed", false); }
        /** `selected`: bool? */
        public Boolean selected() { return GpuFrame.readBoolean(json, "selected", false); }
        /** `expanded`: bool? */
        public Boolean expanded() { return GpuFrame.readBoolean(json, "expanded", false); }
        /** `busy`: bool? */
        public Boolean busy() { return GpuFrame.readBoolean(json, "busy", false); }
        /** `value`: string? */
        public String value() { return GpuFrame.readString(json, "value", false); }
        /** `scroll`: ScrollPosition? */
        public ScrollPosition scroll() { JSONObject o = GpuFrame.readObject(json, "scroll", false); return o == null ? null : new ScrollPosition(o); }
        /** `description`: string? */
        public String description() { return GpuFrame.readString(json, "description", false); }
        /** `invalid`: bool? */
        public Boolean invalid() { return GpuFrame.readBoolean(json, "invalid", false); }
        /** `required`: bool? */
        public Boolean required() { return GpuFrame.readBoolean(json, "required", false); }
        /** `controls`: u32[]? */
        public long[] controls() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "controls", false), 1, "long", true); }
        /** `autocomplete`: string? */
        public String autocomplete() { return GpuFrame.readString(json, "autocomplete", false); }
        /** `sort`: string? */
        public String sort() { return GpuFrame.readString(json, "sort", false); }
        /** `readOnly`: bool? */
        public Boolean readOnly() { return GpuFrame.readBoolean(json, "readOnly", false); }
    }

    public static final class SemanticRange {
        public final JSONObject json;
        public SemanticRange(JSONObject json) { this.json = json; }
        /** `min`: f64 */
        public double min() { return GpuFrame.readDouble(json, "min", true); }
        /** `max`: f64 */
        public double max() { return GpuFrame.readDouble(json, "max", true); }
        /** `value`: f64 */
        public double value() { return GpuFrame.readDouble(json, "value", true); }
    }

    public static final class TextField {
        public final JSONObject json;
        public TextField(JSONObject json) { this.json = json; }
        /** `text`: string */
        public String text() { return GpuFrame.readString(json, "text", true); }
        /** `hint`: string */
        public String hint() { return GpuFrame.readString(json, "hint", true); }
        /** `secure`: bool */
        public boolean secure() { return GpuFrame.readBoolean(json, "secure", true); }
        /** `multiline`: bool */
        public boolean multiline() { return GpuFrame.readBoolean(json, "multiline", true); }
        /** `selection`: u32[2]? */
        public long[] selection() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "selection", false), 1, "long", true); }
    }

    public static final class ScrollPosition {
        public final JSONObject json;
        public ScrollPosition(JSONObject json) { this.json = json; }
        /** `offset`: f32 */
        public float offset() { return GpuFrame.readDouble(json, "offset", true).floatValue(); }
        /** `maxOffset`: f32 */
        public float maxOffset() { return GpuFrame.readDouble(json, "maxOffset", true).floatValue(); }
        /** `horizontal`: bool */
        public boolean horizontal() { return GpuFrame.readBoolean(json, "horizontal", true); }
    }

    public static final class SemanticAction {
        public final JSONObject json;
        public SemanticAction(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return GpuFrame.readString(json, "kind", true); }
        /** `index`: usize? */
        public Long index() { return GpuFrame.readLong(json, "index", false, true); }
        /** `label`: string? */
        public String label() { return GpuFrame.readString(json, "label", false); }
    }

    public static final class AutomationRequest {
        public final JSONObject json;
        public AutomationRequest(JSONObject json) { this.json = json; }
        /** `op`: string */
        public String op() { return GpuFrame.readString(json, "op", true); }
        /** `css`: string? */
        public String css() { return GpuFrame.readString(json, "css", false); }
        /** `index`: usize? */
        public Long index() { return GpuFrame.readLong(json, "index", false, true); }
        /** `all`: bool? */
        public Boolean all() { return GpuFrame.readBoolean(json, "all", false); }
        /** `maxText`: usize? */
        public Long maxText() { return GpuFrame.readLong(json, "maxText", false, true); }
        /** `action`: AutomationAction? */
        public AutomationAction action() { JSONObject o = GpuFrame.readObject(json, "action", false); return o == null ? null : new AutomationAction(o); }
        /** `windowMs`: u64? */
        public Long windowMs() { return GpuFrame.readLong(json, "windowMs", false, true); }
        /** `on`: bool? */
        public Boolean on() { return GpuFrame.readBoolean(json, "on", false); }
        /** `name`: string? */
        public String name() { return GpuFrame.readString(json, "name", false); }
        /** `args`: any? */
        public Object args() { return GpuFrame.readAny(json, "args", false); }
        /** `call`: u64? */
        public Long call() { return GpuFrame.readLong(json, "call", false, true); }
    }

    public static final class InputRequest {
        public final JSONObject json;
        public InputRequest(JSONObject json) { this.json = json; }
        /** `op`: string */
        public String op() { return GpuFrame.readString(json, "op", true); }
        /** `identity`: string? */
        public String identity() { return GpuFrame.readString(json, "identity", false); }
        /** `generation`: u64? */
        public Long generation() { return GpuFrame.readLong(json, "generation", false, true); }
        /** `token`: u64? */
        public Long token() { return GpuFrame.readLong(json, "token", false, true); }
        /** `point`: f32[2]? */
        public float[] point() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "point", false), 1, "float", false); }
        /** `edge`: i64[2]? */
        public long[] edge() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "edge", false), 1, "long", false); }
        /** `word`: bool? */
        public Boolean word() { return GpuFrame.readBoolean(json, "word", false); }
        /** `edits`: InputEdit[]? */
        public InputEdit[] edits() { return (InputEdit[]) GpuFrame.array(GpuFrame.readArray(json, "edits", false), 1, "InputEdit", false); }
        /** `submit`: bool? */
        public Boolean submit() { return GpuFrame.readBoolean(json, "submit", false); }
        /** `text`: string? */
        public String text() { return GpuFrame.readString(json, "text", false); }
        /** `html`: string? */
        public String html() { return GpuFrame.readString(json, "html", false); }
        /** `plain`: bool? */
        public Boolean plain() { return GpuFrame.readBoolean(json, "plain", false); }
        /** `files`: HostFile[]? */
        public HostFile[] files() { return (HostFile[]) GpuFrame.array(GpuFrame.readArray(json, "files", false), 1, "HostFile", false); }
        /** `omitted`: string[]? */
        public String[] omitted() { return (String[]) GpuFrame.array(GpuFrame.readArray(json, "omitted", false), 1, "String", false); }
        /** A `dragHitTest` InputRequest. */
        public static JSONObject dragHitTest(String identity, long generation, long token, float[] point, long[] edge) { GpuFrame.requireSafeLong(generation, "generation", true); GpuFrame.requireSafeLong(token, "token", true); GpuFrame.requireSafeLongArray(edge, "edge", false); return GpuFrame.message("op", "dragHitTest", "identity", identity, "generation", generation, "token", token, "point", point, "edge", edge); }
        /** A `hitTest` InputRequest. */
        public static JSONObject hitTest(String identity, long generation, float[] point, boolean word) { GpuFrame.requireSafeLong(generation, "generation", true); return GpuFrame.message("op", "hitTest", "identity", identity, "generation", generation, "point", point, "word", word); }
        /** A `focus` InputRequest. */
        public static JSONObject focus(String identity, long generation) { GpuFrame.requireSafeLong(generation, "generation", true); return GpuFrame.message("op", "focus", "identity", identity, "generation", generation); }
        /** A `query` InputRequest. */
        public static JSONObject query(String identity, long token) { GpuFrame.requireSafeLong(token, "token", true); return GpuFrame.message("op", "query", "identity", identity, "token", token); }
        /** A `blur` InputRequest. */
        public static JSONObject blur(String identity, long token) { GpuFrame.requireSafeLong(token, "token", true); return GpuFrame.message("op", "blur", "identity", identity, "token", token); }
        /** A `edit` InputRequest. */
        public static JSONObject edit(String identity, long token, JSONObject[] edits, boolean submit) { GpuFrame.requireSafeLong(token, "token", true); return GpuFrame.message("op", "edit", "identity", identity, "token", token, "edits", edits, "submit", submit); }
        /** A `paste` InputRequest. */
        public static JSONObject paste(String identity, long token, String text, String html, boolean plain, JSONObject[] files, String[] omitted) { GpuFrame.requireSafeLong(token, "token", true); return GpuFrame.message("op", "paste", "identity", identity, "token", token, "text", text, "html", html, "plain", plain, "files", files, "omitted", omitted); }
    }

    public static final class HostFile {
        public final JSONObject json;
        public HostFile(JSONObject json) { this.json = json; }
        /** `path`: string */
        public String path() { return GpuFrame.readString(json, "path", true); }
        /** `type`: string */
        public String type() { return GpuFrame.readString(json, "type", true); }
        /** `name`: string? */
        public String name() { return GpuFrame.readString(json, "name", false); }
        /** `size`: u64 */
        public long size() { return GpuFrame.readLong(json, "size", true, true); }
    }

    public static final class FileDrop {
        public final JSONObject json;
        public FileDrop(JSONObject json) { this.json = json; }
        /** `files`: HostFile[] */
        public HostFile[] files() { return (HostFile[]) GpuFrame.array(GpuFrame.readArray(json, "files", true), 1, "HostFile", false); }
        /** `omitted`: string[]? */
        public String[] omitted() { return (String[]) GpuFrame.array(GpuFrame.readArray(json, "omitted", false), 1, "String", false); }
    }

    public static final class InputEdit {
        public final JSONObject json;
        public InputEdit(JSONObject json) { this.json = json; }
        /** `op`: string */
        public String op() { return GpuFrame.readString(json, "op", true); }
        /** `anchor`: u32? */
        public Long anchor() { return GpuFrame.readLong(json, "anchor", false, true); }
        /** `focus`: u32? */
        public Long focus() { return GpuFrame.readLong(json, "focus", false, true); }
        /** `start`: u32? */
        public Long start() { return GpuFrame.readLong(json, "start", false, true); }
        /** `end`: u32? */
        public Long end() { return GpuFrame.readLong(json, "end", false, true); }
        /** `text`: string? */
        public String text() { return GpuFrame.readString(json, "text", false); }
        /** `cursor`: i64? */
        public Long cursor() { return GpuFrame.readLong(json, "cursor", false, false); }
        /** `composing`: bool? */
        public Boolean composing() { return GpuFrame.readBoolean(json, "composing", false); }
        /** `unit`: string? */
        public String unit() { return GpuFrame.readString(json, "unit", false); }
        /** `toward`: string? */
        public String toward() { return GpuFrame.readString(json, "toward", false); }
        /** `act`: string? */
        public String act() { return GpuFrame.readString(json, "act", false); }
        /** `before`: u32? */
        public Long before() { return GpuFrame.readLong(json, "before", false, true); }
        /** `after`: u32? */
        public Long after() { return GpuFrame.readLong(json, "after", false, true); }
        /** `codePoints`: bool? */
        public Boolean codePoints() { return GpuFrame.readBoolean(json, "codePoints", false); }
        /** A `selection` InputEdit. */
        public static JSONObject selection(long anchor, long focus) { GpuFrame.requireSafeLong(anchor, "anchor", true); GpuFrame.requireSafeLong(focus, "focus", true); return GpuFrame.message("op", "selection", "anchor", anchor, "focus", focus); }
        /** A `composition` InputEdit. */
        public static JSONObject composition(long start, long end) { GpuFrame.requireSafeLong(start, "start", true); GpuFrame.requireSafeLong(end, "end", true); return GpuFrame.message("op", "composition", "start", start, "end", end); }
        /** A `replace` InputEdit. */
        public static JSONObject replace(String text, long cursor, boolean composing) { GpuFrame.requireSafeLong(cursor, "cursor", false); return GpuFrame.message("op", "replace", "text", text, "cursor", cursor, "composing", composing); }
        /** A `move` InputEdit. */
        public static JSONObject move(String unit, String toward, String act) { return GpuFrame.message("op", "move", "unit", unit, "toward", toward, "act", act); }
        /** A `selectAll` InputEdit. */
        public static JSONObject selectAll() { return GpuFrame.message("op", "selectAll"); }
        /** A `finishComposition` InputEdit. */
        public static JSONObject finishComposition() { return GpuFrame.message("op", "finishComposition"); }
        /** A `returnKey` InputEdit. */
        public static JSONObject returnKey() { return GpuFrame.message("op", "returnKey"); }
        /** A `undo` InputEdit. */
        public static JSONObject undo() { return GpuFrame.message("op", "undo"); }
        /** A `redo` InputEdit. */
        public static JSONObject redo() { return GpuFrame.message("op", "redo"); }
        /** A `copy` InputEdit. */
        public static JSONObject copy() { return GpuFrame.message("op", "copy"); }
        /** A `cut` InputEdit. */
        public static JSONObject cut() { return GpuFrame.message("op", "cut"); }
        /** A `deleteSurrounding` InputEdit. */
        public static JSONObject deleteSurrounding(long before, long after, boolean codePoints) { GpuFrame.requireSafeLong(before, "before", true); GpuFrame.requireSafeLong(after, "after", true); return GpuFrame.message("op", "deleteSurrounding", "before", before, "after", after, "codePoints", codePoints); }
    }

    public static final class AutomationCall {
        public final JSONObject json;
        public AutomationCall(JSONObject json) { this.json = json; }
        /** `call`: u64 */
        public long call() { return GpuFrame.readLong(json, "call", true, true); }
    }

    public static final class AutomationResult {
        public final JSONObject json;
        public AutomationResult(JSONObject json) { this.json = json; }
        /** `done`: bool */
        public boolean done() { return GpuFrame.readBoolean(json, "done", true); }
        /** `value`: any? */
        public Object value() { return GpuFrame.readAny(json, "value", false); }
    }

    public static final class AutomationAction {
        public final JSONObject json;
        public AutomationAction(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return GpuFrame.readString(json, "kind", true); }
        /** `force`: bool? */
        public Boolean force() { return GpuFrame.readBoolean(json, "force", false); }
        /** `text`: string? */
        public String text() { return GpuFrame.readString(json, "text", false); }
        /** `key`: string? */
        public String key() { return GpuFrame.readString(json, "key", false); }
        /** `value`: string? */
        public String value() { return GpuFrame.readString(json, "value", false); }
        /** `name`: string? */
        public String name() { return GpuFrame.readString(json, "name", false); }
    }

    public static final class AutomationElement {
        public final JSONObject json;
        public AutomationElement(JSONObject json) { this.json = json; }
        /** `exists`: bool */
        public boolean exists() { return GpuFrame.readBoolean(json, "exists", true); }
        /** `renderer`: string */
        public String renderer() { return GpuFrame.readString(json, "renderer", true); }
        /** `ref`: string? */
        public String ref() { return GpuFrame.readString(json, "ref", false); }
        /** `index`: usize */
        public long index() { return GpuFrame.readLong(json, "index", true, true); }
        /** `count`: usize */
        public long count() { return GpuFrame.readLong(json, "count", true, true); }
        /** `tag`: string? */
        public String tag() { return GpuFrame.readString(json, "tag", false); }
        /** `type`: string? */
        public String type() { return GpuFrame.readString(json, "type", false); }
        /** `id`: string? */
        public String id() { return GpuFrame.readString(json, "id", false); }
        /** `name`: string? */
        public String name() { return GpuFrame.readString(json, "name", false); }
        /** `role`: string? */
        public String role() { return GpuFrame.readString(json, "role", false); }
        /** `ariaLabel`: string? */
        public String ariaLabel() { return GpuFrame.readString(json, "ariaLabel", false); }
        /** `description`: string? */
        public String description() { return GpuFrame.readString(json, "description", false); }
        /** `placeholder`: string? */
        public String placeholder() { return GpuFrame.readString(json, "placeholder", false); }
        /** `visible`: bool */
        public boolean visible() { return GpuFrame.readBoolean(json, "visible", true); }
        /** `inViewport`: bool */
        public boolean inViewport() { return GpuFrame.readBoolean(json, "inViewport", true); }
        /** `enabled`: bool */
        public boolean enabled() { return GpuFrame.readBoolean(json, "enabled", true); }
        /** `editable`: bool */
        public boolean editable() { return GpuFrame.readBoolean(json, "editable", true); }
        /** `focused`: bool? */
        public Boolean focused() { return GpuFrame.readBoolean(json, "focused", false); }
        /** `checked`: bool? */
        public Boolean checked() { return GpuFrame.readBoolean(json, "checked", false); }
        /** `pressed`: bool? */
        public Boolean pressed() { return GpuFrame.readBoolean(json, "pressed", false); }
        /** `selected`: bool? */
        public Boolean selected() { return GpuFrame.readBoolean(json, "selected", false); }
        /** `expanded`: bool? */
        public Boolean expanded() { return GpuFrame.readBoolean(json, "expanded", false); }
        /** `busy`: bool? */
        public Boolean busy() { return GpuFrame.readBoolean(json, "busy", false); }
        /** `text`: string? */
        public String text() { return GpuFrame.readString(json, "text", false); }
        /** `textTruncated`: bool? */
        public Boolean textTruncated() { return GpuFrame.readBoolean(json, "textTruncated", false); }
        /** `value`: string? */
        public String value() { return GpuFrame.readString(json, "value", false); }
        /** `valueTruncated`: bool? */
        public Boolean valueTruncated() { return GpuFrame.readBoolean(json, "valueTruncated", false); }
        /** `rect`: AutomationRect? */
        public AutomationRect rect() { JSONObject o = GpuFrame.readObject(json, "rect", false); return o == null ? null : new AutomationRect(o); }
        /** `visibleRect`: AutomationArea? */
        public AutomationArea visibleRect() { JSONObject o = GpuFrame.readObject(json, "visibleRect", false); return o == null ? null : new AutomationArea(o); }
        /** `targetRect`: AutomationArea? */
        public AutomationArea targetRect() { JSONObject o = GpuFrame.readObject(json, "targetRect", false); return o == null ? null : new AutomationArea(o); }
        /** `selection`: u32[2]? */
        public long[] selection() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "selection", false), 1, "long", true); }
        /** `attributes`: any? */
        public Object attributes() { return GpuFrame.readAny(json, "attributes", false); }
        /** `resolvedStyle`: AutomationResolvedStyle? */
        public AutomationResolvedStyle resolvedStyle() { JSONObject o = GpuFrame.readObject(json, "resolvedStyle", false); return o == null ? null : new AutomationResolvedStyle(o); }
        /** `opacity`: f32? */
        public Float opacity() { Double n = GpuFrame.readDouble(json, "opacity", false); return n == null ? null : n.floatValue(); }
        /** `sticky`: AutomationSticky? */
        public AutomationSticky sticky() { JSONObject o = GpuFrame.readObject(json, "sticky", false); return o == null ? null : new AutomationSticky(o); }
    }

    public static final class AutomationSticky {
        public final JSONObject json;
        public AutomationSticky(JSONObject json) { this.json = json; }
        /** `x`: string? */
        public String x() { return GpuFrame.readString(json, "x", false); }
        /** `y`: string? */
        public String y() { return GpuFrame.readString(json, "y", false); }
    }

    public static final class AutomationQueryAll {
        public final JSONObject json;
        public AutomationQueryAll(JSONObject json) { this.json = json; }
        /** `count`: usize */
        public long count() { return GpuFrame.readLong(json, "count", true, true); }
        /** `renderer`: string */
        public String renderer() { return GpuFrame.readString(json, "renderer", true); }
        /** `items`: AutomationElement[] */
        public AutomationElement[] items() { return (AutomationElement[]) GpuFrame.array(GpuFrame.readArray(json, "items", true), 1, "AutomationElement", false); }
    }

    public static final class AutomationFrame {
        public final JSONObject json;
        public AutomationFrame(JSONObject json) { this.json = json; }
        /** `renderer`: string */
        public String renderer() { return GpuFrame.readString(json, "renderer", true); }
        /** `page`: string */
        public String page() { return GpuFrame.readString(json, "page", true); }
        /** `commit`: u64 */
        public long commit() { return GpuFrame.readLong(json, "commit", true, true); }
        /** `firstPresentAt`: u64? */
        public Long firstPresentAt() { return GpuFrame.readLong(json, "firstPresentAt", false, true); }
        /** `firstPresentEpochMs`: u64? */
        public Long firstPresentEpochMs() { return GpuFrame.readLong(json, "firstPresentEpochMs", false, true); }
        /** `lastPresentAt`: u64? */
        public Long lastPresentAt() { return GpuFrame.readLong(json, "lastPresentAt", false, true); }
        /** `lastPresentEpochMs`: u64? */
        public Long lastPresentEpochMs() { return GpuFrame.readLong(json, "lastPresentEpochMs", false, true); }
        /** `frames`: u64 */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
        /** `owed`: bool */
        public boolean owed() { return GpuFrame.readBoolean(json, "owed", true); }
        /** `workerQueueUs`: QueueTimes */
        public QueueTimes workerQueueUs() { JSONObject o = GpuFrame.readObject(json, "workerQueueUs", true); return o == null ? null : new QueueTimes(o); }
        /** `evalMs`: EvalTimes */
        public EvalTimes evalMs() { JSONObject o = GpuFrame.readObject(json, "evalMs", true); return o == null ? null : new EvalTimes(o); }
        /** `imageCacheBytes`: u64 */
        public long imageCacheBytes() { return GpuFrame.readLong(json, "imageCacheBytes", true, true); }
        /** `imageCacheEntries`: usize */
        public long imageCacheEntries() { return GpuFrame.readLong(json, "imageCacheEntries", true, true); }
        /** `imageBitmapBytes`: u64 */
        public long imageBitmapBytes() { return GpuFrame.readLong(json, "imageBitmapBytes", true, true); }
        /** `animationFrames`: usize */
        public long animationFrames() { return GpuFrame.readLong(json, "animationFrames", true, true); }
        /** `frameCallbacks`: usize */
        public long frameCallbacks() { return GpuFrame.readLong(json, "frameCallbacks", true, true); }
        /** `wakeups`: u64 */
        public long wakeups() { return GpuFrame.readLong(json, "wakeups", true, true); }
        /** `reveal`: any. Raw: the reveal watchdog's diagnostics; no adapter reads it. */
        public Object reveal() { return GpuFrame.readAny(json, "reveal", true); }
        /** `hud`: bool */
        public boolean hud() { return GpuFrame.readBoolean(json, "hud", true); }
        /** `nodes`: usize? */
        public Long nodes() { return GpuFrame.readLong(json, "nodes", false, true); }
        /** `pacing`: FramePacing */
        public FramePacing pacing() { JSONObject o = GpuFrame.readObject(json, "pacing", true); return o == null ? null : new FramePacing(o); }
        /** `composite`: CompositeStats? */
        public CompositeStats composite() { JSONObject o = GpuFrame.readObject(json, "composite", false); return o == null ? null : new CompositeStats(o); }
        /** `backdropCache`: BackdropCacheStats? */
        public BackdropCacheStats backdropCache() { JSONObject o = GpuFrame.readObject(json, "backdropCache", false); return o == null ? null : new BackdropCacheStats(o); }
        /** `held`: u64 */
        public long held() { return GpuFrame.readLong(json, "held", true, true); }
        /** `failure`: string? */
        public String failure() { return GpuFrame.readString(json, "failure", false); }
        /** `stalled`: bool */
        public boolean stalled() { return GpuFrame.readBoolean(json, "stalled", true); }
        /** `budget`: FrameBudget */
        public FrameBudget budget() { JSONObject o = GpuFrame.readObject(json, "budget", true); return o == null ? null : new FrameBudget(o); }
        /** `chromeSnapshot`: u64 */
        public long chromeSnapshot() { return GpuFrame.readLong(json, "chromeSnapshot", true, true); }
        /** `passes`: any?. Raw: a list of composite draw records when the frame composites, else per-pass timing pairs in µs; renderer diagnostics no adapter reads. */
        public Object passes() { return GpuFrame.readAny(json, "passes", false); }
        /** `pointer`: string? */
        public String pointer() { return GpuFrame.readString(json, "pointer", false); }
        /** `presentUs`: u64[4]? */
        public long[] presentUs() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "presentUs", false), 1, "long", true); }
        /** `profile`: string */
        public String profile() { return GpuFrame.readString(json, "profile", true); }
        /** `stagesMs`: StageMedians? */
        public StageMedians stagesMs() { JSONObject o = GpuFrame.readObject(json, "stagesMs", false); return o == null ? null : new StageMedians(o); }
        /** `transition`: TransitionMetrics? */
        public TransitionMetrics transition() { JSONObject o = GpuFrame.readObject(json, "transition", false); return o == null ? null : new TransitionMetrics(o); }
        /** `video`: any?. Raw: the GPU video players' diagnostics (first-frame phases, rebinds, quality switches); its shape follows the video renderer, and no adapter reads it. */
        public Object video() { return GpuFrame.readAny(json, "video", false); }
        /** `audio`: any? */
        public Object audio() { return GpuFrame.readAny(json, "audio", false); }
        /** `webgpu`: WebGpuStats? */
        public WebGpuStats webgpu() { JSONObject o = GpuFrame.readObject(json, "webgpu", false); return o == null ? null : new WebGpuStats(o); }
        /** `content`: AutomationContent? */
        public AutomationContent content() { JSONObject o = GpuFrame.readObject(json, "content", false); return o == null ? null : new AutomationContent(o); }
        /** `glass`: GlassDrawn? */
        public GlassDrawn glass() { JSONObject o = GpuFrame.readObject(json, "glass", false); return o == null ? null : new GlassDrawn(o); }
    }

    public static final class WebGpuStats {
        public final JSONObject json;
        public WebGpuStats(JSONObject json) { this.json = json; }
        /** `devices`: usize */
        public long devices() { return GpuFrame.readLong(json, "devices", true, true); }
        /** `allocatedBytes`: u64 */
        public long allocatedBytes() { return GpuFrame.readLong(json, "allocatedBytes", true, true); }
        /** `lostTotal`: u64 */
        public long lostTotal() { return GpuFrame.readLong(json, "lostTotal", true, true); }
        /** `canvases`: WebGpuCanvasStats[] */
        public WebGpuCanvasStats[] canvases() { return (WebGpuCanvasStats[]) GpuFrame.array(GpuFrame.readArray(json, "canvases", true), 1, "WebGpuCanvasStats", false); }
    }

    public static final class WebGpuCanvasStats {
        public final JSONObject json;
        public WebGpuCanvasStats(JSONObject json) { this.json = json; }
        /** `name`: string? */
        public String name() { return GpuFrame.readString(json, "name", false); }
        /** `frames`: usize */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
    }

    public static final class AutomationContent {
        public final JSONObject json;
        public AutomationContent(JSONObject json) { this.json = json; }
        /** `area`: AutomationArea */
        public AutomationArea area() { JSONObject o = GpuFrame.readObject(json, "area", true); return o == null ? null : new AutomationArea(o); }
        /** `canvas`: string */
        public String canvas() { return GpuFrame.readString(json, "canvas", true); }
    }

    public static final class FrameBudget {
        public final JSONObject json;
        public FrameBudget(JSONObject json) { this.json = json; }
        /** `overruns`: u64 */
        public long overruns() { return GpuFrame.readLong(json, "overruns", true, true); }
    }

    public static final class RevisionCosts {
        public final JSONObject json;
        public RevisionCosts(JSONObject json) { this.json = json; }
        /** `changed`: RevisionGroup */
        public RevisionGroup changed() { JSONObject o = GpuFrame.readObject(json, "changed", true); return o == null ? null : new RevisionGroup(o); }
        /** `repeated`: RevisionGroup */
        public RevisionGroup repeated() { JSONObject o = GpuFrame.readObject(json, "repeated", true); return o == null ? null : new RevisionGroup(o); }
    }

    public static final class RevisionGroup {
        public final JSONObject json;
        public RevisionGroup(JSONObject json) { this.json = json; }
        /** `frames`: usize */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
        /** `workerP95`: f64? */
        public Double workerP95() { return GpuFrame.readDouble(json, "workerP95", false); }
    }

    public static final class StageMedians {
        public final JSONObject json;
        public StageMedians(JSONObject json) { this.json = json; }
        /** `frames`: usize */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
        /** `total`: f64 */
        public double total() { return GpuFrame.readDouble(json, "total", true); }
        /** `view`: f64 */
        public double view() { return GpuFrame.readDouble(json, "view", true); }
        /** `viewEval`: f64 */
        public double viewEval() { return GpuFrame.readDouble(json, "viewEval", true); }
        /** `viewTransfer`: f64? */
        public Double viewTransfer() { return GpuFrame.readDouble(json, "viewTransfer", false); }
        /** `viewDecode`: f64? */
        public Double viewDecode() { return GpuFrame.readDouble(json, "viewDecode", false); }
        /** `byRevision`: RevisionCosts? */
        public RevisionCosts byRevision() { JSONObject o = GpuFrame.readObject(json, "byRevision", false); return o == null ? null : new RevisionCosts(o); }
        /** `layout`: f64 */
        public double layout() { return GpuFrame.readDouble(json, "layout", true); }
        /** `text`: f64 */
        public double text() { return GpuFrame.readDouble(json, "text", true); }
        /** `compose`: f64 */
        public double compose() { return GpuFrame.readDouble(json, "compose", true); }
        /** `build`: f64 */
        public double build() { return GpuFrame.readDouble(json, "build", true); }
        /** `viewPasses`: u64 */
        public long viewPasses() { return GpuFrame.readLong(json, "viewPasses", true, true); }
        /** `layoutPasses`: u64 */
        public long layoutPasses() { return GpuFrame.readLong(json, "layoutPasses", true, true); }
        /** `queue`: f64 */
        public double queue() { return GpuFrame.readDouble(json, "queue", true); }
        /** `worker`: f64 */
        public double worker() { return GpuFrame.readDouble(json, "worker", true); }
        /** `wait`: f64 */
        public double waitValue() { return GpuFrame.readDouble(json, "wait", true); }
        /** `main`: f64 */
        public double main() { return GpuFrame.readDouble(json, "main", true); }
        /** `gpuScene`: f64 */
        public double gpuScene() { return GpuFrame.readDouble(json, "gpuScene", true); }
        /** `gpuEncode`: f64 */
        public double gpuEncode() { return GpuFrame.readDouble(json, "gpuEncode", true); }
        /** `gpuSubmit`: f64 */
        public double gpuSubmit() { return GpuFrame.readDouble(json, "gpuSubmit", true); }
        /** `gpuPresent`: f64 */
        public double gpuPresent() { return GpuFrame.readDouble(json, "gpuPresent", true); }
        /** `mainWork`: f64 */
        public double mainWork() { return GpuFrame.readDouble(json, "mainWork", true); }
        /** `viewPhases`: PhaseMedians? */
        public PhaseMedians viewPhases() { JSONObject o = GpuFrame.readObject(json, "viewPhases", false); return o == null ? null : new PhaseMedians(o); }
    }

    public static final class PhaseMedians {
        public final JSONObject json;
        public PhaseMedians(JSONObject json) { this.json = json; }
        /** `frames`: usize */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
        /** `eval`: f64 */
        public double eval() { return GpuFrame.readDouble(json, "eval", true); }
        /** `render`: f64 */
        public double render() { return GpuFrame.readDouble(json, "render", true); }
        /** `resolve`: f64 */
        public double resolve() { return GpuFrame.readDouble(json, "resolve", true); }
        /** `recall`: f64 */
        public double recall() { return GpuFrame.readDouble(json, "recall", true); }
        /** `rows`: f64 */
        public double rows() { return GpuFrame.readDouble(json, "rows", true); }
        /** `encode`: f64 */
        public double encode() { return GpuFrame.readDouble(json, "encode", true); }
        /** `vnodes`: u64 */
        public long vnodes() { return GpuFrame.readLong(json, "vnodes", true, true); }
    }

    public static final class TransitionMetrics {
        public final JSONObject json;
        public TransitionMetrics(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return GpuFrame.readString(json, "kind", true); }
        /** `durationMs`: f64? */
        public Double durationMs() { return GpuFrame.readDouble(json, "durationMs", false); }
        /** `frames`: u64 */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
        /** `movingFrames`: u64 */
        public long movingFrames() { return GpuFrame.readLong(json, "movingFrames", true, true); }
        /** `firstMoveMs`: f64? */
        public Double firstMoveMs() { return GpuFrame.readDouble(json, "firstMoveMs", false); }
        /** `atMs`: u64? */
        public Long atMs() { return GpuFrame.readLong(json, "atMs", false, true); }
    }

    public static final class QueueTimes {
        public final JSONObject json;
        public QueueTimes(JSONObject json) { this.json = json; }
        /** `last`: u64 */
        public long last() { return GpuFrame.readLong(json, "last", true, true); }
        /** `p50`: u64 */
        public long p50() { return GpuFrame.readLong(json, "p50", true, true); }
        /** `max`: u64 */
        public long max() { return GpuFrame.readLong(json, "max", true, true); }
    }

    public static final class CompositeStats {
        public final JSONObject json;
        public CompositeStats(JSONObject json) { this.json = json; }
        /** `draws`: u32 */
        public long draws() { return GpuFrame.readLong(json, "draws", true, true); }
        /** `drawPixels`: u64 */
        public long drawPixels() { return GpuFrame.readLong(json, "drawPixels", true, true); }
        /** `contentSceneUs`: u64 */
        public long contentSceneUs() { return GpuFrame.readLong(json, "contentSceneUs", true, true); }
        /** `compositeSceneUs`: u64 */
        public long compositeSceneUs() { return GpuFrame.readLong(json, "compositeSceneUs", true, true); }
        /** `encodeUs`: u64 */
        public long encodeUs() { return GpuFrame.readLong(json, "encodeUs", true, true); }
        /** `submitUs`: u64 */
        public long submitUs() { return GpuFrame.readLong(json, "submitUs", true, true); }
        /** `submits`: u32 */
        public long submits() { return GpuFrame.readLong(json, "submits", true, true); }
        /** `clears`: u32 */
        public long clears() { return GpuFrame.readLong(json, "clears", true, true); }
        /** `copies`: u32 */
        public long copies() { return GpuFrame.readLong(json, "copies", true, true); }
        /** `copyPixels`: u64 */
        public long copyPixels() { return GpuFrame.readLong(json, "copyPixels", true, true); }
        /** `backdropHits`: u32 */
        public long backdropHits() { return GpuFrame.readLong(json, "backdropHits", true, true); }
        /** `backdropMisses`: u32 */
        public long backdropMisses() { return GpuFrame.readLong(json, "backdropMisses", true, true); }
        /** `capturePixels`: u64 */
        public long capturePixels() { return GpuFrame.readLong(json, "capturePixels", true, true); }
        /** `filterPixels`: u64 */
        public long filterPixels() { return GpuFrame.readLong(json, "filterPixels", true, true); }
        /** `flattened`: u32 */
        public long flattened() { return GpuFrame.readLong(json, "flattened", true, true); }
    }

    public static final class BackdropCacheStats {
        public final JSONObject json;
        public BackdropCacheStats(JSONObject json) { this.json = json; }
        /** `filtered`: u64 */
        public long filtered() { return GpuFrame.readLong(json, "filtered", true, true); }
        /** `cached`: usize */
        public long cached() { return GpuFrame.readLong(json, "cached", true, true); }
        /** `cachedBytes`: u64 */
        public long cachedBytes() { return GpuFrame.readLong(json, "cachedBytes", true, true); }
    }

    public static final class EvalTimes {
        public final JSONObject json;
        public EvalTimes(JSONObject json) { this.json = json; }
        /** `last`: f64 */
        public double last() { return GpuFrame.readDouble(json, "last", true); }
        /** `max`: f64 */
        public double max() { return GpuFrame.readDouble(json, "max", true); }
    }

    public static final class FramePacing {
        public final JSONObject json;
        public FramePacing(JSONObject json) { this.json = json; }
        /** `windowMs`: u64 */
        public long windowMs() { return GpuFrame.readLong(json, "windowMs", true, true); }
        /** `frames`: usize */
        public long frames() { return GpuFrame.readLong(json, "frames", true, true); }
        /** `samples`: usize */
        public long samples() { return GpuFrame.readLong(json, "samples", true, true); }
        /** `refreshMs`: f64? */
        public Double refreshMs() { return GpuFrame.readDouble(json, "refreshMs", false); }
        /** `frameTimeMs`: Percentiles? */
        public Percentiles frameTimeMs() { JSONObject o = GpuFrame.readObject(json, "frameTimeMs", false); return o == null ? null : new Percentiles(o); }
        /** `fps`: f64? */
        public Double fps() { return GpuFrame.readDouble(json, "fps", false); }
        /** `dropped`: u64 */
        public long dropped() { return GpuFrame.readLong(json, "dropped", true, true); }
        /** `jank`: usize */
        public long jank() { return GpuFrame.readLong(json, "jank", true, true); }
        /** `late`: usize */
        public long late() { return GpuFrame.readLong(json, "late", true, true); }
        /** `cpuMs`: Percentiles? */
        public Percentiles cpuMs() { JSONObject o = GpuFrame.readObject(json, "cpuMs", false); return o == null ? null : new Percentiles(o); }
        /** `queueMs`: Percentiles? */
        public Percentiles queueMs() { JSONObject o = GpuFrame.readObject(json, "queueMs", false); return o == null ? null : new Percentiles(o); }
        /** `gpuMs`: Percentiles? */
        public Percentiles gpuMs() { JSONObject o = GpuFrame.readObject(json, "gpuMs", false); return o == null ? null : new Percentiles(o); }
        /** `inputToPresent`: InputLatency */
        public InputLatency inputToPresent() { JSONObject o = GpuFrame.readObject(json, "inputToPresent", true); return o == null ? null : new InputLatency(o); }
        /** `firstPresentMs`: f64? */
        public Double firstPresentMs() { return GpuFrame.readDouble(json, "firstPresentMs", false); }
        /** `firstPresentReason`: string? */
        public String firstPresentReason() { return GpuFrame.readString(json, "firstPresentReason", false); }
        /** `reveals`: u64 */
        public long reveals() { return GpuFrame.readLong(json, "reveals", true, true); }
        /** `revealMs`: Percentiles? */
        public Percentiles revealMs() { JSONObject o = GpuFrame.readObject(json, "revealMs", false); return o == null ? null : new Percentiles(o); }
        /** `overruns`: usize */
        public long overruns() { return GpuFrame.readLong(json, "overruns", true, true); }
    }

    public static final class Percentiles {
        public final JSONObject json;
        public Percentiles(JSONObject json) { this.json = json; }
        /** `p50`: f64 */
        public double p50() { return GpuFrame.readDouble(json, "p50", true); }
        /** `p95`: f64 */
        public double p95() { return GpuFrame.readDouble(json, "p95", true); }
        /** `p99`: f64 */
        public double p99() { return GpuFrame.readDouble(json, "p99", true); }
        /** `max`: f64 */
        public double max() { return GpuFrame.readDouble(json, "max", true); }
    }

    public static final class InputLatency {
        public final JSONObject json;
        public InputLatency(JSONObject json) { this.json = json; }
        /** `count`: usize */
        public long count() { return GpuFrame.readLong(json, "count", true, true); }
        /** `lastMs`: f64? */
        public Double lastMs() { return GpuFrame.readDouble(json, "lastMs", false); }
        /** `ms`: Percentiles? */
        public Percentiles ms() { JSONObject o = GpuFrame.readObject(json, "ms", false); return o == null ? null : new Percentiles(o); }
    }

    public static final class AutomationArea {
        public final JSONObject json;
        public AutomationArea(JSONObject json) { this.json = json; }
        /** `left`: f32 */
        public float left() { return GpuFrame.readDouble(json, "left", true).floatValue(); }
        /** `top`: f32 */
        public float top() { return GpuFrame.readDouble(json, "top", true).floatValue(); }
        /** `width`: f32 */
        public float width() { return GpuFrame.readDouble(json, "width", true).floatValue(); }
        /** `height`: f32 */
        public float height() { return GpuFrame.readDouble(json, "height", true).floatValue(); }
    }

    public static final class AutomationResolvedStyle {
        public final JSONObject json;
        public AutomationResolvedStyle(JSONObject json) { this.json = json; }
        /** `radius`: f32 */
        public float radius() { return GpuFrame.readDouble(json, "radius", true).floatValue(); }
        /** `radii`: f32[2][4]? */
        public float[][] radii() { return (float[][]) GpuFrame.array(GpuFrame.readArray(json, "radii", false), 2, "float", false); }
        /** `backgroundColor`: string? */
        public String backgroundColor() { return GpuFrame.readString(json, "backgroundColor", false); }
        /** `color`: string? */
        public String color() { return GpuFrame.readString(json, "color", false); }
        /** `borderColor`: string? */
        public String borderColor() { return GpuFrame.readString(json, "borderColor", false); }
        /** `opacity`: f32? */
        public Float opacity() { Double n = GpuFrame.readDouble(json, "opacity", false); return n == null ? null : n.floatValue(); }
        /** `fontSize`: f32? */
        public Float fontSize() { Double n = GpuFrame.readDouble(json, "fontSize", false); return n == null ? null : n.floatValue(); }
        /** `fontWeight`: f32? */
        public Float fontWeight() { Double n = GpuFrame.readDouble(json, "fontWeight", false); return n == null ? null : n.floatValue(); }
        /** `fontFamily`: string? */
        public String fontFamily() { return GpuFrame.readString(json, "fontFamily", false); }
    }

    public static final class AutomationRect {
        public final JSONObject json;
        public AutomationRect(JSONObject json) { this.json = json; }
        /** `left`: f32 */
        public float left() { return GpuFrame.readDouble(json, "left", true).floatValue(); }
        /** `top`: f32 */
        public float top() { return GpuFrame.readDouble(json, "top", true).floatValue(); }
        /** `width`: f32 */
        public float width() { return GpuFrame.readDouble(json, "width", true).floatValue(); }
        /** `height`: f32 */
        public float height() { return GpuFrame.readDouble(json, "height", true).floatValue(); }
        /** `right`: f32 */
        public float right() { return GpuFrame.readDouble(json, "right", true).floatValue(); }
        /** `bottom`: f32 */
        public float bottom() { return GpuFrame.readDouble(json, "bottom", true).floatValue(); }
        /** `centerX`: f32 */
        public float centerX() { return GpuFrame.readDouble(json, "centerX", true).floatValue(); }
        /** `centerY`: f32 */
        public float centerY() { return GpuFrame.readDouble(json, "centerY", true).floatValue(); }
        /** `viewportWidth`: f32 */
        public float viewportWidth() { return GpuFrame.readDouble(json, "viewportWidth", true).floatValue(); }
        /** `viewportHeight`: f32 */
        public float viewportHeight() { return GpuFrame.readDouble(json, "viewportHeight", true).floatValue(); }
    }

    public static final class AutomationTree {
        public final JSONObject json;
        public AutomationTree(JSONObject json) { this.json = json; }
        /** `renderer`: string */
        public String renderer() { return GpuFrame.readString(json, "renderer", true); }
        /** `nodes`: AutomationTreeNode[] */
        public AutomationTreeNode[] nodes() { return (AutomationTreeNode[]) GpuFrame.array(GpuFrame.readArray(json, "nodes", true), 1, "AutomationTreeNode", false); }
    }

    public static final class AutomationTreeNode {
        public final JSONObject json;
        public AutomationTreeNode(JSONObject json) { this.json = json; }
        /** `role`: string */
        public String role() { return GpuFrame.readString(json, "role", true); }
        /** `name`: string */
        public String name() { return GpuFrame.readString(json, "name", true); }
        /** `ref`: string */
        public String ref() { return GpuFrame.readString(json, "ref", true); }
        /** `testId`: string? */
        public String testId() { return GpuFrame.readString(json, "testId", false); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "bounds", true), 1, "float", false); }
        /** `disabled`: bool? */
        public Boolean disabled() { return GpuFrame.readBoolean(json, "disabled", false); }
        /** `focused`: bool? */
        public Boolean focused() { return GpuFrame.readBoolean(json, "focused", false); }
        /** `offscreen`: bool? */
        public Boolean offscreen() { return GpuFrame.readBoolean(json, "offscreen", false); }
        /** `checked`: bool? */
        public Boolean checked() { return GpuFrame.readBoolean(json, "checked", false); }
        /** `mixed`: bool? */
        public Boolean mixed() { return GpuFrame.readBoolean(json, "mixed", false); }
        /** `pressed`: bool? */
        public Boolean pressed() { return GpuFrame.readBoolean(json, "pressed", false); }
        /** `selected`: bool? */
        public Boolean selected() { return GpuFrame.readBoolean(json, "selected", false); }
        /** `expanded`: bool? */
        public Boolean expanded() { return GpuFrame.readBoolean(json, "expanded", false); }
        /** `busy`: bool? */
        public Boolean busy() { return GpuFrame.readBoolean(json, "busy", false); }
        /** `invalid`: bool? */
        public Boolean invalid() { return GpuFrame.readBoolean(json, "invalid", false); }
        /** `required`: bool? */
        public Boolean required() { return GpuFrame.readBoolean(json, "required", false); }
        /** `description`: string? */
        public String description() { return GpuFrame.readString(json, "description", false); }
        /** `controls`: string[]? */
        public String[] controls() { return (String[]) GpuFrame.array(GpuFrame.readArray(json, "controls", false), 1, "String", false); }
        /** `autocomplete`: string? */
        public String autocomplete() { return GpuFrame.readString(json, "autocomplete", false); }
        /** `inputmode`: string? */
        public String inputmode() { return GpuFrame.readString(json, "inputmode", false); }
        /** `level`: u8? */
        public Long level() { return GpuFrame.readLong(json, "level", false, true); }
        /** `value`: any? */
        public Object value() { return GpuFrame.readAny(json, "value", false); }
        /** `scroll`: f32[2]? */
        public float[] scroll() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "scroll", false), 1, "float", false); }
        /** `children`: AutomationTreeNode[]? */
        public AutomationTreeNode[] children() { return (AutomationTreeNode[]) GpuFrame.array(GpuFrame.readArray(json, "children", false), 1, "AutomationTreeNode", false); }
    }

    public static final class InputReply {
        public final JSONObject json;
        public InputReply(JSONObject json) { this.json = json; }
        /** `token`: u64? */
        public Long token() { return GpuFrame.readLong(json, "token", false, true); }
        /** `state`: EditorState? */
        public EditorState state() { JSONObject o = GpuFrame.readObject(json, "state", false); return o == null ? null : new EditorState(o); }
        /** `needsViewRender`: bool? */
        public Boolean needsViewRender() { return GpuFrame.readBoolean(json, "needsViewRender", false); }
        /** `movedTo`: string? */
        public String movedTo() { return GpuFrame.readString(json, "movedTo", false); }
        /** `hideOnSubmit`: bool? */
        public Boolean hideOnSubmit() { return GpuFrame.readBoolean(json, "hideOnSubmit", false); }
        /** `selection`: u32[2]? */
        public long[] selection() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "selection", false), 1, "long", true); }
    }

    public static final class EditorState {
        public final JSONObject json;
        public EditorState(JSONObject json) { this.json = json; }
        /** `text`: string */
        public String text() { return GpuFrame.readString(json, "text", true); }
        /** `selection`: u32[2] */
        public long[] selection() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "selection", true), 1, "long", true); }
        /** `composition`: u32[2]? */
        public long[] composition() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "composition", false), 1, "long", true); }
        /** `focused`: bool */
        public boolean focused() { return GpuFrame.readBoolean(json, "focused", true); }
        /** `canUndo`: bool */
        public boolean canUndo() { return GpuFrame.readBoolean(json, "canUndo", true); }
        /** `canRedo`: bool */
        public boolean canRedo() { return GpuFrame.readBoolean(json, "canRedo", true); }
        /** `canCopy`: bool? */
        public Boolean canCopy() { return GpuFrame.readBoolean(json, "canCopy", false); }
        /** `canCut`: bool? */
        public Boolean canCut() { return GpuFrame.readBoolean(json, "canCut", false); }
    }

    public static final class CopyReply {
        public final JSONObject json;
        public CopyReply(JSONObject json) { this.json = json; }
        /** `text`: string? */
        public String text() { return GpuFrame.readString(json, "text", false); }
    }

    public static final class SemanticRoots {
        public final JSONObject json;
        public SemanticRoots(JSONObject json) { this.json = json; }
        /** `roots`: u32[] */
        public long[] roots() { return (long[]) GpuFrame.array(GpuFrame.readArray(json, "roots", true), 1, "long", true); }
        /** `inputFocus`: u32? */
        public Long inputFocus() { return GpuFrame.readLong(json, "inputFocus", false, true); }
        /** `accessibilityFocus`: u32? */
        public Long accessibilityFocus() { return GpuFrame.readLong(json, "accessibilityFocus", false, true); }
    }

    public static final class TextMenu {
        public final JSONObject json;
        public TextMenu(JSONObject json) { this.json = json; }
        /** `target`: TextMenuTarget */
        public TextMenuTarget target() { JSONObject o = GpuFrame.readObject(json, "target", true); return o == null ? null : new TextMenuTarget(o); }
        /** `anchor`: f32[4] */
        public float[] anchor() { return (float[]) GpuFrame.array(GpuFrame.readArray(json, "anchor", true), 1, "float", false); }
        /** `actions`: MenuAction[] */
        public String[] actions() { return (String[]) GpuFrame.array(GpuFrame.readArray(json, "actions", true), 1, "String", false); }
    }

    public static final class TextMenuTarget {
        public final JSONObject json;
        public TextMenuTarget(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return GpuFrame.readString(json, "kind", true); }
        /** `identity`: string? */
        public String identity() { return GpuFrame.readString(json, "identity", false); }
    }

    public static final class GlassDrawn {
        public final JSONObject json;
        public GlassDrawn(JSONObject json) { this.json = json; }
        /** `page`: GlassTier? */
        public String page() { return GpuFrame.readString(json, "page", false); }
        /** `bar`: GlassTier? */
        public String bar() { return GpuFrame.readString(json, "bar", false); }
        /** `solidBy`: GlassSolidBy? */
        public String solidBy() { return GpuFrame.readString(json, "solidBy", false); }
    }

    /** A request object: the tag, then key/value pairs; arrays become JSON lists, null stays null. */
    static JSONObject message(String tag, String variant, Object... pairs) {
        JSONObject out = new JSONObject();
        try {
            out.put(tag, variant);
            for (int i = 0; i < pairs.length; i += 2) out.put((String) pairs[i], json(pairs[i + 1]));
        } catch (org.json.JSONException impossible) { throw new IllegalArgumentException(impossible); }
        return out;
    }

    private static Object json(Object value) {
        if (value == null) return JSONObject.NULL;
        if (value instanceof Long) return checkSafeLong(((Long) value).longValue(), "value", false);
        if (value instanceof float[]) { JSONArray out = new JSONArray(); for (float v : (float[]) value) { try { out.put((double) v); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); } } return out; }
        if (value instanceof double[]) { JSONArray out = new JSONArray(); for (double v : (double[]) value) { try { out.put(v); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); } } return out; }
        if (value instanceof long[]) { JSONArray out = new JSONArray(); for (long v : (long[]) value) out.put(checkSafeLong(v, "item", false)); return out; }
        if (value instanceof boolean[]) { JSONArray out = new JSONArray(); for (boolean v : (boolean[]) value) out.put(v); return out; }
        if (value instanceof Object[]) { JSONArray out = new JSONArray(); for (Object v : (Object[]) value) out.put(json(v)); return out; }
        return value;
    }

    static void requireSafeLong(Long value, String label, boolean unsigned) {
        if (value != null) checkSafeLong(value.longValue(), label, unsigned);
    }

    static void requireSafeLongArray(long[] values, String label, boolean unsigned) {
        if (values == null) return;
        for (int i = 0; i < values.length; i++) checkSafeLong(values[i], label + "[" + i + "]", unsigned);
    }

    private static long checkSafeLong(long value, String label, boolean unsigned) {
        if (unsigned) {
            if (value < 0L || value > MAX_SAFE_INTEGER)
                throw new IllegalArgumentException("integer '" + label + "' out of [0, " + MAX_SAFE_INTEGER + "] safe range");
        } else if (value < -MAX_SAFE_INTEGER || value > MAX_SAFE_INTEGER) {
            throw new IllegalArgumentException("integer '" + label + "' out of [-" + MAX_SAFE_INTEGER + ", " + MAX_SAFE_INTEGER + "] safe range");
        }
        return value;
    }

    static JSONArray readArray(JSONObject json, String key, boolean required) {
        JSONArray list = json.optJSONArray(key);
        if (list == null && required) throw new IllegalArgumentException("missing array '" + key + "'");
        return list;
    }

    static JSONObject readObject(JSONObject json, String key, boolean required) {
        JSONObject o = json.optJSONObject(key);
        if (o == null && required) throw new IllegalArgumentException("missing object '" + key + "'");
        return o;
    }

    static String readString(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing string '" + key + "'");
            return null;
        }
        if (v instanceof String) return (String) v;
        throw new IllegalArgumentException("expected string '" + key + "'");
    }

    static Object readAny(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null) {
            if (required) throw new IllegalArgumentException("missing '" + key + "'");
            return null;
        }
        return v == JSONObject.NULL ? null : v;
    }

    static Boolean readBoolean(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing boolean '" + key + "'");
            return null;
        }
        if (v instanceof Boolean) return (Boolean) v;
        throw new IllegalArgumentException("expected boolean '" + key + "'");
    }

    static Double readDouble(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing number '" + key + "'");
            return null;
        }
        if (v instanceof Number) return ((Number) v).doubleValue();
        throw new IllegalArgumentException("expected number '" + key + "'");
    }

    static Long readLong(JSONObject json, String key, boolean required, boolean unsigned) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing integer '" + key + "'");
            return null;
        }
        return parseLongValue(v, key, unsigned);
    }

    private static long parseLongValue(Object v, String label, boolean unsigned) {
        if (v instanceof Long || v instanceof Integer || v instanceof Short || v instanceof Byte)
            return checkSafeLong(((Number) v).longValue(), label, unsigned);
        if (v instanceof Double || v instanceof Float) {
            double d = ((Number) v).doubleValue();
            if (!Double.isFinite(d) || d != Math.rint(d) || (unsigned ? d < 0.0 : d < -MAX_SAFE_INTEGER) || d > MAX_SAFE_INTEGER)
                throw new IllegalArgumentException("expected safe integer '" + label + "': " + v);
            return (long) d;
        }
        String s = v.toString();
        try {
            long parsed = unsigned ? Long.parseUnsignedLong(s) : Long.parseLong(s);
            return checkSafeLong(parsed, label, unsigned);
        } catch (NumberFormatException e) {
            throw new IllegalArgumentException("expected integer '" + label + "': " + s, e);
        }
    }

    /** A JSON list as a Java array of `element` (nested `depth` deep); null when absent. */
    static Object array(JSONArray list, int depth, String element, boolean unsigned) {
        if (list == null) return null;
        int n = list.length();
        if (depth > 1) {
            Object[] out = (Object[]) java.lang.reflect.Array.newInstance(arrayClass(element, depth - 1), n);
            for (int i = 0; i < n; i++) out[i] = array(list.optJSONArray(i), depth - 1, element, unsigned);
            return out;
        }
        switch (element) {
            case "float": { float[] out = new float[n]; for (int i = 0; i < n; i++) out[i] = (float) list.optDouble(i); return out; }
            case "double": { double[] out = new double[n]; for (int i = 0; i < n; i++) out[i] = list.optDouble(i); return out; }
            case "long": { long[] out = new long[n]; for (int i = 0; i < n; i++) out[i] = parseLongValue(list.opt(i), "item[" + i + "]", unsigned); return out; }
            case "boolean": { boolean[] out = new boolean[n]; for (int i = 0; i < n; i++) out[i] = list.optBoolean(i); return out; }
            case "String": { String[] out = new String[n]; for (int i = 0; i < n; i++) out[i] = list.isNull(i) ? null : list.optString(i); return out; }
            case "Object": { Object[] out = new Object[n]; for (int i = 0; i < n; i++) out[i] = list.opt(i); return out; }
            default: {
                Object[] out = (Object[]) java.lang.reflect.Array.newInstance(arrayClass(element, 0), n);
                for (int i = 0; i < n; i++) out[i] = wrap(element, list.optJSONObject(i));
                return out;
            }
        }
    }

    private static Class<?> arrayClass(String element, int depth) {
        Class<?> base;
        switch (element) {
            case "float": base = float.class; break;
            case "double": base = double.class; break;
            case "long": base = long.class; break;
            case "boolean": base = boolean.class; break;
            case "String": base = String.class; break;
            case "Object": base = Object.class; break;
            default: base = typeClass(element);
        }
        for (int i = 0; i < depth; i++) base = java.lang.reflect.Array.newInstance(base, 0).getClass();
        return base;
    }

    private static Class<?> typeClass(String name) {
        switch (name) {
            case "FrameSnapshot": return FrameSnapshot.class;
            case "ImageSource": return ImageSource.class;
            case "FrameMetrics": return FrameMetrics.class;
            case "ViewPhases": return ViewPhases.class;
            case "FrameCost": return FrameCost.class;
            case "FeedbackStyle": return FeedbackStyle.class;
            case "Node": return Node.class;
            case "Clip": return Clip.class;
            case "Scroll": return Scroll.class;
            case "InputGeometry": return InputGeometry.class;
            case "Slider": return Slider.class;
            case "Select": return Select.class;
            case "SelectOption": return SelectOption.class;
            case "Input": return Input.class;
            case "Edit": return Edit.class;
            case "Ime": return Ime.class;
            case "SemanticNode": return SemanticNode.class;
            case "SemanticRange": return SemanticRange.class;
            case "TextField": return TextField.class;
            case "ScrollPosition": return ScrollPosition.class;
            case "SemanticAction": return SemanticAction.class;
            case "AutomationRequest": return AutomationRequest.class;
            case "InputRequest": return InputRequest.class;
            case "HostFile": return HostFile.class;
            case "FileDrop": return FileDrop.class;
            case "InputEdit": return InputEdit.class;
            case "AutomationCall": return AutomationCall.class;
            case "AutomationResult": return AutomationResult.class;
            case "AutomationAction": return AutomationAction.class;
            case "AutomationElement": return AutomationElement.class;
            case "AutomationSticky": return AutomationSticky.class;
            case "AutomationQueryAll": return AutomationQueryAll.class;
            case "AutomationFrame": return AutomationFrame.class;
            case "WebGpuStats": return WebGpuStats.class;
            case "WebGpuCanvasStats": return WebGpuCanvasStats.class;
            case "AutomationContent": return AutomationContent.class;
            case "FrameBudget": return FrameBudget.class;
            case "RevisionCosts": return RevisionCosts.class;
            case "RevisionGroup": return RevisionGroup.class;
            case "StageMedians": return StageMedians.class;
            case "PhaseMedians": return PhaseMedians.class;
            case "TransitionMetrics": return TransitionMetrics.class;
            case "QueueTimes": return QueueTimes.class;
            case "CompositeStats": return CompositeStats.class;
            case "BackdropCacheStats": return BackdropCacheStats.class;
            case "EvalTimes": return EvalTimes.class;
            case "FramePacing": return FramePacing.class;
            case "Percentiles": return Percentiles.class;
            case "InputLatency": return InputLatency.class;
            case "AutomationArea": return AutomationArea.class;
            case "AutomationResolvedStyle": return AutomationResolvedStyle.class;
            case "AutomationRect": return AutomationRect.class;
            case "AutomationTree": return AutomationTree.class;
            case "AutomationTreeNode": return AutomationTreeNode.class;
            case "InputReply": return InputReply.class;
            case "EditorState": return EditorState.class;
            case "CopyReply": return CopyReply.class;
            case "SemanticRoots": return SemanticRoots.class;
            case "TextMenu": return TextMenu.class;
            case "TextMenuTarget": return TextMenuTarget.class;
            case "GlassDrawn": return GlassDrawn.class;
            default: throw new IllegalArgumentException(name);
        }
    }

    private static Object wrap(String name, JSONObject json) {
        if (json == null) return null;
        switch (name) {
            case "FrameSnapshot": return new FrameSnapshot(json);
            case "ImageSource": return new ImageSource(json);
            case "FrameMetrics": return new FrameMetrics(json);
            case "ViewPhases": return new ViewPhases(json);
            case "FrameCost": return new FrameCost(json);
            case "FeedbackStyle": return new FeedbackStyle(json);
            case "Node": return new Node(json);
            case "Clip": return new Clip(json);
            case "Scroll": return new Scroll(json);
            case "InputGeometry": return new InputGeometry(json);
            case "Slider": return new Slider(json);
            case "Select": return new Select(json);
            case "SelectOption": return new SelectOption(json);
            case "Input": return new Input(json);
            case "Edit": return new Edit(json);
            case "Ime": return new Ime(json);
            case "SemanticNode": return new SemanticNode(json);
            case "SemanticRange": return new SemanticRange(json);
            case "TextField": return new TextField(json);
            case "ScrollPosition": return new ScrollPosition(json);
            case "SemanticAction": return new SemanticAction(json);
            case "AutomationRequest": return new AutomationRequest(json);
            case "InputRequest": return new InputRequest(json);
            case "HostFile": return new HostFile(json);
            case "FileDrop": return new FileDrop(json);
            case "InputEdit": return new InputEdit(json);
            case "AutomationCall": return new AutomationCall(json);
            case "AutomationResult": return new AutomationResult(json);
            case "AutomationAction": return new AutomationAction(json);
            case "AutomationElement": return new AutomationElement(json);
            case "AutomationSticky": return new AutomationSticky(json);
            case "AutomationQueryAll": return new AutomationQueryAll(json);
            case "AutomationFrame": return new AutomationFrame(json);
            case "WebGpuStats": return new WebGpuStats(json);
            case "WebGpuCanvasStats": return new WebGpuCanvasStats(json);
            case "AutomationContent": return new AutomationContent(json);
            case "FrameBudget": return new FrameBudget(json);
            case "RevisionCosts": return new RevisionCosts(json);
            case "RevisionGroup": return new RevisionGroup(json);
            case "StageMedians": return new StageMedians(json);
            case "PhaseMedians": return new PhaseMedians(json);
            case "TransitionMetrics": return new TransitionMetrics(json);
            case "QueueTimes": return new QueueTimes(json);
            case "CompositeStats": return new CompositeStats(json);
            case "BackdropCacheStats": return new BackdropCacheStats(json);
            case "EvalTimes": return new EvalTimes(json);
            case "FramePacing": return new FramePacing(json);
            case "Percentiles": return new Percentiles(json);
            case "InputLatency": return new InputLatency(json);
            case "AutomationArea": return new AutomationArea(json);
            case "AutomationResolvedStyle": return new AutomationResolvedStyle(json);
            case "AutomationRect": return new AutomationRect(json);
            case "AutomationTree": return new AutomationTree(json);
            case "AutomationTreeNode": return new AutomationTreeNode(json);
            case "InputReply": return new InputReply(json);
            case "EditorState": return new EditorState(json);
            case "CopyReply": return new CopyReply(json);
            case "SemanticRoots": return new SemanticRoots(json);
            case "TextMenu": return new TextMenu(json);
            case "TextMenuTarget": return new TextMenuTarget(json);
            case "GlassDrawn": return new GlassDrawn(json);
            default: throw new IllegalArgumentException(name);
        }
    }
}
