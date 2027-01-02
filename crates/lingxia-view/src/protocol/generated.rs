// Generated from contracts/view/schema.json; do not edit.
//! Wire ids are dense per ABI; native validation stays independent of the JS runtime.

pub const VIEW_ABI: u32 = 8;

/// Largest integer magnitude JSON frame messages carry losslessly across IEEE-754 double and signed 64-bit decoders.
pub const MAX_FRAME_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// The exact View contract: a bundle loads only on a host built from the same schema.
pub const VIEW_CONTRACT: &str = "f6f260b8a013505a";

/// `haptics(kind)`'s kinds, from Logic's `HapticKind`.
pub const HAPTIC_KINDS: &[&str] = &["selection", "short", "long"];

/// Wire tag ids.
pub mod tag {
    pub const VIEW: usize = 0;
    pub const CANVAS: usize = 1;
    pub const TEXT: usize = 2;
    pub const BUTTON: usize = 3;
    pub const WEBVIEW: usize = 4;
    pub const SCROLL: usize = 5;
    pub const LIST: usize = 6;
    pub const IMAGE: usize = 7;
    pub const INPUT: usize = 8;
    pub const TEXTAREA: usize = 9;
    pub const CHECKBOX: usize = 10;
    pub const SWITCH: usize = 11;
    pub const VIDEO: usize = 12;
    pub const SELECT: usize = 13;
    pub const LINK: usize = 14;
    pub const SLIDER: usize = 15;
    pub const SPAN: usize = 16;
    pub const PAGE: usize = 17;
    pub const VECTOR: usize = 18;
}

