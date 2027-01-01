// Generated from contracts/view/schema.json; do not edit.
// The frame contract the Harmony SDK decodes: snapshot = FrameSnapshot, semanticNode = SemanticNode, automationRequest = AutomationRequest, automationElement = AutomationElement, automationQueryAll = AutomationQueryAll, automationTree = AutomationTree, automationFrame = AutomationFrame, automationCall = AutomationCall, automationResult = AutomationResult, inputRequest = InputRequest, inputReply = InputReply, copySelection = CopyReply, semanticRoots = SemanticRoots, textMenu = TextMenu.

/** IEEE-754 safe integer bounds for JSON-carried `u64`, `usize` and `i64` fields. */
export class GpuFrameLimits {
  static readonly MAX_SAFE_INTEGER: number = 9007199254740991;
  static readonly MIN_SAFE_INTEGER: number = -9007199254740991;
}

/** `VideoOrientation` values. */
export class GpuFrameVideoOrientationValues {
  static readonly LANDSCAPE: string = "landscape";
  static readonly PORTRAIT: string = "portrait";
}

/** `ScrollAxis` values. */
export class GpuFrameScrollAxisValues {
  static readonly HORIZONTAL: string = "horizontal";
  static readonly VERTICAL: string = "vertical";
}

/** `Keyboard` values. */
export class GpuFrameKeyboardValues {
  static readonly TEXT: string = "text";
  static readonly NUMBER: string = "number";
  static readonly EMAIL: string = "email";
  static readonly PHONE: string = "phone";
  static readonly SEARCH: string = "search";
  static readonly DECIMAL: string = "decimal";
}

/** `Capitalize` values. */
export class GpuFrameCapitalizeValues {
  static readonly NONE: string = "none";
  static readonly SENTENCES: string = "sentences";
  static readonly WORDS: string = "words";
  static readonly CHARACTERS: string = "characters";
}

/** `ReturnKey` values. */
export class GpuFrameReturnKeyValues {
  static readonly NEWLINE: string = "newline";
  static readonly DONE: string = "done";
  static readonly GO: string = "go";
  static readonly NEXT: string = "next";
  static readonly PREVIOUS: string = "previous";
  static readonly SEARCH: string = "search";
  static readonly SEND: string = "send";
}

/** `PickerKind` values. */
export class GpuFramePickerKindValues {
  static readonly DATE: string = "date";
  static readonly TIME: string = "time";
}

/** `MenuAction` values. */
export class GpuFrameMenuActionValues {
  static readonly CUT: string = "cut";
  static readonly COPY: string = "copy";
  static readonly PASTE: string = "paste";
  static readonly SELECT_ALL: string = "selectAll";
  static readonly UNDO: string = "undo";
  static readonly REDO: string = "redo";
}

/** `GlassTier` values. */
export class GpuFrameGlassTierValues {
  static readonly SOLID: string = "solid";
  static readonly GLASS: string = "glass";
}

/** `GlassSolidBy` values. */
export class GpuFrameGlassSolidByValues {
  static readonly CPU: string = "cpu";
  static readonly ACCESSIBILITY: string = "accessibility";
  static readonly THEME: string = "theme";
  static readonly TEST: string = "test";
  static readonly DEVICE: string = "device";
  static readonly SIZE: string = "size";
}

/** `SemanticAction` variants, by its `kind` key. */
export class GpuFrameSemanticActionKinds {
  static readonly CLICK: string = "click";
  static readonly SCROLL_FORWARD: string = "scroll-forward";
  static readonly SCROLL_BACKWARD: string = "scroll-backward";
  static readonly SET_TEXT: string = "set-text";
  static readonly SET_SELECTION: string = "set-selection";
  static readonly SET_PROGRESS: string = "set-progress";
  static readonly SHOW_ON_SCREEN: string = "show-on-screen";
  static readonly COPY: string = "copy";
  static readonly CUT: string = "cut";
  static readonly PASTE: string = "paste";
  static readonly CUSTOM: string = "custom";
  static readonly DISMISS: string = "dismiss";
  static readonly ZOOM_IN: string = "zoom-in";
  static readonly ZOOM_OUT: string = "zoom-out";
  static readonly MOVE_BACKWARD: string = "move-backward";
  static readonly MOVE_FORWARD: string = "move-forward";
}

