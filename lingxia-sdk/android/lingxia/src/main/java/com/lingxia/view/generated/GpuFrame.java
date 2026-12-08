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
    public static final String INPUT_EDIT_SELECT_ALL = "selectAll";
    public static final String INPUT_EDIT_FINISH_COMPOSITION = "finishComposition";
    public static final String INPUT_EDIT_UNDO = "undo";
    public static final String INPUT_EDIT_REDO = "redo";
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

    public static final class FrameSnapshot {
        public final JSONObject json;
        public FrameSnapshot(JSONObject json) { this.json = json; }
        /** `generation`: u64 */
        public long generation() { return json.optLong("generation"); }
        /** `nodes`: Node[] */
        public Node[] nodes() { return (Node[]) GpuFrame.array(json.optJSONArray("nodes"), 1, "Node"); }
        /** `images`: ImageSource[] */
        public ImageSource[] images() { return (ImageSource[]) GpuFrame.array(json.optJSONArray("images"), 1, "ImageSource"); }
        /** `metrics`: FrameMetrics */
        public FrameMetrics metrics() { JSONObject o = json.optJSONObject("metrics"); return o == null ? null : new FrameMetrics(o); }
        /** `feedback`: FeedbackStyle */
        public FeedbackStyle feedback() { JSONObject o = json.optJSONObject("feedback"); return o == null ? null : new FeedbackStyle(o); }
    }

    public static final class ImageSource {
        public final JSONObject json;
        public ImageSource(JSONObject json) { this.json = json; }
        /** `source`: string */
        public String source() { return json.isNull("source") ? null : json.optString("source", null); }
        /** `retryKey`: string */
        public String retryKey() { return json.isNull("retryKey") ? null : json.optString("retryKey", null); }
    }

    public static final class FrameMetrics {
        public final JSONObject json;
        public FrameMetrics(JSONObject json) { this.json = json; }
        /** `generation`: u64 */
        public long generation() { return json.optLong("generation"); }
        /** `totalUs`: u64 */
        public long totalUs() { return json.optLong("totalUs"); }
        /** `viewUs`: u64 */
        public long viewUs() { return json.optLong("viewUs"); }
        /** `viewEvalUs`: u64 */
        public long viewEvalUs() { return json.optLong("viewEvalUs"); }
        /** `viewTransferUs`: u64 */
        public long viewTransferUs() { return json.optLong("viewTransferUs"); }
        /** `viewDecodeUs`: u64 */
        public long viewDecodeUs() { return json.optLong("viewDecodeUs"); }
        /** `wireValues`: usize */
        public long wireValues() { return json.optLong("wireValues"); }
        /** `layoutUs`: u64 */
        public long layoutUs() { return json.optLong("layoutUs"); }
        /** `textUs`: u64 */
        public long textUs() { return json.optLong("textUs"); }
        /** `composeUs`: u64 */
        public long composeUs() { return json.optLong("composeUs"); }
        /** `buildUs`: u64 */
        public long buildUs() { return json.optLong("buildUs"); }
        /** `viewPasses`: u32 */
        public long viewPasses() { return json.optLong("viewPasses"); }
        /** `layoutPasses`: u32 */
        public long layoutPasses() { return json.optLong("layoutPasses"); }
        /** `nodes`: usize */
        public long nodes() { return json.optLong("nodes"); }
        /** `paints`: usize */
        public long paints() { return json.optLong("paints"); }
        /** `animationFrames`: usize */
        public long animationFrames() { return json.optLong("animationFrames"); }
        /** `ghosts`: usize? */
        public Long ghosts() { if (json.isNull("ghosts")) return null; return json.optLong("ghosts"); }
        /** `layoutMotions`: usize? */
        public Long layoutMotions() { if (json.isNull("layoutMotions")) return null; return json.optLong("layoutMotions"); }
        /** `cost`: FrameCost */
        public FrameCost cost() { JSONObject o = json.optJSONObject("cost"); return o == null ? null : new FrameCost(o); }
        /** `imageCacheBytes`: u64? */
        public Long imageCacheBytes() { if (json.isNull("imageCacheBytes")) return null; return json.optLong("imageCacheBytes"); }
        /** `presenterSingleTarget`: bool? */
        public Boolean presenterSingleTarget() { if (json.isNull("presenterSingleTarget")) return null; return json.optBoolean("presenterSingleTarget"); }
        /** `activations`: u64? */
        public Long activations() { if (json.isNull("activations")) return null; return json.optLong("activations"); }
        /** `droppedActivations`: u64? */
        public Long droppedActivations() { if (json.isNull("droppedActivations")) return null; return json.optLong("droppedActivations"); }
        /** `composite`: CompositeStats? */
        public CompositeStats composite() { JSONObject o = json.optJSONObject("composite"); return o == null ? null : new CompositeStats(o); }
        /** `backdropCache`: BackdropCacheStats? */
        public BackdropCacheStats backdropCache() { JSONObject o = json.optJSONObject("backdropCache"); return o == null ? null : new BackdropCacheStats(o); }
        /** `viewPhases`: ViewPhases? */
        public ViewPhases viewPhases() { JSONObject o = json.optJSONObject("viewPhases"); return o == null ? null : new ViewPhases(o); }
        /** `videoOrientation`: VideoOrientation? */
        public String videoOrientation() { return json.isNull("videoOrientation") ? null : json.optString("videoOrientation", null); }
        /** `videoFullscreen`: bool? */
        public Boolean videoFullscreen() { if (json.isNull("videoFullscreen")) return null; return json.optBoolean("videoFullscreen"); }
        /** `topLayerOpen`: bool? */
        public Boolean topLayerOpen() { if (json.isNull("topLayerOpen")) return null; return json.optBoolean("topLayerOpen"); }
        /** `chromeSnapshot`: u64? */
        public Long chromeSnapshot() { if (json.isNull("chromeSnapshot")) return null; return json.optLong("chromeSnapshot"); }
        /** `renderer`: string? */
        public String renderer() { return json.isNull("renderer") ? null : json.optString("renderer", null); }
        /** `renderThread`: bool? */
        public Boolean renderThread() { if (json.isNull("renderThread")) return null; return json.optBoolean("renderThread"); }
        /** `backend`: string? */
        public String backend() { return json.isNull("backend") ? null : json.optString("backend", null); }
    }

    public static final class ViewPhases {
        public final JSONObject json;
        public ViewPhases(JSONObject json) { this.json = json; }
        /** `render`: u64 */
        public long render() { return json.optLong("render"); }
        /** `resolve`: u64 */
        public long resolve() { return json.optLong("resolve"); }
        /** `recall`: u64 */
        public long recall() { return json.optLong("recall"); }
        /** `rows`: u64 */
        public long rows() { return json.optLong("rows"); }
        /** `encode`: u64 */
        public long encode() { return json.optLong("encode"); }
        /** `windows`: u64 */
        public long windows() { return json.optLong("windows"); }
        /** `commit`: u64 */
        public long commit() { return json.optLong("commit"); }
        /** `h`: u64 */
        public long h() { return json.optLong("h"); }
    }

    public static final class FrameCost {
        public final JSONObject json;
        public FrameCost(JSONObject json) { this.json = json; }
        /** `nodes`: usize */
        public long nodes() { return json.optLong("nodes"); }
        /** `paints`: usize */
        public long paints() { return json.optLong("paints"); }
        /** `glyphs`: usize */
        public long glyphs() { return json.optLong("glyphs"); }
        /** `vectorElements`: usize */
        public long vectorElements() { return json.optLong("vectorElements"); }
        /** `layers`: usize */
        public long layers() { return json.optLong("layers"); }
        /** `backdrops`: usize */
        public long backdrops() { return json.optLong("backdrops"); }
        /** `shadows`: usize */
        public long shadows() { return json.optLong("shadows"); }
        /** `images`: usize */
        public long images() { return json.optLong("images"); }
        /** `imagePixels`: u64 */
        public long imagePixels() { return json.optLong("imagePixels"); }
        /** `outlineGlyphs`: usize */
        public long outlineGlyphs() { return json.optLong("outlineGlyphs"); }
    }

    public static final class FeedbackStyle {
        public final JSONObject json;
        public FeedbackStyle(JSONObject json) { this.json = json; }
        /** `pressOverlay`: u32 */
        public long pressOverlay() { return json.optLong("pressOverlay"); }
        /** `focusRing`: u32 */
        public long focusRing() { return json.optLong("focusRing"); }
        /** `focusRingWidth`: f32 */
        public float focusRingWidth() { return (float) json.optDouble("focusRingWidth"); }
        /** `selectionHandle`: u32 */
        public long selectionHandle() { return json.optLong("selectionHandle"); }
        /** `noticeBackground`: u32 */
        public long noticeBackground() { return json.optLong("noticeBackground"); }
        /** `noticeText`: u32 */
        public long noticeText() { return json.optLong("noticeText"); }
    }

    public static final class Node {
        public final JSONObject json;
        public Node(JSONObject json) { this.json = json; }
        /** `identity`: string */
        public String identity() { return json.isNull("identity") ? null : json.optString("identity", null); }
        /** `tag`: string */
        public String tag() { return json.isNull("tag") ? null : json.optString("tag", null); }
        /** `testId`: string */
        public String testId() { return json.isNull("testId") ? null : json.optString("testId", null); }
        /** `text`: string */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(json.optJSONArray("bounds"), 1, "float"); }
        /** `visibleBounds`: f32[4] */
        public float[] visibleBounds() { return (float[]) GpuFrame.array(json.optJSONArray("visibleBounds"), 1, "float"); }
        /** `selectable`: string? */
        public String selectable() { return json.isNull("selectable") ? null : json.optString("selectable", null); }
        /** `textSelection`: InputGeometry? */
        public InputGeometry textSelection() { JSONObject o = json.optJSONObject("textSelection"); return o == null ? null : new InputGeometry(o); }
        /** `selectionRange`: u32[2]? */
        public long[] selectionRange() { return (long[]) GpuFrame.array(json.optJSONArray("selectionRange"), 1, "long"); }
        /** `hitRects`: f32[4][]? */
        public float[][] hitRects() { return (float[][]) GpuFrame.array(json.optJSONArray("hitRects"), 2, "float"); }
        /** `clips`: Clip[]? */
        public Clip[] clips() { return (Clip[]) GpuFrame.array(json.optJSONArray("clips"), 1, "Clip"); }
        /** `scroll`: Scroll? */
        public Scroll scroll() { JSONObject o = json.optJSONObject("scroll"); return o == null ? null : new Scroll(o); }
        /** `onClick`: u64? */
        public Long onClick() { if (json.isNull("onClick")) return null; return json.optLong("onClick"); }
        /** `checked`: bool? */
        public Boolean checked() { if (json.isNull("checked")) return null; return json.optBoolean("checked"); }
        /** `mixed`: bool? */
        public Boolean mixed() { if (json.isNull("mixed")) return null; return json.optBoolean("mixed"); }
        /** `range`: Slider? */
        public Slider range() { JSONObject o = json.optJSONObject("range"); return o == null ? null : new Slider(o); }
        /** `scrollParent`: string? */
        public String scrollParent() { return json.isNull("scrollParent") ? null : json.optString("scrollParent", null); }
        /** `accessibilityLabel`: string? */
        public String accessibilityLabel() { return json.isNull("accessibilityLabel") ? null : json.optString("accessibilityLabel", null); }
        /** `accessibilityHidden`: bool? */
        public Boolean accessibilityHidden() { if (json.isNull("accessibilityHidden")) return null; return json.optBoolean("accessibilityHidden"); }
        /** `role`: string? */
        public String role() { return json.isNull("role") ? null : json.optString("role", null); }
        /** `headingLevel`: u8? */
        public Long headingLevel() { if (json.isNull("headingLevel")) return null; return json.optLong("headingLevel"); }
        /** `ariaLevel`: u8? */
        public Long ariaLevel() { if (json.isNull("ariaLevel")) return null; return json.optLong("ariaLevel"); }
        /** `ariaCurrent`: string? */
        public String ariaCurrent() { return json.isNull("ariaCurrent") ? null : json.optString("ariaCurrent", null); }
        /** `liveRegion`: string? */
        public String liveRegion() { return json.isNull("liveRegion") ? null : json.optString("liveRegion", null); }
        /** `select`: Select? */
        public Select select() { JSONObject o = json.optJSONObject("select"); return o == null ? null : new Select(o); }
        /** `buttonContent`: string? */
        public String buttonContent() { return json.isNull("buttonContent") ? null : json.optString("buttonContent", null); }
        /** `radii`: f32[2][4]? */
        public float[][] radii() { return (float[][]) GpuFrame.array(json.optJSONArray("radii"), 2, "float"); }
        /** `radius`: f32 */
        public float radius() { return (float) json.optDouble("radius"); }
        /** `contentClip`: Clip? */
        public Clip contentClip() { JSONObject o = json.optJSONObject("contentClip"); return o == null ? null : new Clip(o); }
        /** `controlBounds`: f32[4]? */
        public float[] controlBounds() { return (float[]) GpuFrame.array(json.optJSONArray("controlBounds"), 1, "float"); }
        /** `input`: Input? */
        public Input input() { JSONObject o = json.optJSONObject("input"); return o == null ? null : new Input(o); }
        /** `clipsChildren`: bool? */
        public Boolean clipsChildren() { if (json.isNull("clipsChildren")) return null; return json.optBoolean("clipsChildren"); }
        /** `pressedStyle`: bool? */
        public Boolean pressedStyle() { if (json.isNull("pressedStyle")) return null; return json.optBoolean("pressedStyle"); }
        /** `focusStyle`: bool? */
        public Boolean focusStyle() { if (json.isNull("focusStyle")) return null; return json.optBoolean("focusStyle"); }
        /** `order`: u32 */
        public long order() { return json.optLong("order"); }
    }

    public static final class Clip {
        public final JSONObject json;
        public Clip(JSONObject json) { this.json = json; }
        /** `radii`: f32[2][4]? */
        public float[][] radii() { return (float[][]) GpuFrame.array(json.optJSONArray("radii"), 2, "float"); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(json.optJSONArray("bounds"), 1, "float"); }
        /** `radius`: f32 */
        public float radius() { return (float) json.optDouble("radius"); }
        /** `transform`: f64[6]? */
        public double[] transform() { return (double[]) GpuFrame.array(json.optJSONArray("transform"), 1, "double"); }
    }

    public static final class Scroll {
        public final JSONObject json;
        public Scroll(JSONObject json) { this.json = json; }
        /** `rtl`: bool? */
        public Boolean rtl() { if (json.isNull("rtl")) return null; return json.optBoolean("rtl"); }
        /** `contain`: bool? */
        public Boolean contain() { if (json.isNull("contain")) return null; return json.optBoolean("contain"); }
        /** `axis`: ScrollAxis */
        public String axis() { return json.isNull("axis") ? null : json.optString("axis", null); }
        /** `id`: string */
        public String id() { return json.isNull("id") ? null : json.optString("id", null); }
        /** `parent`: string? */
        public String parent() { return json.isNull("parent") ? null : json.optString("parent", null); }
        /** `offset`: f32 */
        public float offset() { return (float) json.optDouble("offset"); }
        /** `maxOffset`: f32 */
        public float maxOffset() { return (float) json.optDouble("maxOffset"); }
    }

    public static final class InputGeometry {
        public final JSONObject json;
        public InputGeometry(JSONObject json) { this.json = json; }
        /** `anchor`: f32[4] */
        public float[] anchor() { return (float[]) GpuFrame.array(json.optJSONArray("anchor"), 1, "float"); }
        /** `caret`: f32[4] */
        public float[] caret() { return (float[]) GpuFrame.array(json.optJSONArray("caret"), 1, "float"); }
        /** `contentBounds`: f32[4] */
        public float[] contentBounds() { return (float[]) GpuFrame.array(json.optJSONArray("contentBounds"), 1, "float"); }
        /** `selection`: f32[4][] */
        public float[][] selection() { return (float[][]) GpuFrame.array(json.optJSONArray("selection"), 2, "float"); }
        /** `composition`: f32[4][] */
        public float[][] composition() { return (float[][]) GpuFrame.array(json.optJSONArray("composition"), 2, "float"); }
    }

    public static final class Slider {
        public final JSONObject json;
        public Slider(JSONObject json) { this.json = json; }
        /** `min`: f64 */
        public double min() { return json.optDouble("min"); }
        /** `max`: f64 */
        public double max() { return json.optDouble("max"); }
        /** `step`: f64 */
        public double step() { return json.optDouble("step"); }
        /** `value`: f64 */
        public double value() { return json.optDouble("value"); }
        /** `inset`: f32[2] */
        public float[] inset() { return (float[]) GpuFrame.array(json.optJSONArray("inset"), 1, "float"); }
        /** `enabled`: bool */
        public boolean enabled() { return json.optBoolean("enabled"); }
        /** `onChange`: u64? */
        public Long onChange() { if (json.isNull("onChange")) return null; return json.optLong("onChange"); }
        /** `secondary`: f64? */
        public Double secondary() { if (json.isNull("secondary")) return null; return json.optDouble("secondary"); }
        /** `text`: string? */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
    }

    public static final class Select {
        public final JSONObject json;
        public Select(JSONObject json) { this.json = json; }
        /** `options`: SelectOption[] */
        public SelectOption[] options() { return (SelectOption[]) GpuFrame.array(json.optJSONArray("options"), 1, "SelectOption"); }
        /** `selected`: usize? */
        public Long selected() { if (json.isNull("selected")) return null; return json.optLong("selected"); }
        /** `onSelect`: u64? */
        public Long onSelect() { if (json.isNull("onSelect")) return null; return json.optLong("onSelect"); }
    }

    public static final class SelectOption {
        public final JSONObject json;
        public SelectOption(JSONObject json) { this.json = json; }
        /** `value`: string */
        public String value() { return json.isNull("value") ? null : json.optString("value", null); }
        /** `label`: string */
        public String label() { return json.isNull("label") ? null : json.optString("label", null); }
        /** `enabled`: bool */
        public boolean enabled() { return json.optBoolean("enabled"); }
        /** `group`: string? */
        public String group() { return json.isNull("group") ? null : json.optString("group", null); }
    }

    public static final class Input {
        public final JSONObject json;
        public Input(JSONObject json) { this.json = json; }
        /** `value`: string */
        public String value() { return json.isNull("value") ? null : json.optString("value", null); }
        /** `placeholder`: string */
        public String placeholder() { return json.isNull("placeholder") ? null : json.optString("placeholder", null); }
        /** `secure`: bool */
        public boolean secure() { return json.optBoolean("secure"); }
        /** `keyboard`: string */
        public String keyboard() { return json.isNull("keyboard") ? null : json.optString("keyboard", null); }
        /** `autoFocus`: bool */
        public boolean autoFocus() { return json.optBoolean("autoFocus"); }
        /** `submitOnEnter`: bool */
        public boolean submitOnEnter() { return json.optBoolean("submitOnEnter"); }
        /** `enabled`: bool */
        public boolean enabled() { return json.optBoolean("enabled"); }
        /** `onInput`: u64? */
        public Long onInput() { if (json.isNull("onInput")) return null; return json.optLong("onInput"); }
        /** `onSubmit`: u64? */
        public Long onSubmit() { if (json.isNull("onSubmit")) return null; return json.optLong("onSubmit"); }
        /** `onPaste`: u64? */
        public Long onPaste() { if (json.isNull("onPaste")) return null; return json.optLong("onPaste"); }
        /** `maxLength`: u32? */
        public Long maxLength() { if (json.isNull("maxLength")) return null; return json.optLong("maxLength"); }
        /** `autoComplete`: string? */
        public String autoComplete() { return json.isNull("autoComplete") ? null : json.optString("autoComplete", null); }
        /** `enterKeyHint`: string? */
        public String enterKeyHint() { return json.isNull("enterKeyHint") ? null : json.optString("enterKeyHint", null); }
        /** `autoCapitalize`: string? */
        public String autoCapitalize() { return json.isNull("autoCapitalize") ? null : json.optString("autoCapitalize", null); }
        /** `spellCheck`: bool? */
        public Boolean spellCheck() { if (json.isNull("spellCheck")) return null; return json.optBoolean("spellCheck"); }
        /** `min`: any? */
        public Object min() { return json.isNull("min") ? null : json.opt("min"); }
        /** `max`: any? */
        public Object max() { return json.isNull("max") ? null : json.opt("max"); }
        /** `step`: f64? */
        public Double step() { if (json.isNull("step")) return null; return json.optDouble("step"); }
        /** `readOnly`: bool? */
        public Boolean readOnly() { if (json.isNull("readOnly")) return null; return json.optBoolean("readOnly"); }
        /** `picker`: string? */
        public String picker() { return json.isNull("picker") ? null : json.optString("picker", null); }
        /** `edit`: Edit? */
        public Edit edit() { JSONObject o = json.optJSONObject("edit"); return o == null ? null : new Edit(o); }
        /** `editToken`: u64? */
        public Long editToken() { if (json.isNull("editToken")) return null; return json.optLong("editToken"); }
        /** `geometry`: InputGeometry? */
        public InputGeometry geometry() { JSONObject o = json.optJSONObject("geometry"); return o == null ? null : new InputGeometry(o); }
        /** `scrollOffset`: f32[2] */
        public float[] scrollOffset() { return (float[]) GpuFrame.array(json.optJSONArray("scrollOffset"), 1, "float"); }
        /** `ime`: Ime */
        public Ime ime() { JSONObject o = json.optJSONObject("ime"); return o == null ? null : new Ime(o); }
        /** `raiseKeyboard`: bool */
        public boolean raiseKeyboard() { return json.optBoolean("raiseKeyboard"); }
    }

    public static final class Edit {
        public final JSONObject json;
        public Edit(JSONObject json) { this.json = json; }
        /** `text`: string */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `selection`: u32[2] */
        public long[] selection() { return (long[]) GpuFrame.array(json.optJSONArray("selection"), 1, "long"); }
        /** `composition`: u32[2]? */
        public long[] composition() { return (long[]) GpuFrame.array(json.optJSONArray("composition"), 1, "long"); }
        /** `focused`: bool */
        public boolean focused() { return json.optBoolean("focused"); }
        /** `canUndo`: bool */
        public boolean canUndo() { return json.optBoolean("canUndo"); }
        /** `canRedo`: bool */
        public boolean canRedo() { return json.optBoolean("canRedo"); }
    }

    public static final class Ime {
        public final JSONObject json;
        public Ime(JSONObject json) { this.json = json; }
        /** `keyboard`: Keyboard */
        public String keyboard() { return json.isNull("keyboard") ? null : json.optString("keyboard", null); }
        /** `secure`: bool */
        public boolean secure() { return json.optBoolean("secure"); }
        /** `multiline`: bool */
        public boolean multiline() { return json.optBoolean("multiline"); }
        /** `capitalize`: Capitalize */
        public String capitalize() { return json.isNull("capitalize") ? null : json.optString("capitalize", null); }
        /** `suggestions`: bool */
        public boolean suggestions() { return json.optBoolean("suggestions"); }
        /** `returnKey`: ReturnKey */
        public String returnKey() { return json.isNull("returnKey") ? null : json.optString("returnKey", null); }
        /** `returnInsertsNewline`: bool */
        public boolean returnInsertsNewline() { return json.optBoolean("returnInsertsNewline"); }
        /** `hideOnSubmit`: bool */
        public boolean hideOnSubmit() { return json.optBoolean("hideOnSubmit"); }
        /** `picker`: PickerKind? */
        public String picker() { return json.isNull("picker") ? null : json.optString("picker", null); }
        /** `autoComplete`: string? */
        public String autoComplete() { return json.isNull("autoComplete") ? null : json.optString("autoComplete", null); }
        /** `maxLength`: u32? */
        public Long maxLength() { if (json.isNull("maxLength")) return null; return json.optLong("maxLength"); }
    }

    public static final class SemanticNode {
        public final JSONObject json;
        public SemanticNode(JSONObject json) { this.json = json; }
        /** `id`: u32 */
        public long id() { return json.optLong("id"); }
        /** `index`: usize */
        public long index() { return json.optLong("index"); }
        /** `role`: string */
        public String role() { return json.isNull("role") ? null : json.optString("role", null); }
        /** `name`: string */
        public String name() { return json.isNull("name") ? null : json.optString("name", null); }
        /** `text`: string */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `testId`: string */
        public String testId() { return json.isNull("testId") ? null : json.optString("testId", null); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(json.optJSONArray("bounds"), 1, "float"); }
        /** `visible`: bool */
        public boolean visible() { return json.optBoolean("visible"); }
        /** `enabled`: bool */
        public boolean enabled() { return json.optBoolean("enabled"); }
        /** `focusable`: bool */
        public boolean focusable() { return json.optBoolean("focusable"); }
        /** `clickable`: bool */
        public boolean clickable() { return json.optBoolean("clickable"); }
        /** `focused`: bool */
        public boolean focused() { return json.optBoolean("focused"); }
        /** `checked`: bool? */
        public Boolean checked() { if (json.isNull("checked")) return null; return json.optBoolean("checked"); }
        /** `mixed`: bool? */
        public Boolean mixed() { if (json.isNull("mixed")) return null; return json.optBoolean("mixed"); }
        /** `scrollable`: bool */
        public boolean scrollable() { return json.optBoolean("scrollable"); }
        /** `range`: SemanticRange? */
        public SemanticRange range() { JSONObject o = json.optJSONObject("range"); return o == null ? null : new SemanticRange(o); }
        /** `textField`: TextField? */
        public TextField textField() { JSONObject o = json.optJSONObject("textField"); return o == null ? null : new TextField(o); }
        /** `parent`: u32? */
        public Long parent() { if (json.isNull("parent")) return null; return json.optLong("parent"); }
        /** `children`: u32[] */
        public long[] children() { return (long[]) GpuFrame.array(json.optJSONArray("children"), 1, "long"); }
        /** `position`: usize[2]? */
        public long[] position() { return (long[]) GpuFrame.array(json.optJSONArray("position"), 1, "long"); }
        /** `actions`: SemanticAction[] */
        public SemanticAction[] actions() { return (SemanticAction[]) GpuFrame.array(json.optJSONArray("actions"), 1, "SemanticAction"); }
        /** `headingLevel`: u8? */
        public Long headingLevel() { if (json.isNull("headingLevel")) return null; return json.optLong("headingLevel"); }
        /** `level`: u8? */
        public Long level() { if (json.isNull("level")) return null; return json.optLong("level"); }
        /** `current`: string? */
        public String current() { return json.isNull("current") ? null : json.optString("current", null); }
        /** `liveRegion`: string? */
        public String liveRegion() { return json.isNull("liveRegion") ? null : json.optString("liveRegion", null); }
        /** `textSelection`: u32[2]? */
        public long[] textSelection() { return (long[]) GpuFrame.array(json.optJSONArray("textSelection"), 1, "long"); }
        /** `pressed`: bool? */
        public Boolean pressed() { if (json.isNull("pressed")) return null; return json.optBoolean("pressed"); }
        /** `selected`: bool? */
        public Boolean selected() { if (json.isNull("selected")) return null; return json.optBoolean("selected"); }
        /** `expanded`: bool? */
        public Boolean expanded() { if (json.isNull("expanded")) return null; return json.optBoolean("expanded"); }
        /** `busy`: bool? */
        public Boolean busy() { if (json.isNull("busy")) return null; return json.optBoolean("busy"); }
        /** `value`: string? */
        public String value() { return json.isNull("value") ? null : json.optString("value", null); }
        /** `scroll`: ScrollPosition? */
        public ScrollPosition scroll() { JSONObject o = json.optJSONObject("scroll"); return o == null ? null : new ScrollPosition(o); }
        /** `description`: string? */
        public String description() { return json.isNull("description") ? null : json.optString("description", null); }
        /** `invalid`: bool? */
        public Boolean invalid() { if (json.isNull("invalid")) return null; return json.optBoolean("invalid"); }
        /** `required`: bool? */
        public Boolean required() { if (json.isNull("required")) return null; return json.optBoolean("required"); }
        /** `controls`: u32[]? */
        public long[] controls() { return (long[]) GpuFrame.array(json.optJSONArray("controls"), 1, "long"); }
        /** `autocomplete`: string? */
        public String autocomplete() { return json.isNull("autocomplete") ? null : json.optString("autocomplete", null); }
        /** `sort`: string? */
        public String sort() { return json.isNull("sort") ? null : json.optString("sort", null); }
        /** `readOnly`: bool? */
        public Boolean readOnly() { if (json.isNull("readOnly")) return null; return json.optBoolean("readOnly"); }
    }

    public static final class SemanticRange {
        public final JSONObject json;
        public SemanticRange(JSONObject json) { this.json = json; }
        /** `min`: f64 */
        public double min() { return json.optDouble("min"); }
        /** `max`: f64 */
        public double max() { return json.optDouble("max"); }
        /** `value`: f64 */
        public double value() { return json.optDouble("value"); }
    }

    public static final class TextField {
        public final JSONObject json;
        public TextField(JSONObject json) { this.json = json; }
        /** `text`: string */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `hint`: string */
        public String hint() { return json.isNull("hint") ? null : json.optString("hint", null); }
        /** `secure`: bool */
        public boolean secure() { return json.optBoolean("secure"); }
        /** `multiline`: bool */
        public boolean multiline() { return json.optBoolean("multiline"); }
        /** `selection`: u32[2]? */
        public long[] selection() { return (long[]) GpuFrame.array(json.optJSONArray("selection"), 1, "long"); }
    }

    public static final class ScrollPosition {
        public final JSONObject json;
        public ScrollPosition(JSONObject json) { this.json = json; }
        /** `offset`: f32 */
        public float offset() { return (float) json.optDouble("offset"); }
        /** `maxOffset`: f32 */
        public float maxOffset() { return (float) json.optDouble("maxOffset"); }
        /** `horizontal`: bool */
        public boolean horizontal() { return json.optBoolean("horizontal"); }
    }

    public static final class SemanticAction {
        public final JSONObject json;
        public SemanticAction(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return json.isNull("kind") ? null : json.optString("kind", null); }
        /** `index`: usize? */
        public Long index() { if (json.isNull("index")) return null; return json.optLong("index"); }
        /** `label`: string? */
        public String label() { return json.isNull("label") ? null : json.optString("label", null); }
    }

    public static final class AutomationRequest {
        public final JSONObject json;
        public AutomationRequest(JSONObject json) { this.json = json; }
        /** `op`: string */
        public String op() { return json.isNull("op") ? null : json.optString("op", null); }
        /** `css`: string? */
        public String css() { return json.isNull("css") ? null : json.optString("css", null); }
        /** `index`: usize? */
        public Long index() { if (json.isNull("index")) return null; return json.optLong("index"); }
        /** `all`: bool? */
        public Boolean all() { if (json.isNull("all")) return null; return json.optBoolean("all"); }
        /** `maxText`: usize? */
        public Long maxText() { if (json.isNull("maxText")) return null; return json.optLong("maxText"); }
        /** `action`: AutomationAction? */
        public AutomationAction action() { JSONObject o = json.optJSONObject("action"); return o == null ? null : new AutomationAction(o); }
        /** `windowMs`: u64? */
        public Long windowMs() { if (json.isNull("windowMs")) return null; return json.optLong("windowMs"); }
        /** `on`: bool? */
        public Boolean on() { if (json.isNull("on")) return null; return json.optBoolean("on"); }
        /** `name`: string? */
        public String name() { return json.isNull("name") ? null : json.optString("name", null); }
        /** `args`: any? */
        public Object args() { return json.isNull("args") ? null : json.opt("args"); }
        /** `call`: u64? */
        public Long call() { if (json.isNull("call")) return null; return json.optLong("call"); }
    }

    public static final class InputRequest {
        public final JSONObject json;
        public InputRequest(JSONObject json) { this.json = json; }
        /** `op`: string */
        public String op() { return json.isNull("op") ? null : json.optString("op", null); }
        /** `identity`: string? */
        public String identity() { return json.isNull("identity") ? null : json.optString("identity", null); }
        /** `generation`: u64? */
        public Long generation() { if (json.isNull("generation")) return null; return json.optLong("generation"); }
        /** `token`: u64? */
        public Long token() { if (json.isNull("token")) return null; return json.optLong("token"); }
        /** `point`: f32[2]? */
        public float[] point() { return (float[]) GpuFrame.array(json.optJSONArray("point"), 1, "float"); }
        /** `edge`: i64[2]? */
        public long[] edge() { return (long[]) GpuFrame.array(json.optJSONArray("edge"), 1, "long"); }
        /** `word`: bool? */
        public Boolean word() { if (json.isNull("word")) return null; return json.optBoolean("word"); }
        /** `edits`: InputEdit[]? */
        public InputEdit[] edits() { return (InputEdit[]) GpuFrame.array(json.optJSONArray("edits"), 1, "InputEdit"); }
        /** `submit`: bool? */
        public Boolean submit() { if (json.isNull("submit")) return null; return json.optBoolean("submit"); }
        /** `text`: string? */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `html`: string? */
        public String html() { return json.isNull("html") ? null : json.optString("html", null); }
        /** `plain`: bool? */
        public Boolean plain() { if (json.isNull("plain")) return null; return json.optBoolean("plain"); }
        /** `files`: HostFile[]? */
        public HostFile[] files() { return (HostFile[]) GpuFrame.array(json.optJSONArray("files"), 1, "HostFile"); }
        /** `omitted`: string[]? */
        public String[] omitted() { return (String[]) GpuFrame.array(json.optJSONArray("omitted"), 1, "String"); }
        /** A `dragHitTest` InputRequest. */
        public static JSONObject dragHitTest(String identity, long generation, long token, float[] point, long[] edge) { return GpuFrame.message("op", "dragHitTest", "identity", identity, "generation", generation, "token", token, "point", point, "edge", edge); }
        /** A `hitTest` InputRequest. */
        public static JSONObject hitTest(String identity, long generation, float[] point, boolean word) { return GpuFrame.message("op", "hitTest", "identity", identity, "generation", generation, "point", point, "word", word); }
        /** A `focus` InputRequest. */
        public static JSONObject focus(String identity, long generation) { return GpuFrame.message("op", "focus", "identity", identity, "generation", generation); }
        /** A `query` InputRequest. */
        public static JSONObject query(String identity, long token) { return GpuFrame.message("op", "query", "identity", identity, "token", token); }
        /** A `blur` InputRequest. */
        public static JSONObject blur(String identity, long token) { return GpuFrame.message("op", "blur", "identity", identity, "token", token); }
        /** A `edit` InputRequest. */
        public static JSONObject edit(String identity, long token, JSONObject[] edits, boolean submit) { return GpuFrame.message("op", "edit", "identity", identity, "token", token, "edits", edits, "submit", submit); }
        /** A `paste` InputRequest. */
        public static JSONObject paste(String identity, long token, String text, String html, boolean plain, JSONObject[] files, String[] omitted) { return GpuFrame.message("op", "paste", "identity", identity, "token", token, "text", text, "html", html, "plain", plain, "files", files, "omitted", omitted); }
    }

    public static final class HostFile {
        public final JSONObject json;
        public HostFile(JSONObject json) { this.json = json; }
        /** `path`: string */
        public String path() { return json.isNull("path") ? null : json.optString("path", null); }
        /** `type`: string */
        public String type() { return json.isNull("type") ? null : json.optString("type", null); }
        /** `name`: string? */
        public String name() { return json.isNull("name") ? null : json.optString("name", null); }
        /** `size`: u64 */
        public long size() { return json.optLong("size"); }
    }

    public static final class FileDrop {
        public final JSONObject json;
        public FileDrop(JSONObject json) { this.json = json; }
        /** `files`: HostFile[] */
        public HostFile[] files() { return (HostFile[]) GpuFrame.array(json.optJSONArray("files"), 1, "HostFile"); }
        /** `omitted`: string[]? */
        public String[] omitted() { return (String[]) GpuFrame.array(json.optJSONArray("omitted"), 1, "String"); }
    }

    public static final class InputEdit {
        public final JSONObject json;
        public InputEdit(JSONObject json) { this.json = json; }
        /** `op`: string */
        public String op() { return json.isNull("op") ? null : json.optString("op", null); }
        /** `anchor`: u32? */
        public Long anchor() { if (json.isNull("anchor")) return null; return json.optLong("anchor"); }
        /** `focus`: u32? */
        public Long focus() { if (json.isNull("focus")) return null; return json.optLong("focus"); }
        /** `start`: u32? */
        public Long start() { if (json.isNull("start")) return null; return json.optLong("start"); }
        /** `end`: u32? */
        public Long end() { if (json.isNull("end")) return null; return json.optLong("end"); }
        /** `text`: string? */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `cursor`: i64? */
        public Long cursor() { if (json.isNull("cursor")) return null; return json.optLong("cursor"); }
        /** `composing`: bool? */
        public Boolean composing() { if (json.isNull("composing")) return null; return json.optBoolean("composing"); }
        /** `before`: u32? */
        public Long before() { if (json.isNull("before")) return null; return json.optLong("before"); }
        /** `after`: u32? */
        public Long after() { if (json.isNull("after")) return null; return json.optLong("after"); }
        /** `codePoints`: bool? */
        public Boolean codePoints() { if (json.isNull("codePoints")) return null; return json.optBoolean("codePoints"); }
        /** A `selection` InputEdit. */
        public static JSONObject selection(long anchor, long focus) { return GpuFrame.message("op", "selection", "anchor", anchor, "focus", focus); }
        /** A `composition` InputEdit. */
        public static JSONObject composition(long start, long end) { return GpuFrame.message("op", "composition", "start", start, "end", end); }
        /** A `replace` InputEdit. */
        public static JSONObject replace(String text, long cursor, boolean composing) { return GpuFrame.message("op", "replace", "text", text, "cursor", cursor, "composing", composing); }
        /** A `selectAll` InputEdit. */
        public static JSONObject selectAll() { return GpuFrame.message("op", "selectAll"); }
        /** A `finishComposition` InputEdit. */
        public static JSONObject finishComposition() { return GpuFrame.message("op", "finishComposition"); }
        /** A `undo` InputEdit. */
        public static JSONObject undo() { return GpuFrame.message("op", "undo"); }
        /** A `redo` InputEdit. */
        public static JSONObject redo() { return GpuFrame.message("op", "redo"); }
        /** A `deleteSurrounding` InputEdit. */
        public static JSONObject deleteSurrounding(long before, long after, boolean codePoints) { return GpuFrame.message("op", "deleteSurrounding", "before", before, "after", after, "codePoints", codePoints); }
    }

    public static final class AutomationCall {
        public final JSONObject json;
        public AutomationCall(JSONObject json) { this.json = json; }
        /** `call`: u64 */
        public long call() { return json.optLong("call"); }
    }

    public static final class AutomationResult {
        public final JSONObject json;
        public AutomationResult(JSONObject json) { this.json = json; }
        /** `done`: bool */
        public boolean done() { return json.optBoolean("done"); }
        /** `value`: any? */
        public Object value() { return json.isNull("value") ? null : json.opt("value"); }
    }

    public static final class AutomationAction {
        public final JSONObject json;
        public AutomationAction(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return json.isNull("kind") ? null : json.optString("kind", null); }
        /** `force`: bool? */
        public Boolean force() { if (json.isNull("force")) return null; return json.optBoolean("force"); }
        /** `text`: string? */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `key`: string? */
        public String key() { return json.isNull("key") ? null : json.optString("key", null); }
        /** `value`: string? */
        public String value() { return json.isNull("value") ? null : json.optString("value", null); }
        /** `name`: string? */
        public String name() { return json.isNull("name") ? null : json.optString("name", null); }
    }

    public static final class AutomationElement {
        public final JSONObject json;
        public AutomationElement(JSONObject json) { this.json = json; }
        /** `exists`: bool */
        public boolean exists() { return json.optBoolean("exists"); }
        /** `renderer`: string */
        public String renderer() { return json.isNull("renderer") ? null : json.optString("renderer", null); }
        /** `ref`: string? */
        public String ref() { return json.isNull("ref") ? null : json.optString("ref", null); }
        /** `index`: usize */
        public long index() { return json.optLong("index"); }
        /** `count`: usize */
        public long count() { return json.optLong("count"); }
        /** `tag`: string? */
        public String tag() { return json.isNull("tag") ? null : json.optString("tag", null); }
        /** `type`: string? */
        public String type() { return json.isNull("type") ? null : json.optString("type", null); }
        /** `id`: string? */
        public String id() { return json.isNull("id") ? null : json.optString("id", null); }
        /** `name`: string? */
        public String name() { return json.isNull("name") ? null : json.optString("name", null); }
        /** `role`: string? */
        public String role() { return json.isNull("role") ? null : json.optString("role", null); }
        /** `ariaLabel`: string? */
        public String ariaLabel() { return json.isNull("ariaLabel") ? null : json.optString("ariaLabel", null); }
        /** `placeholder`: string? */
        public String placeholder() { return json.isNull("placeholder") ? null : json.optString("placeholder", null); }
        /** `visible`: bool */
        public boolean visible() { return json.optBoolean("visible"); }
        /** `inViewport`: bool */
        public boolean inViewport() { return json.optBoolean("inViewport"); }
        /** `enabled`: bool */
        public boolean enabled() { return json.optBoolean("enabled"); }
        /** `editable`: bool */
        public boolean editable() { return json.optBoolean("editable"); }
        /** `focused`: bool? */
        public Boolean focused() { if (json.isNull("focused")) return null; return json.optBoolean("focused"); }
        /** `checked`: bool? */
        public Boolean checked() { if (json.isNull("checked")) return null; return json.optBoolean("checked"); }
        /** `pressed`: bool? */
        public Boolean pressed() { if (json.isNull("pressed")) return null; return json.optBoolean("pressed"); }
        /** `selected`: bool? */
        public Boolean selected() { if (json.isNull("selected")) return null; return json.optBoolean("selected"); }
        /** `expanded`: bool? */
        public Boolean expanded() { if (json.isNull("expanded")) return null; return json.optBoolean("expanded"); }
        /** `busy`: bool? */
        public Boolean busy() { if (json.isNull("busy")) return null; return json.optBoolean("busy"); }
        /** `text`: string? */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `textTruncated`: bool? */
        public Boolean textTruncated() { if (json.isNull("textTruncated")) return null; return json.optBoolean("textTruncated"); }
        /** `value`: string? */
        public String value() { return json.isNull("value") ? null : json.optString("value", null); }
        /** `valueTruncated`: bool? */
        public Boolean valueTruncated() { if (json.isNull("valueTruncated")) return null; return json.optBoolean("valueTruncated"); }
        /** `rect`: AutomationRect? */
        public AutomationRect rect() { JSONObject o = json.optJSONObject("rect"); return o == null ? null : new AutomationRect(o); }
        /** `visibleRect`: AutomationArea? */
        public AutomationArea visibleRect() { JSONObject o = json.optJSONObject("visibleRect"); return o == null ? null : new AutomationArea(o); }
        /** `targetRect`: AutomationArea? */
        public AutomationArea targetRect() { JSONObject o = json.optJSONObject("targetRect"); return o == null ? null : new AutomationArea(o); }
        /** `selection`: u32[2]? */
        public long[] selection() { return (long[]) GpuFrame.array(json.optJSONArray("selection"), 1, "long"); }
        /** `attributes`: any? */
        public Object attributes() { return json.isNull("attributes") ? null : json.opt("attributes"); }
        /** `resolvedStyle`: AutomationResolvedStyle? */
        public AutomationResolvedStyle resolvedStyle() { JSONObject o = json.optJSONObject("resolvedStyle"); return o == null ? null : new AutomationResolvedStyle(o); }
        /** `opacity`: f32? */
        public Float opacity() { if (json.isNull("opacity")) return null; return (float) json.optDouble("opacity"); }
        /** `sticky`: AutomationSticky? */
        public AutomationSticky sticky() { JSONObject o = json.optJSONObject("sticky"); return o == null ? null : new AutomationSticky(o); }
    }

    public static final class AutomationSticky {
        public final JSONObject json;
        public AutomationSticky(JSONObject json) { this.json = json; }
        /** `x`: string? */
        public String x() { return json.isNull("x") ? null : json.optString("x", null); }
        /** `y`: string? */
        public String y() { return json.isNull("y") ? null : json.optString("y", null); }
    }

    public static final class AutomationQueryAll {
        public final JSONObject json;
        public AutomationQueryAll(JSONObject json) { this.json = json; }
        /** `count`: usize */
        public long count() { return json.optLong("count"); }
        /** `renderer`: string */
        public String renderer() { return json.isNull("renderer") ? null : json.optString("renderer", null); }
        /** `items`: AutomationElement[] */
        public AutomationElement[] items() { return (AutomationElement[]) GpuFrame.array(json.optJSONArray("items"), 1, "AutomationElement"); }
    }

    public static final class AutomationFrame {
        public final JSONObject json;
        public AutomationFrame(JSONObject json) { this.json = json; }
        /** `renderer`: string */
        public String renderer() { return json.isNull("renderer") ? null : json.optString("renderer", null); }
        /** `page`: string */
        public String page() { return json.isNull("page") ? null : json.optString("page", null); }
        /** `commit`: u64 */
        public long commit() { return json.optLong("commit"); }
        /** `firstPresentAt`: u64? */
        public Long firstPresentAt() { if (json.isNull("firstPresentAt")) return null; return json.optLong("firstPresentAt"); }
        /** `firstPresentEpochMs`: u64? */
        public Long firstPresentEpochMs() { if (json.isNull("firstPresentEpochMs")) return null; return json.optLong("firstPresentEpochMs"); }
        /** `lastPresentAt`: u64? */
        public Long lastPresentAt() { if (json.isNull("lastPresentAt")) return null; return json.optLong("lastPresentAt"); }
        /** `lastPresentEpochMs`: u64? */
        public Long lastPresentEpochMs() { if (json.isNull("lastPresentEpochMs")) return null; return json.optLong("lastPresentEpochMs"); }
        /** `frames`: u64 */
        public long frames() { return json.optLong("frames"); }
        /** `owed`: bool */
        public boolean owed() { return json.optBoolean("owed"); }
        /** `workerQueueUs`: QueueTimes */
        public QueueTimes workerQueueUs() { JSONObject o = json.optJSONObject("workerQueueUs"); return o == null ? null : new QueueTimes(o); }
        /** `evalMs`: EvalTimes */
        public EvalTimes evalMs() { JSONObject o = json.optJSONObject("evalMs"); return o == null ? null : new EvalTimes(o); }
        /** `imageCacheBytes`: u64 */
        public long imageCacheBytes() { return json.optLong("imageCacheBytes"); }
        /** `imageCacheEntries`: usize */
        public long imageCacheEntries() { return json.optLong("imageCacheEntries"); }
        /** `animationFrames`: usize */
        public long animationFrames() { return json.optLong("animationFrames"); }
        /** `wakeups`: u64 */
        public long wakeups() { return json.optLong("wakeups"); }
        /** `reveal`: any. Raw: the reveal watchdog's diagnostics; no adapter reads it. */
        public Object reveal() { return json.isNull("reveal") ? null : json.opt("reveal"); }
        /** `hud`: bool */
        public boolean hud() { return json.optBoolean("hud"); }
        /** `nodes`: usize? */
        public Long nodes() { if (json.isNull("nodes")) return null; return json.optLong("nodes"); }
        /** `pacing`: FramePacing */
        public FramePacing pacing() { JSONObject o = json.optJSONObject("pacing"); return o == null ? null : new FramePacing(o); }
        /** `composite`: CompositeStats? */
        public CompositeStats composite() { JSONObject o = json.optJSONObject("composite"); return o == null ? null : new CompositeStats(o); }
        /** `backdropCache`: BackdropCacheStats? */
        public BackdropCacheStats backdropCache() { JSONObject o = json.optJSONObject("backdropCache"); return o == null ? null : new BackdropCacheStats(o); }
        /** `held`: u64 */
        public long held() { return json.optLong("held"); }
        /** `failure`: string? */
        public String failure() { return json.isNull("failure") ? null : json.optString("failure", null); }
        /** `stalled`: bool */
        public boolean stalled() { return json.optBoolean("stalled"); }
        /** `budget`: FrameBudget */
        public FrameBudget budget() { JSONObject o = json.optJSONObject("budget"); return o == null ? null : new FrameBudget(o); }
        /** `chromeSnapshot`: u64 */
        public long chromeSnapshot() { return json.optLong("chromeSnapshot"); }
        /** `passes`: any?. Raw: a list of composite draw records when the frame composites, else per-pass timing pairs in µs; renderer diagnostics no adapter reads. */
        public Object passes() { return json.isNull("passes") ? null : json.opt("passes"); }
        /** `pointer`: string? */
        public String pointer() { return json.isNull("pointer") ? null : json.optString("pointer", null); }
        /** `presentUs`: u64[4]? */
        public long[] presentUs() { return (long[]) GpuFrame.array(json.optJSONArray("presentUs"), 1, "long"); }
        /** `profile`: string */
        public String profile() { return json.isNull("profile") ? null : json.optString("profile", null); }
        /** `stagesMs`: StageMedians? */
        public StageMedians stagesMs() { JSONObject o = json.optJSONObject("stagesMs"); return o == null ? null : new StageMedians(o); }
        /** `transition`: TransitionMetrics? */
        public TransitionMetrics transition() { JSONObject o = json.optJSONObject("transition"); return o == null ? null : new TransitionMetrics(o); }
        /** `video`: any?. Raw: the GPU video players' diagnostics (first-frame phases, rebinds, quality switches); its shape follows the video renderer, and no adapter reads it. */
        public Object video() { return json.isNull("video") ? null : json.opt("video"); }
        /** `content`: AutomationContent? */
        public AutomationContent content() { JSONObject o = json.optJSONObject("content"); return o == null ? null : new AutomationContent(o); }
    }

    public static final class AutomationContent {
        public final JSONObject json;
        public AutomationContent(JSONObject json) { this.json = json; }
        /** `area`: AutomationArea */
        public AutomationArea area() { JSONObject o = json.optJSONObject("area"); return o == null ? null : new AutomationArea(o); }
        /** `canvas`: string */
        public String canvas() { return json.isNull("canvas") ? null : json.optString("canvas", null); }
    }

    public static final class FrameBudget {
        public final JSONObject json;
        public FrameBudget(JSONObject json) { this.json = json; }
        /** `overruns`: u64 */
        public long overruns() { return json.optLong("overruns"); }
    }

    public static final class StageMedians {
        public final JSONObject json;
        public StageMedians(JSONObject json) { this.json = json; }
        /** `frames`: usize */
        public long frames() { return json.optLong("frames"); }
        /** `total`: f64 */
        public double total() { return json.optDouble("total"); }
        /** `view`: f64 */
        public double view() { return json.optDouble("view"); }
        /** `viewEval`: f64 */
        public double viewEval() { return json.optDouble("viewEval"); }
        /** `layout`: f64 */
        public double layout() { return json.optDouble("layout"); }
        /** `text`: f64 */
        public double text() { return json.optDouble("text"); }
        /** `compose`: f64 */
        public double compose() { return json.optDouble("compose"); }
        /** `build`: f64 */
        public double build() { return json.optDouble("build"); }
        /** `viewPasses`: u64 */
        public long viewPasses() { return json.optLong("viewPasses"); }
        /** `layoutPasses`: u64 */
        public long layoutPasses() { return json.optLong("layoutPasses"); }
        /** `queue`: f64 */
        public double queue() { return json.optDouble("queue"); }
        /** `worker`: f64 */
        public double worker() { return json.optDouble("worker"); }
        /** `wait`: f64 */
        public double waitValue() { return json.optDouble("wait"); }
        /** `main`: f64 */
        public double main() { return json.optDouble("main"); }
        /** `gpuScene`: f64 */
        public double gpuScene() { return json.optDouble("gpuScene"); }
        /** `gpuEncode`: f64 */
        public double gpuEncode() { return json.optDouble("gpuEncode"); }
        /** `gpuSubmit`: f64 */
        public double gpuSubmit() { return json.optDouble("gpuSubmit"); }
        /** `gpuPresent`: f64 */
        public double gpuPresent() { return json.optDouble("gpuPresent"); }
        /** `mainWork`: f64 */
        public double mainWork() { return json.optDouble("mainWork"); }
        /** `viewPhases`: PhaseMedians? */
        public PhaseMedians viewPhases() { JSONObject o = json.optJSONObject("viewPhases"); return o == null ? null : new PhaseMedians(o); }
    }

    public static final class PhaseMedians {
        public final JSONObject json;
        public PhaseMedians(JSONObject json) { this.json = json; }
        /** `frames`: usize */
        public long frames() { return json.optLong("frames"); }
        /** `eval`: f64 */
        public double eval() { return json.optDouble("eval"); }
        /** `render`: f64 */
        public double render() { return json.optDouble("render"); }
        /** `resolve`: f64 */
        public double resolve() { return json.optDouble("resolve"); }
        /** `recall`: f64 */
        public double recall() { return json.optDouble("recall"); }
        /** `rows`: f64 */
        public double rows() { return json.optDouble("rows"); }
        /** `encode`: f64 */
        public double encode() { return json.optDouble("encode"); }
        /** `vnodes`: u64 */
        public long vnodes() { return json.optLong("vnodes"); }
    }

    public static final class TransitionMetrics {
        public final JSONObject json;
        public TransitionMetrics(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return json.isNull("kind") ? null : json.optString("kind", null); }
        /** `durationMs`: f64? */
        public Double durationMs() { if (json.isNull("durationMs")) return null; return json.optDouble("durationMs"); }
        /** `frames`: u64 */
        public long frames() { return json.optLong("frames"); }
        /** `movingFrames`: u64 */
        public long movingFrames() { return json.optLong("movingFrames"); }
        /** `firstMoveMs`: f64? */
        public Double firstMoveMs() { if (json.isNull("firstMoveMs")) return null; return json.optDouble("firstMoveMs"); }
        /** `atMs`: u64? */
        public Long atMs() { if (json.isNull("atMs")) return null; return json.optLong("atMs"); }
    }

    public static final class QueueTimes {
        public final JSONObject json;
        public QueueTimes(JSONObject json) { this.json = json; }
        /** `last`: u64 */
        public long last() { return json.optLong("last"); }
        /** `p50`: u64 */
        public long p50() { return json.optLong("p50"); }
        /** `max`: u64 */
        public long max() { return json.optLong("max"); }
    }

    public static final class CompositeStats {
        public final JSONObject json;
        public CompositeStats(JSONObject json) { this.json = json; }
        /** `draws`: u32 */
        public long draws() { return json.optLong("draws"); }
        /** `drawPixels`: u64 */
        public long drawPixels() { return json.optLong("drawPixels"); }
        /** `contentSceneUs`: u64 */
        public long contentSceneUs() { return json.optLong("contentSceneUs"); }
        /** `compositeSceneUs`: u64 */
        public long compositeSceneUs() { return json.optLong("compositeSceneUs"); }
        /** `encodeUs`: u64 */
        public long encodeUs() { return json.optLong("encodeUs"); }
        /** `submitUs`: u64 */
        public long submitUs() { return json.optLong("submitUs"); }
        /** `submits`: u32 */
        public long submits() { return json.optLong("submits"); }
        /** `clears`: u32 */
        public long clears() { return json.optLong("clears"); }
        /** `copies`: u32 */
        public long copies() { return json.optLong("copies"); }
        /** `copyPixels`: u64 */
        public long copyPixels() { return json.optLong("copyPixels"); }
        /** `backdropHits`: u32 */
        public long backdropHits() { return json.optLong("backdropHits"); }
        /** `backdropMisses`: u32 */
        public long backdropMisses() { return json.optLong("backdropMisses"); }
        /** `capturePixels`: u64 */
        public long capturePixels() { return json.optLong("capturePixels"); }
        /** `filterPixels`: u64 */
        public long filterPixels() { return json.optLong("filterPixels"); }
        /** `flattened`: u32 */
        public long flattened() { return json.optLong("flattened"); }
    }

    public static final class BackdropCacheStats {
        public final JSONObject json;
        public BackdropCacheStats(JSONObject json) { this.json = json; }
        /** `filtered`: u64 */
        public long filtered() { return json.optLong("filtered"); }
        /** `cached`: usize */
        public long cached() { return json.optLong("cached"); }
        /** `cachedBytes`: u64 */
        public long cachedBytes() { return json.optLong("cachedBytes"); }
    }

    public static final class EvalTimes {
        public final JSONObject json;
        public EvalTimes(JSONObject json) { this.json = json; }
        /** `last`: f64 */
        public double last() { return json.optDouble("last"); }
        /** `max`: f64 */
        public double max() { return json.optDouble("max"); }
    }

    public static final class FramePacing {
        public final JSONObject json;
        public FramePacing(JSONObject json) { this.json = json; }
        /** `windowMs`: u64 */
        public long windowMs() { return json.optLong("windowMs"); }
        /** `frames`: usize */
        public long frames() { return json.optLong("frames"); }
        /** `samples`: usize */
        public long samples() { return json.optLong("samples"); }
        /** `refreshMs`: f64? */
        public Double refreshMs() { if (json.isNull("refreshMs")) return null; return json.optDouble("refreshMs"); }
        /** `frameTimeMs`: Percentiles? */
        public Percentiles frameTimeMs() { JSONObject o = json.optJSONObject("frameTimeMs"); return o == null ? null : new Percentiles(o); }
        /** `fps`: f64? */
        public Double fps() { if (json.isNull("fps")) return null; return json.optDouble("fps"); }
        /** `dropped`: u64 */
        public long dropped() { return json.optLong("dropped"); }
        /** `jank`: usize */
        public long jank() { return json.optLong("jank"); }
        /** `late`: usize */
        public long late() { return json.optLong("late"); }
        /** `cpuMs`: Percentiles? */
        public Percentiles cpuMs() { JSONObject o = json.optJSONObject("cpuMs"); return o == null ? null : new Percentiles(o); }
        /** `queueMs`: Percentiles? */
        public Percentiles queueMs() { JSONObject o = json.optJSONObject("queueMs"); return o == null ? null : new Percentiles(o); }
        /** `gpuMs`: Percentiles? */
        public Percentiles gpuMs() { JSONObject o = json.optJSONObject("gpuMs"); return o == null ? null : new Percentiles(o); }
        /** `inputToPresent`: InputLatency */
        public InputLatency inputToPresent() { JSONObject o = json.optJSONObject("inputToPresent"); return o == null ? null : new InputLatency(o); }
        /** `firstPresentMs`: f64? */
        public Double firstPresentMs() { if (json.isNull("firstPresentMs")) return null; return json.optDouble("firstPresentMs"); }
        /** `firstPresentReason`: string? */
        public String firstPresentReason() { return json.isNull("firstPresentReason") ? null : json.optString("firstPresentReason", null); }
        /** `reveals`: u64 */
        public long reveals() { return json.optLong("reveals"); }
        /** `revealMs`: Percentiles? */
        public Percentiles revealMs() { JSONObject o = json.optJSONObject("revealMs"); return o == null ? null : new Percentiles(o); }
        /** `overruns`: usize */
        public long overruns() { return json.optLong("overruns"); }
    }

    public static final class Percentiles {
        public final JSONObject json;
        public Percentiles(JSONObject json) { this.json = json; }
        /** `p50`: f64 */
        public double p50() { return json.optDouble("p50"); }
        /** `p95`: f64 */
        public double p95() { return json.optDouble("p95"); }
        /** `p99`: f64 */
        public double p99() { return json.optDouble("p99"); }
        /** `max`: f64 */
        public double max() { return json.optDouble("max"); }
    }

    public static final class InputLatency {
        public final JSONObject json;
        public InputLatency(JSONObject json) { this.json = json; }
        /** `count`: usize */
        public long count() { return json.optLong("count"); }
        /** `lastMs`: f64? */
        public Double lastMs() { if (json.isNull("lastMs")) return null; return json.optDouble("lastMs"); }
        /** `ms`: Percentiles? */
        public Percentiles ms() { JSONObject o = json.optJSONObject("ms"); return o == null ? null : new Percentiles(o); }
    }

    public static final class AutomationArea {
        public final JSONObject json;
        public AutomationArea(JSONObject json) { this.json = json; }
        /** `left`: f32 */
        public float left() { return (float) json.optDouble("left"); }
        /** `top`: f32 */
        public float top() { return (float) json.optDouble("top"); }
        /** `width`: f32 */
        public float width() { return (float) json.optDouble("width"); }
        /** `height`: f32 */
        public float height() { return (float) json.optDouble("height"); }
    }

    public static final class AutomationResolvedStyle {
        public final JSONObject json;
        public AutomationResolvedStyle(JSONObject json) { this.json = json; }
        /** `radius`: f32 */
        public float radius() { return (float) json.optDouble("radius"); }
        /** `radii`: f32[2][4]? */
        public float[][] radii() { return (float[][]) GpuFrame.array(json.optJSONArray("radii"), 2, "float"); }
        /** `backgroundColor`: string? */
        public String backgroundColor() { return json.isNull("backgroundColor") ? null : json.optString("backgroundColor", null); }
        /** `color`: string? */
        public String color() { return json.isNull("color") ? null : json.optString("color", null); }
        /** `borderColor`: string? */
        public String borderColor() { return json.isNull("borderColor") ? null : json.optString("borderColor", null); }
        /** `opacity`: f32? */
        public Float opacity() { if (json.isNull("opacity")) return null; return (float) json.optDouble("opacity"); }
        /** `fontSize`: f32? */
        public Float fontSize() { if (json.isNull("fontSize")) return null; return (float) json.optDouble("fontSize"); }
        /** `fontWeight`: f32? */
        public Float fontWeight() { if (json.isNull("fontWeight")) return null; return (float) json.optDouble("fontWeight"); }
        /** `fontFamily`: string? */
        public String fontFamily() { return json.isNull("fontFamily") ? null : json.optString("fontFamily", null); }
    }

    public static final class AutomationRect {
        public final JSONObject json;
        public AutomationRect(JSONObject json) { this.json = json; }
        /** `left`: f32 */
        public float left() { return (float) json.optDouble("left"); }
        /** `top`: f32 */
        public float top() { return (float) json.optDouble("top"); }
        /** `width`: f32 */
        public float width() { return (float) json.optDouble("width"); }
        /** `height`: f32 */
        public float height() { return (float) json.optDouble("height"); }
        /** `right`: f32 */
        public float right() { return (float) json.optDouble("right"); }
        /** `bottom`: f32 */
        public float bottom() { return (float) json.optDouble("bottom"); }
        /** `centerX`: f32 */
        public float centerX() { return (float) json.optDouble("centerX"); }
        /** `centerY`: f32 */
        public float centerY() { return (float) json.optDouble("centerY"); }
        /** `viewportWidth`: f32 */
        public float viewportWidth() { return (float) json.optDouble("viewportWidth"); }
        /** `viewportHeight`: f32 */
        public float viewportHeight() { return (float) json.optDouble("viewportHeight"); }
    }

    public static final class AutomationTree {
        public final JSONObject json;
        public AutomationTree(JSONObject json) { this.json = json; }
        /** `renderer`: string */
        public String renderer() { return json.isNull("renderer") ? null : json.optString("renderer", null); }
        /** `nodes`: AutomationTreeNode[] */
        public AutomationTreeNode[] nodes() { return (AutomationTreeNode[]) GpuFrame.array(json.optJSONArray("nodes"), 1, "AutomationTreeNode"); }
    }

    public static final class AutomationTreeNode {
        public final JSONObject json;
        public AutomationTreeNode(JSONObject json) { this.json = json; }
        /** `role`: string */
        public String role() { return json.isNull("role") ? null : json.optString("role", null); }
        /** `name`: string */
        public String name() { return json.isNull("name") ? null : json.optString("name", null); }
        /** `ref`: string */
        public String ref() { return json.isNull("ref") ? null : json.optString("ref", null); }
        /** `testId`: string? */
        public String testId() { return json.isNull("testId") ? null : json.optString("testId", null); }
        /** `bounds`: f32[4] */
        public float[] bounds() { return (float[]) GpuFrame.array(json.optJSONArray("bounds"), 1, "float"); }
        /** `disabled`: bool? */
        public Boolean disabled() { if (json.isNull("disabled")) return null; return json.optBoolean("disabled"); }
        /** `focused`: bool? */
        public Boolean focused() { if (json.isNull("focused")) return null; return json.optBoolean("focused"); }
        /** `offscreen`: bool? */
        public Boolean offscreen() { if (json.isNull("offscreen")) return null; return json.optBoolean("offscreen"); }
        /** `checked`: bool? */
        public Boolean checked() { if (json.isNull("checked")) return null; return json.optBoolean("checked"); }
        /** `mixed`: bool? */
        public Boolean mixed() { if (json.isNull("mixed")) return null; return json.optBoolean("mixed"); }
        /** `pressed`: bool? */
        public Boolean pressed() { if (json.isNull("pressed")) return null; return json.optBoolean("pressed"); }
        /** `selected`: bool? */
        public Boolean selected() { if (json.isNull("selected")) return null; return json.optBoolean("selected"); }
        /** `expanded`: bool? */
        public Boolean expanded() { if (json.isNull("expanded")) return null; return json.optBoolean("expanded"); }
        /** `busy`: bool? */
        public Boolean busy() { if (json.isNull("busy")) return null; return json.optBoolean("busy"); }
        /** `invalid`: bool? */
        public Boolean invalid() { if (json.isNull("invalid")) return null; return json.optBoolean("invalid"); }
        /** `required`: bool? */
        public Boolean required() { if (json.isNull("required")) return null; return json.optBoolean("required"); }
        /** `description`: string? */
        public String description() { return json.isNull("description") ? null : json.optString("description", null); }
        /** `controls`: string[]? */
        public String[] controls() { return (String[]) GpuFrame.array(json.optJSONArray("controls"), 1, "String"); }
        /** `autocomplete`: string? */
        public String autocomplete() { return json.isNull("autocomplete") ? null : json.optString("autocomplete", null); }
        /** `inputmode`: string? */
        public String inputmode() { return json.isNull("inputmode") ? null : json.optString("inputmode", null); }
        /** `level`: u8? */
        public Long level() { if (json.isNull("level")) return null; return json.optLong("level"); }
        /** `value`: any? */
        public Object value() { return json.isNull("value") ? null : json.opt("value"); }
        /** `scroll`: f32[2]? */
        public float[] scroll() { return (float[]) GpuFrame.array(json.optJSONArray("scroll"), 1, "float"); }
        /** `children`: AutomationTreeNode[]? */
        public AutomationTreeNode[] children() { return (AutomationTreeNode[]) GpuFrame.array(json.optJSONArray("children"), 1, "AutomationTreeNode"); }
    }

    public static final class InputReply {
        public final JSONObject json;
        public InputReply(JSONObject json) { this.json = json; }
        /** `token`: u64? */
        public Long token() { if (json.isNull("token")) return null; return json.optLong("token"); }
        /** `state`: EditorState? */
        public EditorState state() { JSONObject o = json.optJSONObject("state"); return o == null ? null : new EditorState(o); }
        /** `needsViewRender`: bool? */
        public Boolean needsViewRender() { if (json.isNull("needsViewRender")) return null; return json.optBoolean("needsViewRender"); }
        /** `movedTo`: string? */
        public String movedTo() { return json.isNull("movedTo") ? null : json.optString("movedTo", null); }
        /** `selection`: u32[2]? */
        public long[] selection() { return (long[]) GpuFrame.array(json.optJSONArray("selection"), 1, "long"); }
    }

    public static final class EditorState {
        public final JSONObject json;
        public EditorState(JSONObject json) { this.json = json; }
        /** `text`: string */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
        /** `selection`: u32[2] */
        public long[] selection() { return (long[]) GpuFrame.array(json.optJSONArray("selection"), 1, "long"); }
        /** `composition`: u32[2]? */
        public long[] composition() { return (long[]) GpuFrame.array(json.optJSONArray("composition"), 1, "long"); }
        /** `focused`: bool */
        public boolean focused() { return json.optBoolean("focused"); }
        /** `canUndo`: bool */
        public boolean canUndo() { return json.optBoolean("canUndo"); }
        /** `canRedo`: bool */
        public boolean canRedo() { return json.optBoolean("canRedo"); }
    }

    public static final class CopyReply {
        public final JSONObject json;
        public CopyReply(JSONObject json) { this.json = json; }
        /** `text`: string? */
        public String text() { return json.isNull("text") ? null : json.optString("text", null); }
    }

    public static final class SemanticRoots {
        public final JSONObject json;
        public SemanticRoots(JSONObject json) { this.json = json; }
        /** `roots`: u32[] */
        public long[] roots() { return (long[]) GpuFrame.array(json.optJSONArray("roots"), 1, "long"); }
        /** `inputFocus`: u32? */
        public Long inputFocus() { if (json.isNull("inputFocus")) return null; return json.optLong("inputFocus"); }
        /** `accessibilityFocus`: u32? */
        public Long accessibilityFocus() { if (json.isNull("accessibilityFocus")) return null; return json.optLong("accessibilityFocus"); }
    }

    public static final class TextMenu {
        public final JSONObject json;
        public TextMenu(JSONObject json) { this.json = json; }
        /** `target`: TextMenuTarget */
        public TextMenuTarget target() { JSONObject o = json.optJSONObject("target"); return o == null ? null : new TextMenuTarget(o); }
        /** `anchor`: f32[4] */
        public float[] anchor() { return (float[]) GpuFrame.array(json.optJSONArray("anchor"), 1, "float"); }
        /** `actions`: MenuAction[] */
        public String[] actions() { return (String[]) GpuFrame.array(json.optJSONArray("actions"), 1, "String"); }
    }

    public static final class TextMenuTarget {
        public final JSONObject json;
        public TextMenuTarget(JSONObject json) { this.json = json; }
        /** `kind`: string */
        public String kind() { return json.isNull("kind") ? null : json.optString("kind", null); }
        /** `identity`: string? */
        public String identity() { return json.isNull("identity") ? null : json.optString("identity", null); }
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
        if (value instanceof float[]) { JSONArray out = new JSONArray(); for (float v : (float[]) value) { try { out.put((double) v); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); } } return out; }
        if (value instanceof double[]) { JSONArray out = new JSONArray(); for (double v : (double[]) value) { try { out.put(v); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); } } return out; }
        if (value instanceof long[]) { JSONArray out = new JSONArray(); for (long v : (long[]) value) out.put(v); return out; }
        if (value instanceof boolean[]) { JSONArray out = new JSONArray(); for (boolean v : (boolean[]) value) out.put(v); return out; }
        if (value instanceof Object[]) { JSONArray out = new JSONArray(); for (Object v : (Object[]) value) out.put(json(v)); return out; }
        return value;
    }

    /** A JSON list as a Java array of `element` (nested `depth` deep); null when absent. */
    static Object array(JSONArray list, int depth, String element) {
        if (list == null) return null;
        int n = list.length();
        if (depth > 1) {
            Object[] out = (Object[]) java.lang.reflect.Array.newInstance(arrayClass(element, depth - 1), n);
            for (int i = 0; i < n; i++) out[i] = array(list.optJSONArray(i), depth - 1, element);
            return out;
        }
        switch (element) {
            case "float": { float[] out = new float[n]; for (int i = 0; i < n; i++) out[i] = (float) list.optDouble(i); return out; }
            case "double": { double[] out = new double[n]; for (int i = 0; i < n; i++) out[i] = list.optDouble(i); return out; }
            case "long": { long[] out = new long[n]; for (int i = 0; i < n; i++) out[i] = list.optLong(i); return out; }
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
            case "AutomationContent": return AutomationContent.class;
            case "FrameBudget": return FrameBudget.class;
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
            case "AutomationContent": return new AutomationContent(json);
            case "FrameBudget": return new FrameBudget(json);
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
            default: throw new IllegalArgumentException(name);
        }
    }
}