/// Wire field ids.
pub mod field {
    pub const WIDTH: usize = 0;
    pub const HEIGHT: usize = 1;
    pub const GAP: usize = 2;
    pub const PADDING: usize = 3;
    pub const FONT_SIZE: usize = 4;
    pub const COLOR: usize = 5;
    pub const BACKGROUND: usize = 6;
    pub const GROW: usize = 7;
    pub const ON_CLICK: usize = 8;
    pub const ENABLED: usize = 9;
    pub const RADIUS: usize = 10;
    pub const LIST_ID: usize = 11;
    pub const LIST_COUNT: usize = 12;
    pub const LIST_LEADING: usize = 13;
    pub const LIST_TRAILING: usize = 14;
    pub const LIST_ROW_INDEX: usize = 15;
    pub const LIST_ANCHOR: usize = 16;
    pub const ON_WHEEL: usize = 17;
    pub const ON_PINCH: usize = 18;
    pub const IMAGE_SRC: usize = 19;
    pub const IMAGE_FIT: usize = 20;
    pub const INPUT_VALUE: usize = 21;
    pub const PLACEHOLDER: usize = 22;
    pub const SECURE: usize = 23;
    pub const KEYBOARD: usize = 24;
    pub const AUTO_FOCUS: usize = 25;
    pub const ON_INPUT: usize = 26;
    pub const ON_SUBMIT: usize = 27;
    pub const MIN_WIDTH: usize = 28;
    pub const MIN_HEIGHT: usize = 29;
    pub const MAX_WIDTH: usize = 30;
    pub const MAX_HEIGHT: usize = 31;
    pub const SHRINK: usize = 32;
    pub const ALIGN: usize = 33;
    pub const JUSTIFY: usize = 34;
    pub const ALIGN_SELF: usize = 35;
    pub const FONT_WEIGHT: usize = 36;
    pub const LINE_HEIGHT: usize = 37;
    pub const FONT_FAMILY: usize = 38;
    pub const CHECKED: usize = 39;
    pub const ON_CHECKED_CHANGE: usize = 40;
    pub const ARIA_LABEL: usize = 41;
    pub const SLIDER_VALUE: usize = 42;
    pub const SLIDER_MIN: usize = 43;
    pub const SLIDER_MAX: usize = 44;
    pub const SLIDER_STEP: usize = 45;
    pub const ON_SLIDER_CHANGE: usize = 46;
    pub const MULTI_POINTER: usize = 47;
    pub const FONT_VARIANT_CAPS: usize = 48;
    pub const FONT_STRETCH: usize = 49;
    pub const TEXT_LINES: usize = 50;
    pub const ON_VISIBLE_CHANGE: usize = 51;
    pub const ON_PASTE: usize = 52;
    pub const INPUT_FILTER: usize = 53;
    pub const MAX_TEXT_SCALE: usize = 54;
    pub const TAB_INDEX: usize = 55;
    pub const STATE_STYLES: usize = 56;
    pub const CANVAS_DRAWING: usize = 57;
    pub const OPACITY: usize = 58;
    pub const PADDING_TOP: usize = 59;
    pub const PADDING_RIGHT: usize = 60;
    pub const PADDING_BOTTOM: usize = 61;
    pub const PADDING_LEFT: usize = 62;
    pub const WORD_BREAK: usize = 63;
    pub const OVERFLOW_WRAP: usize = 64;
    pub const BORDER_WIDTH: usize = 65;
    pub const BORDER_COLOR: usize = 66;
    pub const BORDER_TOP_WIDTH: usize = 67;
    pub const BORDER_RIGHT_WIDTH: usize = 68;
    pub const BORDER_BOTTOM_WIDTH: usize = 69;
    pub const BORDER_LEFT_WIDTH: usize = 70;
    pub const TEXT_ALIGN: usize = 71;
    pub const BACKGROUND_GRADIENT: usize = 72;
    pub const BOX_SHADOW: usize = 73;
    pub const WIDTH_PERCENT: usize = 74;
    pub const HEIGHT_PERCENT: usize = 75;
    pub const MIN_WIDTH_PERCENT: usize = 76;
    pub const MIN_HEIGHT_PERCENT: usize = 77;
    pub const MAX_WIDTH_PERCENT: usize = 78;
    pub const MAX_HEIGHT_PERCENT: usize = 79;
    pub const VECTOR_SOURCE: usize = 80;
    pub const TEXT_DECORATION_LINE: usize = 81;
    pub const HEIGHT_AUTO: usize = 82;
    pub const SUBMIT_ON_ENTER: usize = 83;
    pub const FONT_STYLE: usize = 84;
    pub const POINTER_EVENTS: usize = 85;
    pub const INERT: usize = 86;
    pub const FLEX_WRAP: usize = 87;
    pub const LETTER_SPACING: usize = 88;
    pub const RADIUS_TOP_LEFT: usize = 89;
    pub const RADIUS_TOP_RIGHT: usize = 90;
    pub const RADIUS_BOTTOM_RIGHT: usize = 91;
    pub const RADIUS_BOTTOM_LEFT: usize = 92;
    pub const POINTER_HOLD: usize = 93;
    pub const BACKDROP_BLUR: usize = 94;
    pub const BACKDROP_SATURATION: usize = 95;
    pub const PLACEHOLDER_COLOR: usize = 96;
    pub const FLEX_BASIS: usize = 97;
    pub const SCROLL_AXIS: usize = 98;
    pub const ANIMATION: usize = 99;
    pub const LIST_ITEM_KEYS: usize = 100;
    pub const FLEX_DIRECTION: usize = 101;
    pub const DISPLAY: usize = 102;
    pub const IMAGE_ALT: usize = 103;
    pub const IMAGE_RETRY_KEY: usize = 104;
    pub const ON_IMAGE_LOAD: usize = 105;
    pub const ON_IMAGE_ERROR: usize = 106;
    pub const MARGIN_TOP: usize = 107;
    pub const MARGIN_RIGHT: usize = 108;
    pub const MARGIN_BOTTOM: usize = 109;
    pub const MARGIN_LEFT: usize = 110;
    pub const POSITION: usize = 111;
    pub const INSET_TOP: usize = 112;
    pub const INSET_RIGHT: usize = 113;
    pub const INSET_BOTTOM: usize = 114;
    pub const INSET_LEFT: usize = 115;
    pub const Z_INDEX: usize = 116;
    pub const OVERFLOW: usize = 117;
    pub const ROW_GAP: usize = 118;
    pub const COLUMN_GAP: usize = 119;
    pub const TEXT_TRANSFORM: usize = 120;
    pub const WHITE_SPACE: usize = 121;
    pub const TEXT_OVERFLOW: usize = 122;
    pub const WIDTH_KEYWORD: usize = 123;
    pub const HEIGHT_KEYWORD: usize = 124;
    pub const BORDER_STYLE: usize = 125;
    pub const TRANSFORM: usize = 126;
    pub const FONT_VARIANT_NUMERIC: usize = 127;
    pub const OVERSCROLL: usize = 128;
    pub const ASPECT_RATIO: usize = 129;
    pub const MAX_WIDTH_CH: usize = 130;
    pub const GRID_TEMPLATE_COLUMNS: usize = 131;
    pub const GRID_TEMPLATE_ROWS: usize = 132;
    pub const GRID_AUTO_COLUMNS: usize = 133;
    pub const GRID_AUTO_ROWS: usize = 134;
    pub const GRID_AUTO_FLOW: usize = 135;
    pub const GRID_COLUMN: usize = 136;
    pub const GRID_ROW: usize = 137;
    pub const JUSTIFY_ITEMS: usize = 138;
    pub const JUSTIFY_SELF: usize = 139;
    pub const ALIGN_CONTENT: usize = 140;
    pub const ORDER: usize = 141;
    pub const DIRECTION: usize = 142;
    pub const MARGIN_INLINE_START: usize = 143;
    pub const MARGIN_INLINE_END: usize = 144;
    pub const PADDING_INLINE_START: usize = 145;
    pub const PADDING_INLINE_END: usize = 146;
    pub const INSET_INLINE_START: usize = 147;
    pub const INSET_INLINE_END: usize = 148;
    pub const BORDER_INLINE_START_WIDTH: usize = 149;
    pub const BORDER_INLINE_END_WIDTH: usize = 150;
    pub const RADIUS_START_START: usize = 151;
    pub const RADIUS_START_END: usize = 152;
    pub const RADIUS_END_START: usize = 153;
    pub const RADIUS_END_END: usize = 154;
    pub const ROLE: usize = 155;
    pub const HEADING_LEVEL: usize = 156;
    pub const ARIA_HIDDEN: usize = 157;
    pub const ARIA_LIVE: usize = 158;
    pub const MAX_LENGTH: usize = 159;
    pub const AUTO_COMPLETE: usize = 160;
    pub const ENTER_KEY_HINT: usize = 161;
    pub const AUTO_CAPITALIZE: usize = 162;
    pub const SPELL_CHECK: usize = 163;
    pub const INPUT_MIN: usize = 164;
    pub const INPUT_MAX: usize = 165;
    pub const INPUT_STEP: usize = 166;
    pub const TRANSITION: usize = 167;
    pub const USER_SELECT: usize = 168;
    pub const FOCUS_REQUEST: usize = 169;
    pub const ARIA_PRESSED: usize = 170;
    pub const ARIA_SELECTED: usize = 171;
    pub const ARIA_EXPANDED: usize = 172;
    pub const ARIA_BUSY: usize = 173;
    pub const SELECT_OPTIONS: usize = 174;
    pub const ON_SELECT: usize = 175;
    pub const ROWS: usize = 176;
    pub const MAX_ROWS: usize = 177;
    pub const IMAGE_PLACEHOLDER: usize = 178;
    pub const IMAGE_POSITION: usize = 179;
    pub const CHILD_SLOT: usize = 180;
    pub const DATA_ATTRIBUTES: usize = 181;
    pub const BACKGROUND_CLIP: usize = 182;
    pub const MASK_IMAGE: usize = 183;
    pub const FILTER_BLUR: usize = 184;
    pub const ANCHOR_TO: usize = 185;
    pub const SCROLL_SNAP: usize = 186;
    pub const SNAP_ALIGN: usize = 187;
    pub const TOP_LAYER: usize = 188;
    pub const ANCHOR_AREA: usize = 189;
    pub const ANCHOR_NAME: usize = 190;
    pub const DRAG: usize = 191;
    pub const ON_DRAG_EVENT: usize = 192;
    pub const DRAG_SCRIM: usize = 193;
    pub const ELEMENT_ID: usize = 194;
    pub const ARIA_ACTIONS: usize = 195;
    pub const SNAP_STOP: usize = 196;
    pub const SNAP_INDEX: usize = 197;
    pub const ON_SNAP_CHANGE: usize = 198;
    pub const VIDEO_SRC: usize = 199;
    pub const VIDEO_PLAYER: usize = 200;
    pub const VIDEO_POSTER: usize = 201;
    pub const VIDEO_PAUSED: usize = 202;
    pub const VIDEO_MUTED: usize = 203;
    pub const VIDEO_LOOP: usize = 204;
    pub const ON_VIDEO_EVENT: usize = 205;
    pub const VIDEO_SOURCES: usize = 206;
    pub const ARIA_VALUE_NOW: usize = 207;
    pub const ARIA_VALUE_MIN: usize = 208;
    pub const ARIA_VALUE_MAX: usize = 209;
    pub const ARIA_VALUE_TEXT: usize = 210;
    pub const ARIA_INVALID: usize = 211;
    pub const ARIA_REQUIRED: usize = 212;
    pub const ARIA_DESCRIBED_BY: usize = 213;
    pub const ARIA_CHECKED: usize = 214;
    pub const TRACK_STYLE: usize = 215;
    pub const RANGE_STYLE: usize = 216;
    pub const SECONDARY_STYLE: usize = 217;
    pub const THUMB_STYLE: usize = 218;
    pub const SLIDER_SECONDARY: usize = 219;
    pub const INTEREST_FOR: usize = 220;
    pub const ON_POINTER_ENTER: usize = 221;
    pub const ON_POINTER_LEAVE: usize = 222;
    pub const RING: usize = 223;
    pub const HINT: usize = 224;
    pub const ON_SLIDER_PRESS: usize = 225;
    pub const CLOSE_AFTER_MS: usize = 226;
    pub const TOUCH_TARGET: usize = 227;
    pub const MIN_WIDTH_CH: usize = 228;
    pub const WIDTH_CH: usize = 229;
    pub const DISPLAY_VALUE: usize = 230;
    pub const SIZE_TEXT: usize = 231;
    pub const ALIGN_SAFE: usize = 232;
    pub const ON_LAYOUT: usize = 233;
    pub const ON_POINTER: usize = 234;
    pub const POINTER_AXIS: usize = 235;
    pub const ON_FOCUS: usize = 236;
    pub const ON_BLUR: usize = 237;
    pub const READ_ONLY: usize = 238;
    pub const KEY_MAP: usize = 239;
    pub const ON_KEY_DOWN: usize = 240;
    pub const ARIA_ACTIVE_DESCENDANT: usize = 241;
    pub const MIXED: usize = 242;
    pub const ON_CONTEXT_MENU: usize = 243;
    pub const ON_PAGE: usize = 244;
    pub const TEXT_DECORATION_STYLE: usize = 245;
    pub const TEXT_DECORATION_COLOR: usize = 246;
    pub const SLIDER_OTHER: usize = 247;
    pub const SLIDER_THUMB: usize = 248;
    pub const WEB_SRC: usize = 249;
    pub const WEB_SESSION: usize = 250;
    pub const ON_WEB_EVENT: usize = 251;
    pub const WEB_HANDLES_DRAGS: usize = 252;
    pub const SCROLL_EDGE_ACTION: usize = 253;
    pub const ARIA_CONTROLS: usize = 254;
    pub const ARIA_AUTOCOMPLETE: usize = 255;
    pub const SCALE_REFS: usize = 256;
    pub const MIN_WIDTH_KEYWORD: usize = 257;
    pub const MIN_HEIGHT_KEYWORD: usize = 258;
    pub const MAX_WIDTH_KEYWORD: usize = 259;
    pub const MAX_HEIGHT_KEYWORD: usize = 260;
    pub const DEFAULT_VALUE: usize = 261;
    pub const MODAL: usize = 262;
    pub const BLEED: usize = 263;
    pub const PAGE_TITLE: usize = 264;
    pub const PICKER_REQUEST: usize = 265;
    pub const ARIA_LEVEL: usize = 266;
    pub const ARIA_CURRENT: usize = 267;
    pub const KEEP_FOCUS: usize = 268;
    pub const SELECTION_REQUEST: usize = 269;
    pub const ON_SELECTION_CHANGE: usize = 270;
    pub const ARIA_SORT: usize = 271;
    pub const ARIA_DISABLED: usize = 272;
    pub const INTEREST_DELAY: usize = 273;
    pub const NO_AUTO_FOCUS: usize = 274;
    pub const REPEAT: usize = 275;
    pub const VERTICAL: usize = 276;
    pub const TRACK_START: usize = 277;
    pub const DISABLED_DAYS: usize = 278;
    pub const SPOTLIGHT: usize = 279;
    pub const ON_REORDER: usize = 280;
    pub const REORDER_HANDLE: usize = 281;
    pub const ON_DROP: usize = 282;
    pub const ON_DROP_OVER: usize = 283;
    pub const MENU_TRIGGER: usize = 284;
    pub const LIST_GAPS: usize = 285;
    pub const REORDER_FIXED: usize = 286;
    pub const SHORTHAND: usize = 287;
    pub const CURSOR: usize = 288;
    pub const CURSOR_ACTIVE: usize = 289;
    pub const LINK: usize = 290;
    pub const LIST_SCROLL: usize = 291;
    pub const SOURCE_LOCATION: usize = 292;
    pub const WEB_HEARD: usize = 293;
    pub const ON_UNDO: usize = 294;
    pub const ON_REDO: usize = 295;
    pub const CAN_UNDO: usize = 296;
    pub const CAN_REDO: usize = 297;
    pub const ON_COPY: usize = 298;
    pub const ON_CUT: usize = 299;
    pub const CAN_COPY: usize = 300;
    pub const ON_SELECT_ALL: usize = 301;
    pub const GLASS: usize = 302;
    pub const GLASS_MERGE: usize = 303;
    pub const SCROLL_EDGE_EFFECT: usize = 304;
    pub const GLASS_ID: usize = 305;
    pub const GLASS_TINT: usize = 306;
    pub const ON_HELD_SPACE: usize = 307;
    pub const MIDDLE_BUTTON: usize = 308;
    pub const TEXT_WRAP: usize = 309;
    pub const TEXT_AUTOSPACE: usize = 310;
}