/** `AutomationRequest` variants, by its `op` key. */
export class GpuFrameAutomationRequestKinds {
  static readonly QUERY: string = "query";
  static readonly ACT: string = "act";
  static readonly TREE: string = "tree";
  static readonly FRAME: string = "frame";
  static readonly HUD: string = "hud";
  static readonly ACTION: string = "action";
  static readonly DATA: string = "data";
  static readonly RESULT: string = "result";
}

/** `InputRequest` variants, by its `op` key. */
export class GpuFrameInputRequestKinds {
  static readonly DRAG_HIT_TEST: string = "dragHitTest";
  static readonly HIT_TEST: string = "hitTest";
  static readonly FOCUS: string = "focus";
  static readonly QUERY: string = "query";
  static readonly BLUR: string = "blur";
  static readonly EDIT: string = "edit";
  static readonly PASTE: string = "paste";
}

/** `InputEdit` variants, by its `op` key. */
export class GpuFrameInputEditKinds {
  static readonly SELECTION: string = "selection";
  static readonly COMPOSITION: string = "composition";
  static readonly REPLACE: string = "replace";
  static readonly MOVE: string = "move";
  static readonly SELECT_ALL: string = "selectAll";
  static readonly FINISH_COMPOSITION: string = "finishComposition";
  static readonly RETURN_KEY: string = "returnKey";
  static readonly UNDO: string = "undo";
  static readonly REDO: string = "redo";
  static readonly COPY: string = "copy";
  static readonly CUT: string = "cut";
  static readonly DELETE_SURROUNDING: string = "deleteSurrounding";
}

/** `AutomationAction` variants, by its `kind` key. */
export class GpuFrameAutomationActionKinds {
  static readonly CLICK: string = "click";
  static readonly FILL: string = "fill";
  static readonly TYPE: string = "type";
  static readonly SCROLL: string = "scroll";
  static readonly PRESS: string = "press";
  static readonly SELECT: string = "select";
  static readonly DBLCLICK: string = "dblclick";
  static readonly ACTION: string = "action";
}

/** `TextMenuTarget` variants, by its `kind` key. */
export class GpuFrameTextMenuTargetKinds {
  static readonly TEXT: string = "text";
  static readonly EDITOR: string = "editor";
}

/** `FrameSnapshot` in the frame contract. */
export interface GpuFrameFrameSnapshot {
  generation: number;
  nodes: GpuFrameNode[];
  images: GpuFrameImageSource[];
  metrics: GpuFrameFrameMetrics;
  feedback: GpuFrameFeedbackStyle;
}

/** `ImageSource` in the frame contract. */
export interface GpuFrameImageSource {
  source: string;
  retryKey: string;
}

/** `FrameMetrics` in the frame contract. */
export interface GpuFrameFrameMetrics {
  generation: number;
  totalUs: number;
  viewUs: number;
  viewEvalUs: number;
  viewTransferUs: number;
  viewDecodeUs: number;
  wireValues: number;
  layoutUs: number;
  textUs: number;
  composeUs: number;
  buildUs: number;
  viewPasses: number;
  layoutPasses: number;
  nodes: number;
  paints: number;
  animationFrames: number;
  frameCallbacks: number;
  ghosts?: number | null;
  layoutMotions?: number | null;
  cost: GpuFrameFrameCost;
  imageCacheBytes?: number | null;
  imageBitmapBytes?: number | null;
  presenterSingleTarget?: boolean | null;
  activations?: number | null;
  droppedActivations?: number | null;
  composite?: GpuFrameCompositeStats | null;
  backdropCache?: GpuFrameBackdropCacheStats | null;
  viewPhases?: GpuFrameViewPhases | null;
  videoOrientation?: string | null;
  videoFullscreen?: boolean | null;
  topLayerOpen?: boolean | null;
  chromeSnapshot?: number | null;
  renderer?: string | null;
  renderThread?: boolean | null;
  backend?: string | null;
}