/// Wire state-style ids (carried inside `field::STATE_STYLES`).
pub mod state {
    pub const FOCUS: usize = 0;
    pub const FOCUS_VISIBLE: usize = 1;
    pub const PRESSED: usize = 2;
    pub const HOVER: usize = 3;
    pub const STARTING: usize = 4;
    pub const EXIT: usize = 5;
    pub const FOCUS_WITHIN: usize = 6;
    pub const GROUP_PRESSED: usize = 7;
    pub const CHECKED: usize = 8;
    pub const HAS_CHECKED: usize = 9;
    pub const SIDE_TOP: usize = 10;
    pub const SIDE_BOTTOM: usize = 11;
    pub const SIDE_START: usize = 12;
    pub const SIDE_END: usize = 13;
    pub const COUNT: usize = 14;
}

pub const TAGS: &[&str] = &["view", "canvas", "text", "button", "webview", "scroll", "list", "image", "input", "textarea", "checkbox", "switch", "video", "select", "link", "slider", "span", "page", "vector"];

pub const STATES: &[&str] = &["focus", "focusVisible", "pressed", "hover", "starting", "exit", "focusWithin", "groupPressed", "checked", "hasChecked", "sideTop", "sideBottom", "sideStart", "sideEnd"];

/// The tags each state style applies to (`None`: every tag), indexed by state id.
pub const STATE_ADMISSION: &[Option<&'static [usize]>] = &[
    Some(&[tag::INPUT, tag::TEXTAREA, tag::SELECT]),
    Some(&[tag::VIEW, tag::TEXT, tag::BUTTON, tag::LINK, tag::SCROLL, tag::LIST, tag::IMAGE, tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::VECTOR, tag::SELECT, tag::VIDEO, tag::WEBVIEW]),
    Some(&[tag::BUTTON, tag::CHECKBOX, tag::SWITCH, tag::LINK, tag::SLIDER]),
    None,
    None,
    None,
    None,
    None,
    Some(&[tag::CHECKBOX, tag::SWITCH]),
    None,
    None,
    None,
    None,
    None,
];