/** `ViewPhases` in the frame contract. */
export interface GpuFrameViewPhases {
  render: number;
  resolve: number;
  recall: number;
  rows: number;
  encode: number;
  windows: number;
  commit: number;
  h: number;
}

/** `FrameCost` in the frame contract. */
export interface GpuFrameFrameCost {
  nodes: number;
  paints: number;
  glyphs: number;
  vectorElements: number;
  layers: number;
  backdrops: number;
  shadows: number;
  images: number;
  imagePixels: number;
  outlineGlyphs: number;
}

/** `FeedbackStyle` in the frame contract. */
export interface GpuFrameFeedbackStyle {
  pressOverlay: number;
  focusRing: number;
  focusRingWidth: number;
  selectionHandle: number;
  noticeBackground: number;
  noticeText: number;
}

/** `Node` in the frame contract. */
export interface GpuFrameNode {
  identity: string;
  tag: string;
  testId: string;
  text: string;
  bounds: number[];
  visibleBounds: number[];
  selectable?: string | null;
  textSelection?: GpuFrameInputGeometry | null;
  selectionRange?: number[] | null;
  hitRects?: number[][] | null;
  clips?: GpuFrameClip[] | null;
  scroll?: GpuFrameScroll | null;
  onClick?: number | null;
  checked?: boolean | null;
  mixed?: boolean | null;
  range?: GpuFrameSlider | null;
  scrollParent?: string | null;
  accessibilityLabel?: string | null;
  accessibilityHidden?: boolean | null;
  role?: string | null;
  headingLevel?: number | null;
  ariaLevel?: number | null;
  ariaCurrent?: string | null;
  liveRegion?: string | null;
  select?: GpuFrameSelect | null;
  buttonContent?: string | null;
  radii?: number[][] | null;
  radius: number;
  contentClip?: GpuFrameClip | null;
  controlBounds?: number[] | null;
  input?: GpuFrameInput | null;
  clipsChildren?: boolean | null;
  pressedStyle?: boolean | null;
  focusStyle?: boolean | null;
  order: number;
}

/** `Clip` in the frame contract. */
export interface GpuFrameClip {
  radii?: number[][] | null;
  bounds: number[];
  radius: number;
  transform?: number[] | null;
}

/** `Scroll` in the frame contract. */
export interface GpuFrameScroll {
  rtl?: boolean | null;
  contain?: boolean | null;
  axis: string;
  id: string;
  parent?: string | null;
  offset: number;
  maxOffset: number;
}

/** `InputGeometry` in the frame contract. */
export interface GpuFrameInputGeometry {
  anchor: number[];
  caret: number[];
  contentBounds: number[];
  selection: number[][];
  composition: number[][];
}

/** `Slider` in the frame contract. */
export interface GpuFrameSlider {
  min: number;
  max: number;
  step: number;
  value: number;
  inset: number[];
  enabled: boolean;
  onChange?: number | null;
  secondary?: number | null;
  text?: string | null;
}

/** `Select` in the frame contract. */
export interface GpuFrameSelect {
  options: GpuFrameSelectOption[];
  selected?: number | null;
  onSelect?: number | null;
}

/** `SelectOption` in the frame contract. */
export interface GpuFrameSelectOption {
  value: string;
  label: string;
  enabled: boolean;
  group?: string | null;
}