/// Wire name and value kind, indexed by field id.
pub const FIELDS: &[(&str, &str)] = &[
    ("width", "number"),
    ("height", "number"),
    ("gap", "number"),
    ("padding", "number"),
    ("fontSize", "number"),
    ("color", "string"),
    ("background", "string"),
    ("grow", "number"),
    ("onClick", "handle"),
    ("enabled", "flag"),
    ("radius", "number"),
    ("listId", "list-id"),
    ("listCount", "list-count"),
    ("leading", "list-extent"),
    ("trailing", "list-extent"),
    ("rowIndex", "list-index"),
    ("anchor", "list-anchor"),
    ("onWheel", "handle"),
    ("onPinch", "handle"),
    ("src", "image-source"),
    ("fit", "image-fit"),
    ("value", "input-text"),
    ("placeholder", "input-text"),
    ("secure", "flag"),
    ("keyboard", "input-keyboard"),
    ("autoFocus", "flag"),
    ("onInput", "handle"),
    ("onSubmit", "handle"),
    ("minWidth", "number"),
    ("minHeight", "number"),
    ("maxWidth", "number"),
    ("maxHeight", "number"),
    ("shrink", "number"),
    ("align", "alignment"),
    ("justify", "justification"),
    ("alignSelf", "alignment"),
    ("fontWeight", "number"),
    ("lineHeight", "number"),
    ("fontFamily", "string"),
    ("checked", "flag"),
    ("onChange", "handle"),
    ("ariaLabel", "label"),
    ("value", "slider-number"),
    ("min", "slider-number"),
    ("max", "slider-number"),
    ("step", "slider-number"),
    ("onChange", "handle"),
    ("multiPointer", "flag"),
    ("fontVariantCaps", "font-variant-caps"),
    ("fontStretch", "number"),
    ("lines", "text-lines"),
    ("onVisibleChange", "handle"),
    ("onPaste", "handle"),
    ("inputFilter", "input-filter"),
    ("maxTextScale", "number"),
    ("tabIndex", "tab-index"),
    ("stateStyles", "state-styles"),
    ("canvas", "canvas-drawing"),
    ("opacity", "number"),
    ("paddingTop", "number"),
    ("paddingRight", "number"),
    ("paddingBottom", "number"),
    ("paddingLeft", "number"),
    ("wordBreak", "word-break"),
    ("overflowWrap", "overflow-wrap"),
    ("borderWidth", "number"),
    ("borderColor", "string"),
    ("borderTopWidth", "number"),
    ("borderRightWidth", "number"),
    ("borderBottomWidth", "number"),
    ("borderLeftWidth", "number"),
    ("textAlign", "text-alignment"),
    ("backgroundGradient", "gradient"),
    ("boxShadow", "shadow"),
    ("widthPercent", "dimension-percent"),
    ("heightPercent", "dimension-percent"),
    ("minWidthPercent", "dimension-percent"),
    ("minHeightPercent", "dimension-percent"),
    ("maxWidthPercent", "dimension-percent"),
    ("maxHeightPercent", "dimension-percent"),
    ("vector", "vector-source"),
    ("textDecorationLine", "text-decoration-line"),
    ("heightAuto", "dimension-auto"),
    ("submitOnEnter", "flag"),
    ("fontStyle", "string"),
    ("pointerEvents", "pointer-events"),
    ("inert", "flag"),
    ("flexWrap", "flex-wrap"),
    ("letterSpacing", "number"),
    ("radiusTopLeft", "number"),
    ("radiusTopRight", "number"),
    ("radiusBottomRight", "number"),
    ("radiusBottomLeft", "number"),
    ("pointerHold", "flag"),
    ("backdropBlur", "number"),
    ("backdropSaturation", "number"),
    ("placeholderColor", "string"),
    ("flexBasis", "flex-basis"),
    ("scrollAxis", "scroll-axis"),
    ("animation", "animation"),
    ("itemKeys", "list-keys"),
    ("flexDirection", "flex-direction"),
    ("display", "display"),
    ("alt", "image-alt"),
    ("retryKey", "image-retry"),
    ("onLoad", "handle"),
    ("onError", "handle"),
    ("marginTop", "margin"),
    ("marginRight", "margin"),
    ("marginBottom", "margin"),
    ("marginLeft", "margin"),
    ("position", "position"),
    ("insetTop", "inset"),
    ("insetRight", "inset"),
    ("insetBottom", "inset"),
    ("insetLeft", "inset"),
    ("zIndex", "z-index"),
    ("overflow", "overflow"),
    ("rowGap", "number"),
    ("columnGap", "number"),
    ("textTransform", "text-transform"),
    ("whiteSpace", "white-space"),
    ("textOverflow", "text-overflow"),
    ("widthKeyword", "sizing-keyword"),
    ("heightKeyword", "sizing-keyword"),
    ("borderStyle", "border-style"),
    ("transform", "transform"),
    ("fontVariantNumeric", "font-variant-numeric"),
    ("overscroll", "overscroll"),
    ("aspectRatio", "aspect-ratio"),
    ("maxWidthCh", "dimension-ch"),
    ("gridTemplateColumns", "grid-template"),
    ("gridTemplateRows", "grid-template"),
    ("gridAutoColumns", "grid-auto"),
    ("gridAutoRows", "grid-auto"),
    ("gridAutoFlow", "grid-auto-flow"),
    ("gridColumn", "grid-line"),
    ("gridRow", "grid-line"),
    ("justifyItems", "alignment"),
    ("justifySelf", "alignment"),
    ("alignContent", "align-content"),
    ("order", "order"),
    ("direction", "direction"),
    ("marginInlineStart", "margin"),
    ("marginInlineEnd", "margin"),
    ("paddingInlineStart", "number"),
    ("paddingInlineEnd", "number"),
    ("insetInlineStart", "inset"),
    ("insetInlineEnd", "inset"),
    ("borderInlineStartWidth", "number"),
    ("borderInlineEndWidth", "number"),
    ("radiusStartStart", "number"),
    ("radiusStartEnd", "number"),
    ("radiusEndStart", "number"),
    ("radiusEndEnd", "number"),
    ("role", "role"),
    ("headingLevel", "heading-level"),
    ("ariaHidden", "flag"),
    ("ariaLive", "live-region"),
    ("maxLength", "input-max-length"),
    ("autoComplete", "auto-complete"),
    ("enterKeyHint", "enter-key-hint"),
    ("autoCapitalize", "auto-capitalize"),
    ("spellCheck", "flag"),
    ("min", "input-bound"),
    ("max", "input-bound"),
    ("step", "input-step"),
    ("transition", "transition"),
    ("userSelect", "user-select"),
    ("focusRequest", "focus-request"),
    ("ariaPressed", "flag"),
    ("ariaSelected", "flag"),
    ("ariaExpanded", "flag"),
    ("ariaBusy", "flag"),
    ("selectOptions", "select-options"),
    ("onSelect", "handle"),
    ("rows", "textarea-rows"),
    ("maxRows", "textarea-rows"),
    ("placeholderSrc", "image-src"),
    ("objectPosition", "image-position"),
    ("slot", "child-slot"),
    ("dataAttributes", "string"),
    ("backgroundClip", "background-clip"),
    ("maskImage", "string"),
    ("filterBlur", "number"),
    ("anchorTo", "anchor"),
    ("scrollSnap", "scroll-snap"),
    ("snapAlign", "snap-align"),
    ("topLayer", "flag"),
    ("anchorArea", "anchor-area"),
    ("anchorName", "anchor"),
    ("drag", "drag"),
    ("onDragEvent", "handle"),
    ("dragScrim", "flag"),
    ("elementId", "element-id"),
    ("ariaActions", "element-ids"),
    ("snapStop", "snap-stop"),
    ("snapIndex", "snap-index"),
    ("onSnapChange", "handle"),
    ("src", "video-source"),
    ("player", "video-player"),
    ("poster", "image-src"),
    ("paused", "flag"),
    ("muted", "flag"),
    ("loop", "flag"),
    ("onVideoEvent", "handle"),
    ("sources", "video-sources"),
    ("ariaValueNow", "number"),
    ("ariaValueMin", "number"),
    ("ariaValueMax", "number"),
    ("ariaValueText", "string"),
    ("ariaInvalid", "flag"),
    ("ariaRequired", "flag"),
    ("ariaDescribedBy", "element-ids"),
    ("ariaChecked", "flag"),
    ("trackStyle", "part-style"),
    ("rangeStyle", "part-style"),
    ("secondaryStyle", "part-style"),
    ("thumbStyle", "part-style"),
    ("secondaryValue", "slider-number"),
    ("interestFor", "element-id"),
    ("onPointerEnter", "handle"),
    ("onPointerLeave", "handle"),
    ("ring", "ring"),
    ("hint", "flag"),
    ("onPressChange", "handle"),
    ("closeAfterMs", "close-after"),
    ("touchTarget", "touch-target"),
    ("minWidthCh", "dimension-ch"),
    ("widthCh", "dimension-ch"),
    ("displayValue", "input-text"),
    ("sizeText", "input-text"),
    ("alignSafe", "align-safe"),
    ("onLayout", "handle"),
    ("onPointer", "handle"),
    ("pointerAxis", "pointer-axis"),
    ("onFocus", "handle"),
    ("onBlur", "handle"),
    ("readOnly", "flag"),
    ("keyMap", "key-map"),
    ("onKeyDown", "handle"),
    ("ariaActiveDescendant", "element-id"),
    ("mixed", "flag"),
    ("onContextMenu", "handle"),
    ("onPage", "handle"),
    ("textDecorationStyle", "decoration-style"),
    ("textDecorationColor", "string"),
    ("sliderOther", "slider-number"),
    ("sliderThumb", "slider-thumb"),
    ("src", "web-source"),
    ("session", "web-session"),
    ("onWebEvent", "handle"),
    ("handlesDrags", "flag"),
    ("scrollEdgeAction", "handle"),
    ("ariaControls", "element-ids"),
    ("ariaAutocomplete", "auto-complete-mode"),
    ("scaleRefs", "flag"),
    ("minWidthKeyword", "sizing-keyword"),
    ("minHeightKeyword", "sizing-keyword"),
    ("maxWidthKeyword", "sizing-keyword"),
    ("maxHeightKeyword", "sizing-keyword"),
    ("defaultValue", "default-value"),
    ("modal", "flag"),
    ("bleed", "bleed"),
    ("title", "string"),
    ("pickerRequest", "picker-request"),
    ("ariaLevel", "aria-level"),
    ("ariaCurrent", "aria-current"),
    ("keepsFocus", "flag"),
    ("selectionRequest", "selection-request"),
    ("onSelectionChange", "handle"),
    ("ariaSort", "aria-sort"),
    ("ariaDisabled", "flag"),
    ("interestDelay", "interest-delay"),
    ("noAutoFocus", "flag"),
    ("repeat", "flag"),
    ("vertical", "flag"),
    ("trackStart", "flag"),
    ("disabledDays", "disabled-days"),
    ("spotlight", "number"),
    ("onReorder", "handle"),
    ("reorderHandle", "flag"),
    ("onDrop", "handle"),
    ("onDropOver", "handle"),
    ("menuTrigger", "flag"),
    ("gaps", "list-extents"),
    ("reorderFixed", "flag"),
    ("shorthandGroup", "shorthand-group"),
    ("cursor", "cursor"),
    ("cursorActive", "cursor"),
    ("link", "flag"),
    ("scrollRequest", "list-scroll"),
    ("sourceLocation", "string"),
    ("heard", "flag"),
    ("onUndo", "handle"),
    ("onRedo", "handle"),
    ("canUndo", "flag"),
    ("canRedo", "flag"),
    ("onCopy", "handle"),
    ("onCut", "handle"),
    ("canCopy", "flag"),
    ("onSelectAll", "handle"),
    ("glass", "glass"),
    ("glassMerge", "number"),
    ("scrollEdgeEffect", "scroll-edge-effect"),
    ("glassId", "element-id"),
    ("glassTint", "string"),
    ("onHeldSpace", "handle"),
    ("middleButton", "flag"),
    ("textWrap", "text-wrap"),
    ("textAutospace", "text-autospace"),
];

/// Enumerated values accepted for an option-valued field kind.
pub fn options(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "snap-stop" => Some(&["normal", "always"]),
        "scroll-edge-effect" => Some(&["none", "auto"]),
        "glass" => Some(&["none", "regular", "clear", "prominent"]),
        "aria-current" => Some(&["page", "step", "location", "date", "true"]),
        "aria-sort" => Some(&["ascending", "descending"]),
        "font-family" => Some(&["sans", "serif", "mono", "ui-sans", "ui-serif", "ui-mono", "ui-rounded"]),
        "font-variant-caps" => Some(&["normal", "small-caps", "all-small-caps"]),
        "flex-wrap" => Some(&["nowrap", "wrap", "wrap-reverse"]),
        "flex-direction" => Some(&["row", "column", "row-reverse", "column-reverse"]),
        "display" => Some(&["flex", "grid", "none", "block", "inline-flex", "inline-block", "contents"]),
        "scroll-axis" => Some(&["horizontal", "vertical"]),
        "word-break" => Some(&["normal", "break-all", "keep-all"]),
        "text-wrap" => Some(&["wrap", "balance", "pretty"]),
        "text-autospace" => Some(&["normal", "no-autospace"]),
        "overflow-wrap" => Some(&["normal", "break-word", "anywhere"]),
        "text-decoration-line" => Some(&["none", "line-through", "underline"]),
        "text-alignment" => Some(&["start", "end", "left", "center", "right", "justify", "match-parent"]),
        "alignment" => Some(&["start", "center", "end", "stretch", "baseline"]),
        "justification" => Some(&["start", "center", "end", "between", "around", "evenly"]),
        "position" => Some(&["relative", "absolute", "fixed", "sticky"]),
        "overflow" => Some(&["visible", "hidden"]),
        "text-transform" => Some(&["none", "uppercase", "lowercase", "capitalize"]),
        "background-clip" => Some(&["border-box", "text"]),
        "white-space" => Some(&["normal", "nowrap", "pre", "pre-wrap", "pre-line"]),
        "text-overflow" => Some(&["clip", "ellipsis"]),
        "sizing-keyword" => Some(&["fit-content", "max-content", "min-content"]),
        "border-style" => Some(&["solid", "dashed", "dotted"]),
        "decoration-style" => Some(&["solid", "dashed", "dotted"]),
        "slider-thumb" => Some(&["lower", "upper"]),
        "overscroll" => Some(&["auto", "contain", "none"]),
        "scroll-snap" => Some(&["none", "x", "y"]),
        "snap-align" => Some(&["none", "start", "center", "end"]),
        "grid-auto-flow" => Some(&["row", "column", "row-dense", "column-dense"]),
        "align-content" => Some(&["start", "center", "end", "between", "around", "evenly", "stretch"]),
        "direction" => Some(&["ltr", "rtl", "auto"]),
        "pointer-events" => Some(&["auto", "none"]),
        "role" => Some(&["heading", "list", "listitem", "dialog", "alert", "status", "grid", "gridcell", "columnheader", "rowheader", "listbox", "option", "menu", "menuitem", "progressbar", "alertdialog", "group", "tooltip", "tablist", "tab", "tabpanel", "radiogroup", "radio", "toolbar", "tree", "treeitem", "row", "menuitemcheckbox", "menuitemradio", "img", "combobox", "spinbutton"]),
        "anchor-area" => Some(&["bottom span-inline-end", "bottom span-inline-start", "bottom", "top span-inline-end", "top span-inline-start", "top", "inline-end span-block-end", "inline-end span-block-start", "inline-end", "inline-start span-block-end", "inline-start span-block-start", "inline-start"]),
        "live-region" => Some(&["off", "polite", "assertive"]),
        "input-keyboard" => Some(&["text", "number", "email", "phone", "search", "date", "time", "decimal"]),
        "input-filter" => Some(&["number"]),
        "auto-complete-mode" => Some(&["none", "list"]),
        "auto-complete" => Some(&["off", "on", "username", "current-password", "new-password", "one-time-code", "email", "tel", "name", "given-name", "family-name", "street-address", "postal-code", "country", "cc-number", "cc-exp", "cc-csc", "bday"]),
        "enter-key-hint" => Some(&["enter", "done", "go", "next", "previous", "search", "send"]),
        "auto-capitalize" => Some(&["none", "sentences", "words", "characters"]),
        "transition-property" => Some(&["opacity", "transform", "bg", "fg", "border", "shadow", "layout", "size", "d"]),
        "user-select" => Some(&["none", "text", "all"]),
        "touch-target" => Some(&["auto", "none"]),
        "pointer-axis" => Some(&["x", "y", "both", "none"]),
        "cursor" => Some(&["auto", "default", "pointer", "text", "grab", "grabbing", "crosshair", "col-resize", "row-resize"]),
        "bleed" => Some(&["all", "top", "bottom", "horizontal"]),
        _ => None,
    }
}

/// Page-wide bounds both sides of the wire enforce.
pub mod limits {
    pub const NODES: usize = 4096;
    pub const DEPTH: usize = 128;
    pub const SELECT_OPTIONS: usize = 64;
    pub const ANIMATION_BYTES: usize = 262144;
    pub const ITEM_KEY_BYTES: usize = 262144;
    pub const IMAGE_BYTES: usize = 8388608;
    pub const SOURCE_BYTES: usize = 8192;
    pub const VISIBLE_IMAGE_BYTES: usize = 67108864;
    pub const DECODED_IMAGE_BYTES: usize = 100663296;
    pub const TRANSITION_MS: usize = 10000;
    pub const EVAL_BUDGET_MS: usize = 100;
    pub const EVAL_BUDGET_DEBUG_MULTIPLIER: usize = 8;
    pub const EVAL_WARMUP_MULTIPLIER: usize = 2;
    pub const EVAL_LIMIT_MS: usize = 3000;
    pub const EDITOR_TEXT_BYTES: usize = 65536;
    pub const INPUT_REQUEST_BYTES: usize = 524288;
    pub const CLIPBOARD_BYTES: usize = 2097152;
    pub const PASTE_REQUEST_BYTES: usize = 6291456;
    pub const TRANSFER_FILES: usize = 64;
    pub const INPUT_BATCH_EDITS: usize = 64;
    pub const CLIPBOARD_ITEMS: usize = 128;
    pub const WIRE_VALUES: usize = 100000;
    pub const TEXT_BYTES: usize = 65536;
    pub const IDENTIFIER_BYTES: usize = 256;
    pub const LIST_ROWS: usize = 100000;
    pub const GRID_TRACKS: usize = 64;
    pub const VECTOR_SOURCE_BYTES: usize = 262144;
    pub const VECTOR_PATH_BYTES: usize = 131072;
    pub const VECTOR_PATH_SEGMENTS: usize = 8192;
    pub const VECTOR_PATH_WORK: usize = 65536;
    pub const VECTOR_WORK: usize = 131072;
    pub const CANVAS_OPS: usize = 65536;
    pub const CANVAS_VALUES: usize = 262144;
    pub const CANVAS_MARKS: usize = 65536;
    pub const CANVAS_STYLE_BYTES: usize = 4096;
    pub const CANVAS_WORK: usize = 524288;
    pub const CANVAS_SEGMENTS: usize = 4194304;
    pub const CANVAS_TEXT_BYTES: usize = 65536;
    pub const CANVAS_PIXEL_BYTES: usize = 16777216;
    pub const SHADOW_MASK_BYTES: usize = 16777216;
    pub const COMPOSITE_FRAMES: usize = 6;
    pub const LEASE_FRAMES: usize = 6;
    pub const COMPOSITE_BYTES: usize = 268435456;
    pub const OUTLINE_GLYPHS: usize = 4096;
    pub const GHOSTS: usize = 64;
    pub const LAYOUT_MOTIONS: usize = 256;
    pub const DATA_ATTRIBUTE_BYTES: usize = 65536;
    pub const BLUR_LAYERS: usize = 8;
    pub const TOP_LAYER: usize = 16;
    pub const DRAG_SNAP_POINTS: usize = 8;
    pub const WEB_MESSAGE_BYTES: usize = 65536;
    pub const WEB_MESSAGE_QUEUE: usize = 64;
    pub const STYLE_NUMBER: usize = 16384;
    pub const LINE_HEIGHT_MULTIPLIER: usize = 4;
    pub const TIMER_MS: usize = 600000;
    pub const EVERY_MS: usize = 100;
    pub const TIMERS: usize = 64;
    pub const TIMER_RUNS: usize = 1000;
}

/// Environment keys and where each comes from: `device` facts, a host `push`, or the `session`.
pub const ENVIRONMENT_KEYS: &[(&str, &str)] = &[
    ("appearance", "device"),
    ("viewport", "session"),
    ("insets", "device"),
    ("safeArea", "device"),
    ("hinge", "device"),
    ("keyboard", "device"),
    ("capsule", "push"),
    ("pointer", "device"),
    ("os", "device"),
    ("sizeClass", "push"),
    ("language", "device"),
    ("reducedMotion", "device"),
    ("highContrast", "device"),
    ("motionScale", "device"),
    ("hourCycle", "device"),
    ("timeZone", "device"),
    ("firstWeekday", "device"),
    ("direction", "session"),
    ("canDock", "push"),
    ("renderer", "device"),
    ("textScale", "device"),
    ("palette", "push"),
    ("scales", "push"),
];

/// Whether a native environment snapshot (device facts plus pushes) is well formed.
pub fn check_environment(value: &serde_json::Value) -> bool {
    value.is_object()
        && matches!(value["appearance"].as_str(), Some("light") | Some("dark"))
        && ["top", "right", "bottom", "left"].iter().all(|edge| value["insets"][edge].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n)))
        && (value.get("safeArea").is_none() || ["top", "right", "bottom", "left"].iter().all(|edge| value["safeArea"][edge].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n))))
        && (value.get("hinge").is_none() || (value["hinge"].is_null() || (value["hinge"].is_object() && ["x", "y", "width", "height"].iter().all(|k| value["hinge"][k].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n))) && matches!(value["hinge"]["orientation"].as_str(), Some("vertical" | "horizontal")) && matches!(value["hinge"]["posture"].as_str(), Some("flat" | "half-opened")))))
        && value["keyboard"]["height"].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n))
        && (value.get("capsule").is_none() || (value["capsule"].is_null() || (["x", "y", "width", "height"].iter().all(|side| value["capsule"][side].as_f64().is_some_and(|n| n.is_finite() && (-16384.0..=16384.0).contains(&n))) && ["width", "height"].iter().all(|side| value["capsule"][side].as_f64().is_some_and(|n| n >= 0.0)))))
        && matches!(value["pointer"].as_str(), Some("fine") | Some("coarse"))
        && matches!(value["os"].as_str(), Some("ios") | Some("macos") | Some("android") | Some("windows") | Some("harmony") | Some("unknown"))
        && (value.get("sizeClass").is_none() || matches!(value["sizeClass"].as_str(), Some("compact") | Some("regular")))
        && value["language"].as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128)
        && (value.get("reducedMotion").is_none() || value["reducedMotion"].is_boolean())
        && (value.get("highContrast").is_none() || value["highContrast"].is_boolean())
        && (value.get("motionScale").is_none() || value["motionScale"].as_f64().is_some_and(|n| n.is_finite() && (0.0..=10.0).contains(&n)))
        && (value.get("hourCycle").is_none() || matches!(value["hourCycle"].as_str(), Some("h12") | Some("h23")))
        && (value.get("timeZone").is_none() || value["timeZone"].as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128))
        && (value.get("firstWeekday").is_none() || value["firstWeekday"].as_f64().is_some_and(|n| n.is_finite() && (1.0..=7.0).contains(&n)))
        && value["canDock"].is_boolean()
        && (value.get("renderer").is_none() || (matches!(value["renderer"]["fallback"].as_str(), None | Some("driver")) && value["renderer"].as_object().is_some_and(|r| r.len() == 1)))
}