/** `Input` in the frame contract. */
export interface GpuFrameInput {
  value: string;
  placeholder: string;
  secure: boolean;
  keyboard: string;
  autoFocus: boolean;
  submitOnEnter: boolean;
  enabled: boolean;
  onInput?: number | null;
  onSubmit?: number | null;
  onPaste?: number | null;
  maxLength?: number | null;
  autoComplete?: string | null;
  enterKeyHint?: string | null;
  autoCapitalize?: string | null;
  spellCheck?: boolean | null;
  min?: Object | null;
  max?: Object | null;
  step?: number | null;
  readOnly?: boolean | null;
  picker?: string | null;
  edit?: GpuFrameEdit | null;
  editToken?: number | null;
  geometry?: GpuFrameInputGeometry | null;
  scrollOffset: number[];
  ime: GpuFrameIme;
  raiseKeyboard: boolean;
}

/** `Edit` in the frame contract. */
export interface GpuFrameEdit {
  text: string;
  selection: number[];
  composition?: number[] | null;
  focused: boolean;
  canUndo: boolean;
  canRedo: boolean;
  canCopy?: boolean | null;
  canCut?: boolean | null;
}

/** `Ime` in the frame contract. */
export interface GpuFrameIme {
  keyboard: string;
  secure: boolean;
  multiline: boolean;
  capitalize: string;
  suggestions: boolean;
  returnKey: string;
  returnInsertsNewline: boolean;
  hideOnSubmit: boolean;
  picker?: string | null;
  autoComplete?: string | null;
  maxLength?: number | null;
}

/** `SemanticNode` in the frame contract. */
export interface GpuFrameSemanticNode {
  id: number;
  index: number;
  role: string;
  name: string;
  text: string;
  testId: string;
  bounds: number[];
  visible: boolean;
  enabled: boolean;
  focusable: boolean;
  clickable: boolean;
  focused: boolean;
  checked?: boolean | null;
  mixed?: boolean | null;
  scrollable: boolean;
  range?: GpuFrameSemanticRange | null;
  textField?: GpuFrameTextField | null;
  parent?: number | null;
  children: number[];
  position?: number[] | null;
  actions: GpuFrameSemanticAction[];
  headingLevel?: number | null;
  level?: number | null;
  current?: string | null;
  liveRegion?: string | null;
  textSelection?: number[] | null;
  pressed?: boolean | null;
  selected?: boolean | null;
  expanded?: boolean | null;
  busy?: boolean | null;
  value?: string | null;
  scroll?: GpuFrameScrollPosition | null;
  description?: string | null;
  invalid?: boolean | null;
  required?: boolean | null;
  controls?: number[] | null;
  autocomplete?: string | null;
  sort?: string | null;
  readOnly?: boolean | null;
}

/** `SemanticRange` in the frame contract. */
export interface GpuFrameSemanticRange {
  min: number;
  max: number;
  value: number;
}

/** `TextField` in the frame contract. */
export interface GpuFrameTextField {
  text: string;
  hint: string;
  secure: boolean;
  multiline: boolean;
  selection?: number[] | null;
}

/** `ScrollPosition` in the frame contract. */
export interface GpuFrameScrollPosition {
  offset: number;
  maxOffset: number;
  horizontal: boolean;
}

/** `SemanticAction` in the frame contract. */
export interface GpuFrameSemanticAction {
  kind: string;
  index?: number | null;
  label?: string | null;
}

/** `AutomationRequest` in the frame contract. */
export interface GpuFrameAutomationRequest {
  op: string;
  css?: string | null;
  index?: number | null;
  all?: boolean | null;
  maxText?: number | null;
  action?: GpuFrameAutomationAction | null;
  windowMs?: number | null;
  on?: boolean | null;
  name?: string | null;
  args?: Object | null;
  call?: number | null;
}

/** `InputRequest` in the frame contract. */
export interface GpuFrameInputRequest {
  op: string;
  identity?: string | null;
  generation?: number | null;
  token?: number | null;
  point?: number[] | null;
  edge?: number[] | null;
  word?: boolean | null;
  edits?: GpuFrameInputEdit[] | null;
  submit?: boolean | null;
  text?: string | null;
  html?: string | null;
  plain?: boolean | null;
  files?: GpuFrameHostFile[] | null;
  omitted?: string[] | null;
}

/** `HostFile` in the frame contract. */
export interface GpuFrameHostFile {
  path: string;
  type: string;
  name?: string | null;
  size: number;
}

/** `FileDrop` in the frame contract. */
export interface GpuFrameFileDrop {
  files: GpuFrameHostFile[];
  omitted?: string[] | null;
}

/** `InputEdit` in the frame contract. */
export interface GpuFrameInputEdit {
  op: string;
  anchor?: number | null;
  focus?: number | null;
  start?: number | null;
  end?: number | null;
  text?: string | null;
  cursor?: number | null;
  composing?: boolean | null;
  unit?: string | null;
  toward?: string | null;
  act?: string | null;
  before?: number | null;
  after?: number | null;
  codePoints?: boolean | null;
}

/** `AutomationCall` in the frame contract. */
export interface GpuFrameAutomationCall {
  call: number;
}

/** `AutomationResult` in the frame contract. */
export interface GpuFrameAutomationResult {
  done: boolean;
  value?: Object | null;
}

/** `AutomationAction` in the frame contract. */
export interface GpuFrameAutomationAction {
  kind: string;
  force?: boolean | null;
  text?: string | null;
  key?: string | null;
  value?: string | null;
  name?: string | null;
}

/** `AutomationElement` in the frame contract. */
export interface GpuFrameAutomationElement {
  exists: boolean;
  renderer: string;
  ref?: string | null;
  index: number;
  count: number;
  tag?: string | null;
  type?: string | null;
  id?: string | null;
  name?: string | null;
  role?: string | null;
  ariaLabel?: string | null;
  description?: string | null;
  placeholder?: string | null;
  visible: boolean;
  inViewport: boolean;
  enabled: boolean;
  editable: boolean;
  focused?: boolean | null;
  checked?: boolean | null;
  pressed?: boolean | null;
  selected?: boolean | null;
  expanded?: boolean | null;
  busy?: boolean | null;
  text?: string | null;
  textTruncated?: boolean | null;
  value?: string | null;
  valueTruncated?: boolean | null;
  rect?: GpuFrameAutomationRect | null;
  visibleRect?: GpuFrameAutomationArea | null;
  targetRect?: GpuFrameAutomationArea | null;
  selection?: number[] | null;
  attributes?: Object | null;
  resolvedStyle?: GpuFrameAutomationResolvedStyle | null;
  opacity?: number | null;
  sticky?: GpuFrameAutomationSticky | null;
}

/** `AutomationSticky` in the frame contract. */
export interface GpuFrameAutomationSticky {
  x?: string | null;
  y?: string | null;
}

/** `AutomationQueryAll` in the frame contract. */
export interface GpuFrameAutomationQueryAll {
  count: number;
  renderer: string;
  items: GpuFrameAutomationElement[];
}

/** `AutomationFrame` in the frame contract. */
export interface GpuFrameAutomationFrame {
  renderer: string;
  page: string;
  commit: number;
  firstPresentAt?: number | null;
  firstPresentEpochMs?: number | null;
  lastPresentAt?: number | null;
  lastPresentEpochMs?: number | null;
  frames: number;
  owed: boolean;
  workerQueueUs: GpuFrameQueueTimes;
  evalMs: GpuFrameEvalTimes;
  imageCacheBytes: number;
  imageCacheEntries: number;
  imageBitmapBytes: number;
  animationFrames: number;
  frameCallbacks: number;
  wakeups: number;
  /** Raw: the reveal watchdog's diagnostics; no adapter reads it. */
  reveal: Object;
  hud: boolean;
  nodes?: number | null;
  pacing: GpuFrameFramePacing;
  composite?: GpuFrameCompositeStats | null;
  backdropCache?: GpuFrameBackdropCacheStats | null;
  held: number;
  failure?: string | null;
  stalled: boolean;
  budget: GpuFrameFrameBudget;
  chromeSnapshot: number;
  /** Raw: a list of composite draw records when the frame composites, else per-pass timing pairs in µs; renderer diagnostics no adapter reads. */
  passes?: Object | null;
  pointer?: string | null;
  presentUs?: number[] | null;
  profile: string;
  stagesMs?: GpuFrameStageMedians | null;
  transition?: GpuFrameTransitionMetrics | null;
  /** Raw: the GPU video players' diagnostics (first-frame phases, rebinds, quality switches); its shape follows the video renderer, and no adapter reads it. */
  video?: Object | null;
  audio?: Object | null;
  webgpu?: GpuFrameWebGpuStats | null;
  content?: GpuFrameAutomationContent | null;
  glass?: GpuFrameGlassDrawn | null;
}