/// The native environment snapshot (device facts plus host pushes) as `view.env` carries it.
pub mod env {
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Environment {
        /// The effective appearance: the lxapp's fixed one, else the user's preference, else the product default, else the system.
        pub appearance: Appearance,
        /// System bars and host chrome over the surface, px.
        pub insets: Edges,
        /// The system bars alone (status bar, cutout, home indicator), as CSS `env(safe-area-inset-*)`; a dialog covering host chrome pads by these, px.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub safe_area: Option<Edges>,
        /// Physical display hinge/crease intersecting this page, in page px; null when absent.
        #[serde(default)]
        pub hinge: Option<Hinge>,
        /// The on-screen keyboard's height over the page, px; 0 while it is hidden. `<page>` already pads by it.
        pub keyboard: Keyboard,
        /// The host's capsule (the ··· and close control) where it floats over the page, in page px; `null` when the host shows none or it sits in a nav bar. The same box Web pages read as `--lx-page-chrome-capsule-*`.
        #[serde(default)]
        pub capsule: Option<Capsule>,
        /// `fine` pointers (mouse, trackpad) hover; `coarse` ones (touch) do not.
        #[serde(default)]
        pub pointer: Pointer,
        /// The host OS, for the platform's touch target; the page never sees it. Logic reads it as `lx.host.info.os`, and the machine as `lx.host.info.formFactor`.
        pub os: Os,
        /// `compact` below 600 px of page width, else `regular`; once `regular`, it holds until below 576. There it can disagree with `min-[600px]:`; use `sizeClass` for structure and `min-[…]:` for spacing and type.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub size_class: Option<SizeClass>,
        /// The language the page's text is in: the host's display language narrowed to the `languages` its lxapp.json lists. `t`, built-in words, direction and glyph forms follow it.
        pub language: String,
        /// The system asks for reduced motion; `motion-reduce:`/`motion-safe:` follow it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reduced_motion: Option<bool>,
        /// The system asks for increased contrast; the palette resolves its high-contrast variant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub high_contrast: Option<bool>,
        /// The platform's animation duration multiplier (0..10, default 1); 0 also sets `reducedMotion`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub motion_scale: Option<f64>,
        /// 12- or 24-hour clock: the user's system setting, else the custom of the system language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub hour_cycle: Option<HourCycle>,
        /// The device's time zone, an IANA name such as `Europe/Berlin` (`UTC` until the host reports one); pass it as `timeZone` to `dateParts` and `fromDateParts`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub time_zone: Option<String>,
        /// The first day of the week, a `Weekday` (1 = Monday … 7 = Sunday): the user's system setting, else the custom of the system language.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub first_weekday: Option<u8>,
        /// Whether the window can dock a `placement: 'aside'` beside the main; false until the host reports it.
        pub can_dock: bool,
        /// `fallback: "driver"` when this device's GPU driver failed and pages render on the CPU.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub renderer: Option<Renderer>,
        /// How much the system's text size grows body text: 1 at the default size, 2 when it is twice as large, after the lxapp's `maxTextScale`. Sizes already follow it; read it only for a layout that must change shape, such as fewer columns.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub text_scale: Option<serde_json::Value>,
        /// The resolved theme: `{ revision, colors }`, one #rrggbbaa per role slot; the page never sees it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub palette: Option<serde_json::Value>,
        /// The resolved theme scales: `{ revision, values }`, one value per scale slot (px, ms for durations, a timing function for easings); the page never sees it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub scales: Option<serde_json::Value>,
    }

    /// Top, right, bottom and left, in px.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Edges {
        pub top: f64,
        pub right: f64,
        pub bottom: f64,
        pub left: f64,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Keyboard {
        pub height: f64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Capsule {
        pub x: f64,
        pub y: f64,
        pub width: f64,
        pub height: f64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Hinge {
        pub x: f64,
        pub y: f64,
        pub width: f64,
        pub height: f64,
        pub orientation: HingeOrientation,
        pub posture: HingePosture,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum Appearance {
        #[serde(rename = "light")]
        Light,
        #[serde(rename = "dark")]
        Dark,
    }

    impl Appearance {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Light => "light",
                Self::Dark => "dark",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "light" => Some(Self::Light),
                "dark" => Some(Self::Dark),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum Pointer {
        #[serde(rename = "fine")]
        Fine,
        #[serde(rename = "coarse")]
        #[default]
        Coarse,
    }

    impl Pointer {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Fine => "fine",
                Self::Coarse => "coarse",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "fine" => Some(Self::Fine),
                "coarse" => Some(Self::Coarse),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum Os {
        #[serde(rename = "ios")]
        Ios,
        #[serde(rename = "macos")]
        Macos,
        #[serde(rename = "android")]
        Android,
        #[serde(rename = "windows")]
        Windows,
        #[serde(rename = "harmony")]
        Harmony,
        #[serde(rename = "unknown")]
        Unknown,
    }

    impl Os {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Ios => "ios",
                Self::Macos => "macos",
                Self::Android => "android",
                Self::Windows => "windows",
                Self::Harmony => "harmony",
                Self::Unknown => "unknown",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "ios" => Some(Self::Ios),
                "macos" => Some(Self::Macos),
                "android" => Some(Self::Android),
                "windows" => Some(Self::Windows),
                "harmony" => Some(Self::Harmony),
                "unknown" => Some(Self::Unknown),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum SizeClass {
        #[serde(rename = "compact")]
        Compact,
        #[serde(rename = "regular")]
        Regular,
    }

    impl SizeClass {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Compact => "compact",
                Self::Regular => "regular",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "compact" => Some(Self::Compact),
                "regular" => Some(Self::Regular),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum HourCycle {
        #[serde(rename = "h12")]
        H12,
        #[serde(rename = "h23")]
        H23,
    }

    impl HourCycle {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::H12 => "h12",
                Self::H23 => "h23",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "h12" => Some(Self::H12),
                "h23" => Some(Self::H23),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum HingeOrientation {
        #[serde(rename = "vertical")]
        Vertical,
        #[serde(rename = "horizontal")]
        Horizontal,
    }

    impl HingeOrientation {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Vertical => "vertical",
                Self::Horizontal => "horizontal",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "vertical" => Some(Self::Vertical),
                "horizontal" => Some(Self::Horizontal),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum HingePosture {
        #[serde(rename = "flat")]
        Flat,
        #[serde(rename = "half-opened")]
        HalfOpened,
    }

    impl HingePosture {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Flat => "flat",
                Self::HalfOpened => "half-opened",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "flat" => Some(Self::Flat),
                "half-opened" => Some(Self::HalfOpened),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum RendererFallback {
        #[serde(rename = "driver")]
        Driver,
    }

    impl RendererFallback {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Driver => "driver",
            }
        }

        pub fn parse(value: &str) -> Option<Self> {
            match value {
                "driver" => Some(Self::Driver),
                _ => None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Renderer {
        pub fallback: Option<RendererFallback>,
    }

    impl Environment {
        /// The snapshot as the session's `check_environment` and the View read it.
        pub fn to_json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or_default()
        }
    }
}

/// What a wire tag may contain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Children {
    /// A leaf.
    None,
    /// A leaf carrying inline text.
    Text,
    /// Inline text, or noninteractive content descendants.
    Content,
    Any,
    /// Virtual list row wrappers.
    Rows,
    /// Inline text, or only run tags whose admission names this tag among its parents.
    Runs,
}

#[derive(Clone, Copy, Debug)]
pub struct TagAdmission {
    pub children: Children,
    /// May sit inside a `Children::Content` control.
    pub content: bool,
    /// The tags it may sit directly under; empty for any.
    pub parents: &'static [usize],
    pub root: bool,
    /// Requires a non-empty key.
    pub keyed: bool,
    pub requires: &'static [usize],
}

/// Indexed by tag id.
pub const TAG_ADMISSION: &[TagAdmission] = &[
    TagAdmission { children: Children::Any, content: true, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::None, content: true, parents: &[], root: false, keyed: false, requires: &[field::ARIA_LABEL] },
    TagAdmission { children: Children::Runs, content: true, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Content, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::None, content: true, parents: &[], root: false, keyed: false, requires: &[field::WEB_SRC, field::WEB_SESSION, field::ARIA_LABEL] },
    TagAdmission { children: Children::Any, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Rows, content: false, parents: &[], root: false, keyed: false, requires: &[field::LIST_ID, field::LIST_COUNT, field::LIST_LEADING, field::LIST_TRAILING] },
    TagAdmission { children: Children::None, content: true, parents: &[], root: false, keyed: false, requires: &[field::IMAGE_SRC] },
    TagAdmission { children: Children::Runs, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Runs, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Content, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Content, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::None, content: true, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Text, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Text, content: false, parents: &[tag::TEXT], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::None, content: false, parents: &[], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Text, content: true, parents: &[tag::TEXT, tag::TEXTAREA, tag::INPUT], root: false, keyed: false, requires: &[] },
    TagAdmission { children: Children::Any, content: false, parents: &[], root: true, keyed: false, requires: &[] },
    TagAdmission { children: Children::None, content: true, parents: &[], root: false, keyed: false, requires: &[] },
];

/// The tags a field applies to (`None`: every tag) and the parent tags it requires (empty: any).
#[derive(Clone, Copy, Debug)]
pub struct FieldAdmission {
    pub tags: Option<&'static [usize]>,
    pub parents: &'static [usize],
}

/// Indexed by field id.
/// Scale slots by wire index, with their family and their JSON pointer into a serialized pack
/// (empty for none); append-only like field ids.
pub const SCALES: &[(&str, &str, &str)] = &[
    ("text.xs", "type", "/type/scale/xs"),
    ("text.sm", "type", "/type/scale/sm"),
    ("text.base", "type", "/type/scale/base"),
    ("text.lg", "type", "/type/scale/lg"),
    ("text.xl", "type", "/type/scale/xl"),
    ("text.2xl", "type", "/type/scale/2xl"),
    ("text.3xl", "type", "/type/scale/3xl"),
    ("text.4xl", "type", "/type/scale/4xl"),
    ("leading.xs", "leading", "/type/leading/xs"),
    ("leading.sm", "leading", "/type/leading/sm"),
    ("leading.base", "leading", "/type/leading/base"),
    ("leading.lg", "leading", "/type/leading/lg"),
    ("leading.xl", "leading", "/type/leading/xl"),
    ("leading.2xl", "leading", "/type/leading/2xl"),
    ("leading.3xl", "leading", "/type/leading/3xl"),
    ("leading.4xl", "leading", "/type/leading/4xl"),
    ("radius.sm", "radius", "/shape/radius/sm"),
    ("radius.DEFAULT", "radius", "/shape/radius/DEFAULT"),
    ("radius.md", "radius", "/shape/radius/md"),
    ("radius.lg", "radius", "/shape/radius/lg"),
    ("radius.xl", "radius", "/shape/radius/xl"),
    ("radius.2xl", "radius", "/shape/radius/2xl"),
    ("radius.3xl", "radius", "/shape/radius/3xl"),
    ("space", "space", "/space/unit"),
    ("duration.fast", "duration", "/motion/fast"),
    ("duration.base", "duration", "/motion/base"),
    ("duration.slow", "duration", "/motion/slow"),
    ("ease.standard", "ease", "/motion/easing"),
    ("ease.enter", "ease", "/motion/enter"),
    ("ease.exit", "ease", "/motion/exit"),
    ("em", "em", ""),
];

/// What a slider part record may carry: the wire fields of the `part` style group.
pub const PART_FIELDS: &[usize] = &[field::WIDTH, field::HEIGHT, field::BACKGROUND, field::RADIUS, field::BORDER_COLOR, field::BORDER_TOP_WIDTH, field::BORDER_RIGHT_WIDTH, field::BORDER_BOTTOM_WIDTH, field::BORDER_LEFT_WIDTH, field::BOX_SHADOW, field::RADIUS_TOP_LEFT, field::RADIUS_TOP_RIGHT, field::RADIUS_BOTTOM_RIGHT, field::RADIUS_BOTTOM_LEFT, field::TRANSFORM, field::RING, field::GLASS];
/// What a `display: contents` view refuses: every style's wire fields but its inherited text and
/// `display`, and the box fields lowering derives from them.
pub const CONTENTS_REFUSED: &[usize] = &[field::WIDTH, field::HEIGHT, field::GAP, field::PADDING, field::BACKGROUND, field::GROW, field::RADIUS, field::IMAGE_FIT, field::MIN_WIDTH, field::MIN_HEIGHT, field::MAX_WIDTH, field::MAX_HEIGHT, field::SHRINK, field::ALIGN, field::JUSTIFY, field::ALIGN_SELF, field::TEXT_LINES, field::OPACITY, field::PADDING_TOP, field::PADDING_RIGHT, field::PADDING_BOTTOM, field::PADDING_LEFT, field::BORDER_WIDTH, field::BORDER_COLOR, field::BORDER_TOP_WIDTH, field::BORDER_RIGHT_WIDTH, field::BORDER_BOTTOM_WIDTH, field::BORDER_LEFT_WIDTH, field::BACKGROUND_GRADIENT, field::BOX_SHADOW, field::WIDTH_PERCENT, field::HEIGHT_PERCENT, field::MIN_WIDTH_PERCENT, field::MIN_HEIGHT_PERCENT, field::MAX_WIDTH_PERCENT, field::MAX_HEIGHT_PERCENT, field::HEIGHT_AUTO, field::POINTER_EVENTS, field::FLEX_WRAP, field::RADIUS_TOP_LEFT, field::RADIUS_TOP_RIGHT, field::RADIUS_BOTTOM_RIGHT, field::RADIUS_BOTTOM_LEFT, field::BACKDROP_BLUR, field::BACKDROP_SATURATION, field::PLACEHOLDER_COLOR, field::FLEX_BASIS, field::SCROLL_AXIS, field::ANIMATION, field::FLEX_DIRECTION, field::MARGIN_TOP, field::MARGIN_RIGHT, field::MARGIN_BOTTOM, field::MARGIN_LEFT, field::POSITION, field::INSET_TOP, field::INSET_RIGHT, field::INSET_BOTTOM, field::INSET_LEFT, field::Z_INDEX, field::OVERFLOW, field::ROW_GAP, field::COLUMN_GAP, field::TEXT_OVERFLOW, field::WIDTH_KEYWORD, field::HEIGHT_KEYWORD, field::BORDER_STYLE, field::TRANSFORM, field::OVERSCROLL, field::ASPECT_RATIO, field::MAX_WIDTH_CH, field::GRID_TEMPLATE_COLUMNS, field::GRID_TEMPLATE_ROWS, field::GRID_AUTO_COLUMNS, field::GRID_AUTO_ROWS, field::GRID_AUTO_FLOW, field::GRID_COLUMN, field::GRID_ROW, field::JUSTIFY_ITEMS, field::JUSTIFY_SELF, field::ALIGN_CONTENT, field::ORDER, field::MARGIN_INLINE_START, field::MARGIN_INLINE_END, field::PADDING_INLINE_START, field::PADDING_INLINE_END, field::INSET_INLINE_START, field::INSET_INLINE_END, field::BORDER_INLINE_START_WIDTH, field::BORDER_INLINE_END_WIDTH, field::RADIUS_START_START, field::RADIUS_START_END, field::RADIUS_END_START, field::RADIUS_END_END, field::TRANSITION, field::IMAGE_POSITION, field::BACKGROUND_CLIP, field::MASK_IMAGE, field::FILTER_BLUR, field::SCROLL_SNAP, field::SNAP_ALIGN, field::ANCHOR_AREA, field::SNAP_STOP, field::TRACK_STYLE, field::RANGE_STYLE, field::SECONDARY_STYLE, field::THUMB_STYLE, field::RING, field::TOUCH_TARGET, field::MIN_WIDTH_CH, field::WIDTH_CH, field::MIN_WIDTH_KEYWORD, field::MIN_HEIGHT_KEYWORD, field::MAX_WIDTH_KEYWORD, field::MAX_HEIGHT_KEYWORD, field::BLEED, field::CURSOR, field::GLASS, field::GLASS_MERGE, field::SCROLL_EDGE_EFFECT, field::GLASS_TINT];
/// Paint-only fields a state delta may carry: the wire fields of every `paint` style.
pub const FOCUS_PAINT_FIELDS: &[usize] = &[field::COLOR, field::BACKGROUND, field::OPACITY, field::BORDER_COLOR, field::BACKGROUND_GRADIENT, field::BOX_SHADOW, field::PLACEHOLDER_COLOR, field::TRANSFORM, field::TRACK_STYLE, field::RANGE_STYLE, field::SECONDARY_STYLE, field::THUMB_STYLE, field::RING, field::GLASS, field::GLASS_TINT];
/// Absolute dimension fields paired with their percentage forms.
pub const DIMENSIONS: [(usize, usize); 6] = [
    (field::WIDTH, field::WIDTH_PERCENT),
    (field::HEIGHT, field::HEIGHT_PERCENT),
    (field::MIN_WIDTH, field::MIN_WIDTH_PERCENT),
    (field::MIN_HEIGHT, field::MIN_HEIGHT_PERCENT),
    (field::MAX_WIDTH, field::MAX_WIDTH_PERCENT),
    (field::MAX_HEIGHT, field::MAX_HEIGHT_PERCENT),
];
/// Top, right, bottom, left.
pub const PADDING_EDGES: [usize; 4] = [field::PADDING_TOP, field::PADDING_RIGHT, field::PADDING_BOTTOM, field::PADDING_LEFT];
/// Top, right, bottom, left.
pub const BORDER_EDGES: [usize; 4] = [field::BORDER_TOP_WIDTH, field::BORDER_RIGHT_WIDTH, field::BORDER_BOTTOM_WIDTH, field::BORDER_LEFT_WIDTH];
/// Top-left, top-right, bottom-right, bottom-left.
pub const RADIUS_CORNERS: [usize; 4] = [field::RADIUS_TOP_LEFT, field::RADIUS_TOP_RIGHT, field::RADIUS_BOTTOM_RIGHT, field::RADIUS_BOTTOM_LEFT];
/// The slider parts, in drawing order.
pub const PARTS: [usize; 4] = [field::TRACK_STYLE, field::SECONDARY_STYLE, field::RANGE_STYLE, field::THUMB_STYLE];

/// Fields that take a `[slot, times, plus]` reference, by the family of the slot.
pub const SCALED_FIELDS: &[(&str, &[usize])] = &[
    ("type", &[field::FONT_SIZE, field::LINE_HEIGHT, field::LETTER_SPACING]),
    ("leading", &[field::LINE_HEIGHT]),
    ("radius", &[field::RADIUS, field::RADIUS_TOP_LEFT, field::RADIUS_TOP_RIGHT, field::RADIUS_BOTTOM_RIGHT, field::RADIUS_BOTTOM_LEFT, field::RADIUS_START_START, field::RADIUS_START_END, field::RADIUS_END_START, field::RADIUS_END_END]),
    ("space", &[field::LINE_HEIGHT, field::PADDING_TOP, field::PADDING_RIGHT, field::PADDING_BOTTOM, field::PADDING_LEFT, field::PADDING_INLINE_START, field::PADDING_INLINE_END, field::GAP, field::ROW_GAP, field::COLUMN_GAP, field::MARGIN_TOP, field::MARGIN_RIGHT, field::MARGIN_BOTTOM, field::MARGIN_LEFT, field::MARGIN_INLINE_START, field::MARGIN_INLINE_END, field::INSET_TOP, field::INSET_RIGHT, field::INSET_BOTTOM, field::INSET_LEFT, field::INSET_INLINE_START, field::INSET_INLINE_END, field::FLEX_BASIS, field::WIDTH, field::HEIGHT, field::MIN_WIDTH, field::MIN_HEIGHT, field::MAX_WIDTH, field::MAX_HEIGHT, field::GLASS_MERGE]),
    ("em", &[field::WIDTH, field::HEIGHT, field::MIN_WIDTH, field::MIN_HEIGHT, field::MAX_WIDTH, field::MAX_HEIGHT, field::PADDING_TOP, field::PADDING_RIGHT, field::PADDING_BOTTOM, field::PADDING_LEFT, field::PADDING_INLINE_START, field::PADDING_INLINE_END, field::GAP, field::ROW_GAP, field::COLUMN_GAP, field::MARGIN_TOP, field::MARGIN_RIGHT, field::MARGIN_BOTTOM, field::MARGIN_LEFT, field::MARGIN_INLINE_START, field::MARGIN_INLINE_END, field::INSET_TOP, field::INSET_RIGHT, field::INSET_BOTTOM, field::INSET_LEFT, field::INSET_INLINE_START, field::INSET_INLINE_END]),
    ("duration", &[field::TRANSITION]),
    ("ease", &[field::TRANSITION]),
];
/// Every field a scaled family lists; decode resolves array values of these only.
pub const SCALE_STEP_FIELDS: &[usize] = &[field::WIDTH, field::HEIGHT, field::GAP, field::FONT_SIZE, field::RADIUS, field::MIN_WIDTH, field::MIN_HEIGHT, field::MAX_WIDTH, field::MAX_HEIGHT, field::LINE_HEIGHT, field::PADDING_TOP, field::PADDING_RIGHT, field::PADDING_BOTTOM, field::PADDING_LEFT, field::LETTER_SPACING, field::RADIUS_TOP_LEFT, field::RADIUS_TOP_RIGHT, field::RADIUS_BOTTOM_RIGHT, field::RADIUS_BOTTOM_LEFT, field::FLEX_BASIS, field::MARGIN_TOP, field::MARGIN_RIGHT, field::MARGIN_BOTTOM, field::MARGIN_LEFT, field::INSET_TOP, field::INSET_RIGHT, field::INSET_BOTTOM, field::INSET_LEFT, field::ROW_GAP, field::COLUMN_GAP, field::MARGIN_INLINE_START, field::MARGIN_INLINE_END, field::PADDING_INLINE_START, field::PADDING_INLINE_END, field::INSET_INLINE_START, field::INSET_INLINE_END, field::RADIUS_START_START, field::RADIUS_START_END, field::RADIUS_END_START, field::RADIUS_END_END, field::TRANSITION, field::GLASS_MERGE];

pub const FIELD_ADMISSION: &[FieldAdmission] = &[
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::LINK]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::SELECT, tag::LINK]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[tag::LIST] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE, tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA, tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA, tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::CHECKBOX, tag::SWITCH]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::CHECKBOX, tag::SWITCH]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::LINK, tag::VIEW, tag::PAGE, tag::TEXT, tag::SELECT, tag::VIDEO, tag::WEBVIEW, tag::LIST, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::TEXT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL, tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VECTOR]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::PAGE, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL, tag::LIST]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::IMAGE, tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL, tag::LIST]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::TEXT, tag::BUTTON, tag::SCROLL, tag::LIST, tag::IMAGE, tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::VECTOR, tag::PAGE, tag::SELECT, tag::VIDEO, tag::WEBVIEW, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL, tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIDEO]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::TEXT, tag::BUTTON, tag::LINK, tag::SCROLL, tag::LIST, tag::IMAGE, tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::VECTOR, tag::PAGE, tag::SELECT, tag::VIDEO, tag::WEBVIEW, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::LINK, tag::TEXT, tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::TEXT, tag::BUTTON, tag::VECTOR, tag::SCROLL, tag::LIST, tag::CANVAS, tag::IMAGE, tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::SELECT, tag::VIDEO, tag::WEBVIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::INPUT, tag::TEXTAREA, tag::LINK, tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::INPUT, tag::TEXTAREA, tag::LINK, tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA, tag::CHECKBOX, tag::SWITCH, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::CHECKBOX, tag::BUTTON, tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON, tag::LINK, tag::TEXT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::WEBVIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::WEBVIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::WEBVIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::WEBVIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SCROLL, tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::PAGE]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::CHECKBOX, tag::SWITCH, tag::SLIDER, tag::SELECT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::SCROLL, tag::LIST, tag::IMAGE, tag::VIDEO, tag::WEBVIEW, tag::VECTOR, tag::CANVAS]), parents: &[tag::PAGE] },
    FieldAdmission { tags: Some(&[tag::PAGE]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::LINK, tag::TEXT, tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::TEXT, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::LINK]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::LINK, tag::TEXT, tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SLIDER]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SWITCH]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::SCROLL, tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON, tag::LINK]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::SPAN]), parents: &[tag::TEXTAREA, tag::INPUT] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::LIST]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: Some(&[tag::WEBVIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::INPUT, tag::TEXTAREA]), parents: &[] },
    FieldAdmission { tags: Some(&[tag::VIEW, tag::BUTTON, tag::VECTOR, tag::CANVAS]), parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
    FieldAdmission { tags: None, parents: &[] },
];