/** `WebGpuStats` in the frame contract. */
export interface GpuFrameWebGpuStats {
  devices: number;
  allocatedBytes: number;
  lostTotal: number;
  canvases: GpuFrameWebGpuCanvasStats[];
}

/** `WebGpuCanvasStats` in the frame contract. */
export interface GpuFrameWebGpuCanvasStats {
  name?: string | null;
  frames: number;
}

/** `AutomationContent` in the frame contract. */
export interface GpuFrameAutomationContent {
  area: GpuFrameAutomationArea;
  canvas: string;
}

/** `FrameBudget` in the frame contract. */
export interface GpuFrameFrameBudget {
  overruns: number;
}

/** `RevisionCosts` in the frame contract. */
export interface GpuFrameRevisionCosts {
  changed: GpuFrameRevisionGroup;
  repeated: GpuFrameRevisionGroup;
}

/** `RevisionGroup` in the frame contract. */
export interface GpuFrameRevisionGroup {
  frames: number;
  workerP95?: number | null;
}

/** `StageMedians` in the frame contract. */
export interface GpuFrameStageMedians {
  frames: number;
  total: number;
  view: number;
  viewEval: number;
  viewTransfer?: number | null;
  viewDecode?: number | null;
  byRevision?: GpuFrameRevisionCosts | null;
  layout: number;
  text: number;
  compose: number;
  build: number;
  viewPasses: number;
  layoutPasses: number;
  queue: number;
  worker: number;
  wait: number;
  main: number;
  gpuScene: number;
  gpuEncode: number;
  gpuSubmit: number;
  gpuPresent: number;
  mainWork: number;
  viewPhases?: GpuFramePhaseMedians | null;
}

/** `PhaseMedians` in the frame contract. */
export interface GpuFramePhaseMedians {
  frames: number;
  eval: number;
  render: number;
  resolve: number;
  recall: number;
  rows: number;
  encode: number;
  vnodes: number;
}

/** `TransitionMetrics` in the frame contract. */
export interface GpuFrameTransitionMetrics {
  kind: string;
  durationMs?: number | null;
  frames: number;
  movingFrames: number;
  firstMoveMs?: number | null;
  atMs?: number | null;
}

/** `QueueTimes` in the frame contract. */
export interface GpuFrameQueueTimes {
  last: number;
  p50: number;
  max: number;
}

/** `CompositeStats` in the frame contract. */
export interface GpuFrameCompositeStats {
  draws: number;
  drawPixels: number;
  contentSceneUs: number;
  compositeSceneUs: number;
  encodeUs: number;
  submitUs: number;
  submits: number;
  clears: number;
  copies: number;
  copyPixels: number;
  backdropHits: number;
  backdropMisses: number;
  capturePixels: number;
  filterPixels: number;
  flattened: number;
}

/** `BackdropCacheStats` in the frame contract. */
export interface GpuFrameBackdropCacheStats {
  filtered: number;
  cached: number;
  cachedBytes: number;
}

/** `EvalTimes` in the frame contract. */
export interface GpuFrameEvalTimes {
  last: number;
  max: number;
}

/** `FramePacing` in the frame contract. */
export interface GpuFrameFramePacing {
  windowMs: number;
  frames: number;
  samples: number;
  refreshMs?: number | null;
  frameTimeMs?: GpuFramePercentiles | null;
  fps?: number | null;
  dropped: number;
  jank: number;
  late: number;
  cpuMs?: GpuFramePercentiles | null;
  queueMs?: GpuFramePercentiles | null;
  gpuMs?: GpuFramePercentiles | null;
  inputToPresent: GpuFrameInputLatency;
  firstPresentMs?: number | null;
  firstPresentReason?: string | null;
  reveals: number;
  revealMs?: GpuFramePercentiles | null;
  overruns: number;
}

/** `Percentiles` in the frame contract. */
export interface GpuFramePercentiles {
  p50: number;
  p95: number;
  p99: number;
  max: number;
}

/** `InputLatency` in the frame contract. */
export interface GpuFrameInputLatency {
  count: number;
  lastMs?: number | null;
  ms?: GpuFramePercentiles | null;
}

/** `AutomationArea` in the frame contract. */
export interface GpuFrameAutomationArea {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** `AutomationResolvedStyle` in the frame contract. */
export interface GpuFrameAutomationResolvedStyle {
  radius: number;
  radii?: number[][] | null;
  backgroundColor?: string | null;
  color?: string | null;
  borderColor?: string | null;
  opacity?: number | null;
  fontSize?: number | null;
  fontWeight?: number | null;
  fontFamily?: string | null;
}

/** `AutomationRect` in the frame contract. */
export interface GpuFrameAutomationRect {
  left: number;
  top: number;
  width: number;
  height: number;
  right: number;
  bottom: number;
  centerX: number;
  centerY: number;
  viewportWidth: number;
  viewportHeight: number;
}

/** `AutomationTree` in the frame contract. */
export interface GpuFrameAutomationTree {
  renderer: string;
  nodes: GpuFrameAutomationTreeNode[];
}

/** `AutomationTreeNode` in the frame contract. */
export interface GpuFrameAutomationTreeNode {
  role: string;
  name: string;
  ref: string;
  testId?: string | null;
  bounds: number[];
  disabled?: boolean | null;
  focused?: boolean | null;
  offscreen?: boolean | null;
  checked?: boolean | null;
  mixed?: boolean | null;
  pressed?: boolean | null;
  selected?: boolean | null;
  expanded?: boolean | null;
  busy?: boolean | null;
  invalid?: boolean | null;
  required?: boolean | null;
  description?: string | null;
  controls?: string[] | null;
  autocomplete?: string | null;
  inputmode?: string | null;
  level?: number | null;
  value?: Object | null;
  scroll?: number[] | null;
  children?: GpuFrameAutomationTreeNode[] | null;
}

/** `InputReply` in the frame contract. */
export interface GpuFrameInputReply {
  token?: number | null;
  state?: GpuFrameEditorState | null;
  needsViewRender?: boolean | null;
  movedTo?: string | null;
  hideOnSubmit?: boolean | null;
  selection?: number[] | null;
}

/** `EditorState` in the frame contract. */
export interface GpuFrameEditorState {
  text: string;
  selection: number[];
  composition?: number[] | null;
  focused: boolean;
  canUndo: boolean;
  canRedo: boolean;
  canCopy?: boolean | null;
  canCut?: boolean | null;
}

/** `CopyReply` in the frame contract. */
export interface GpuFrameCopyReply {
  text?: string | null;
}

/** `SemanticRoots` in the frame contract. */
export interface GpuFrameSemanticRoots {
  roots: number[];
  inputFocus?: number | null;
  accessibilityFocus?: number | null;
}

/** `TextMenu` in the frame contract. */
export interface GpuFrameTextMenu {
  target: GpuFrameTextMenuTarget;
  anchor: number[];
  actions: string[];
}

/** `TextMenuTarget` in the frame contract. */
export interface GpuFrameTextMenuTarget {
  kind: string;
  identity?: string | null;
}

/** `GlassDrawn` in the frame contract. */
export interface GpuFrameGlassDrawn {
  page?: string | null;
  bar?: string | null;
  solidBy?: string | null;
}
