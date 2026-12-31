/**
 * Renders a GPU page in Node and drives it as a person would: find elements by role and accessible
 * name, by text or by test id, and act on them with the verbs device tests use (`click`, `fill`,
 * `type`, `press`, `selectOption`). Roles and names are the ones the engine gives a screen reader
 * and `t.app.view.getByRole`.
 */
import type { ClipboardContent, Env, HapticKind, HeldKeyName, KeyCommandName, Props, TextChangeEvent, VideoErrorCode, WebViewErrorCode, WebViewErrorReason } from "../index.js";
import type { ServedChannel, TestFile, ViewInput } from "./wire.js";

/** Roles `getByRole` finds; kept in parity with `@lingxia/test`'s `LocatorRole`. */
export type LocatorRole =
  | "button" | "link" | "textbox" | "checkbox" | "switch" | "slider"
  | Exclude<Props["role"], "spinbutton" | undefined>;

export type { ServedChannel, TestFile, ViewInput };

/** Player status snapshot fields simulated via `screen.video(element, { status })`. */
export interface TestVideoStatus {
  loadState?: "empty" | "metadata" | "ready";
  currentTime?: number;
  duration?: number | null;
  live?: boolean;
  canSeek?: boolean;
  paused?: boolean;
  ended?: boolean;
  buffering?: boolean;
  seeking?: boolean;
  bufferedAhead?: number;
  videoWidth?: number;
  videoHeight?: number;
  playbackRate?: number;
  volume?: number;
  muted?: boolean;
  quality?: string;
  qualities?: readonly string[];
  error?: { code: VideoErrorCode | `VIDEO_${string}`; message?: string; recoverable?: boolean } | null;
}

/** A `<video>` playback event simulated via `screen.video(element, { events })`. */
export type TestVideoEvent =
  | { type: "loadedmetadata"; duration?: number | null; videoWidth?: number; videoHeight?: number; live?: boolean }
  | { type: "play" | "playing" | "waiting" | "ended" }
  | { type: "pause"; reason?: "user" | "api" | "hidden" | "interrupted" | "replaced" | "parked" }
  | { type: "timeupdate" | "seeked"; currentTime: number }
  | { type: "ratechange"; playbackRate: number }
  | { type: "volumechange"; volume: number; muted: boolean }
  | { type: "qualitychange"; quality: string; auto?: boolean }
  | { type: "fullscreenchange"; fullscreen: boolean }
  | { type: "error"; code: VideoErrorCode | `VIDEO_${string}`; message?: string; recoverable?: boolean };

/** A `<webview>` event simulated via `screen.webview(element, event)`. */
export type TestWebViewEvent =
  /** What the box shows from now on, as the page reads it from `useWebView()`. A field left out is empty or false; `loading` is true while `pending`. */
  | { type: "state"; status: "pending" | "done" | "closed"; loading?: boolean; host?: string; canGoBack?: boolean; url?: string; title?: string }
  | { type: "state"; status: "failed"; error: { code: WebViewErrorCode; reason?: WebViewErrorReason; message?: string; recoverable: boolean }; canGoBack?: boolean }
  | { type: "load"; url: string; title?: string }
  | { type: "message"; data: unknown; origin?: string }
  | { type: "blocked"; url: string }
  | { type: "fullscreenchange"; fullscreen: boolean }
  | { type: "error"; code: WebViewErrorCode; reason?: WebViewErrorReason; message?: string; recoverable: boolean };

/**
 * An element on the screen. Its fields read the current render, so they follow each action; an
 * element whose place in the tree changed throws: query it again.
 */
export interface TestElement {
  /** The role `getByRole` finds it by; null for text, plain views and roles it does not take. */
  readonly role: LocatorRole | null;
  /** The accessible name, whitespace-collapsed: `aria-label` (an image's `alt`), else the text for roles named by content. */
  readonly name: string;
  /** The text it shows, its descendants' included, whitespace-collapsed. */
  readonly text: string;
  /** A text field's or select's value, a slider's or `aria-valuenow`'s number; null for the rest. */
  readonly value: string | number | null;
  /** A checkbox's or switch's state (`"mixed"` for a mixed checkbox), else `aria-checked`; null when it has none. */
  readonly checked: boolean | "mixed" | null;
  /** `disabled`, `aria-disabled` or inside an `inert` subtree. */
  readonly disabled: boolean;
  /** `aria-expanded`; null when not set. */
  readonly expanded: boolean | null;
  /** `aria-selected`; null when not set. */
  readonly selected: boolean | null;
  readonly testId: string | null;
}

/** `getByRole` options: the accessible name, whole after collapsing whitespace, or a pattern; the selected state, absent counting as not selected. */
export interface ByRoleOptions {
  name?: string | RegExp;
  selected?: boolean;
}

/** Where a press lands: one touch with no modifier keys by default; `text` is the `<text>` (by `id`) and offset under the finger. */
export interface ClickOptions {
  source?: "touch" | "mouse" | "pen" | "keyboard" | "assistive";
  detail?: number;
  shiftKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
  ctrlKey?: boolean;
  text?: { id: string; offset: number };
}

/** A point of the element's content box; `pageX`/`pageY` default to it, as Node lays nothing out. */
interface At {
  x: number;
  y: number;
  pageX?: number;
  pageY?: number;
  width: number;
  height: number;
}

/**
 * Queries throw on no match (listing what is on screen) and on several (naming each); `queryBy*`
 * return null for none. Text matches whole after collapsing whitespace, or by a pattern, on the
 * innermost element that holds it.
 *
 * Actions run the element's handler, as the host would deliver the input, and draw what it changed:
 * one that sets no cell leaves the screen as it was, as on a device. Gesture arbitration is native. Acting on a disabled element throws.
 */
export interface Screen {
  getByRole(role: LocatorRole, options?: ByRoleOptions): TestElement;
  queryByRole(role: LocatorRole, options?: ByRoleOptions): TestElement | null;
  getAllByRole(role: LocatorRole, options?: ByRoleOptions): TestElement[];
  queryAllByRole(role: LocatorRole, options?: ByRoleOptions): TestElement[];
  getByText(text: string | RegExp): TestElement;
  queryByText(text: string | RegExp): TestElement | null;
  getAllByText(text: string | RegExp): TestElement[];
  queryAllByText(text: string | RegExp): TestElement[];
  getByTestId(id: string): TestElement;
  queryByTestId(id: string): TestElement | null;

  /** A press: `onClick` of the element or the nearest one around it that has one; a checkbox or switch flips. */
  click(element: TestElement, options?: ClickOptions): void;
  /** Replaces a text field's value: pass `{ composing: true }` for unfinished text. */
  fill(element: TestElement, text: string, event?: Pick<TextChangeEvent, "composing">): void;
  /** Types `text` at the end of a text field's value: one `onChange` per character. */
  type(element: TestElement, text: string): void;
  /**
   * A key: on a text field, one its `keys` lists, at `selection` (default: where `selectText` left the caret, else the end); unless its handler
   * calls `preventDefault()`, Enter submits or breaks the line and Shift+Enter breaks it. Backspace, Delete,
   * ArrowLeft and ArrowRight act by themselves away from the edge, and their handlers hear them only there.
   * `event.edge` is told from the text alone: read from left to right, with a line for each line break. Return works even without `keys`. Enter or Space presses a button or link; Space
   * flips a checkbox or switch.
   */
  press(element: TestElement, key: string, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Holds a listed physical key until the callback finishes, even if it throws or rejects. */
  holdKey(element: TestElement, key: HeldKeyName, run: () => Promise<void>): Promise<void>;
  holdKey(element: TestElement, key: HeldKeyName, run: () => void): void;
  /** Chooses a select's option by value, else by label. */
  selectOption(element: TestElement, value: string): void;
  /** Flips a checkbox or switch; with `checked`, throws when it is already so, or is not so afterwards (a controlled `onChange` that did not update `value`). */
  toggle(element: TestElement, checked?: boolean): void;
  /** A slider's `onChange`; the value snaps to the step. */
  slide(element: TestElement, value: number): void;
  /** `onSubmit`, by default with the field's current value. */
  submit(element: TestElement, text?: string): void;
  /** A `<button repeat>` held for `ms` past the long-press time: a press now, one every 100 ms after, then the release. */
  hold(element: TestElement, ms: number): void;
  /** `onFocus`. A text field's `focusVisible` is always true; a control's is `visible` (a key moved it), false by default; `relatedId` is where focus came from. */
  focus(element: TestElement, options?: { visible?: boolean; relatedId?: string }): void;
  /** `onBlur`, with `focusVisible` as `focus` reports it; `relatedId` is where focus went. */
  blur(element: TestElement, options?: { visible?: boolean; relatedId?: string }): void;
  /** The person moves the caret to `start`, or selects `start..end`: `onSelectionChange`, with the caret's laid-out `line` of `lineCount` when given. */
  selectText(element: TestElement, start: number, end?: number, lines?: { line: number; lineCount: number }): void;
  /** A paste: `onPaste` hears it first, then, unless it called `preventDefault()`, the plain text goes in at `selection` (default: where `selectText` left the caret, else the end) as `onChange`. Without text, nothing changes. */
  paste(element: TestElement, clipboard: { text: string; html?: string; files?: readonly TestFile[]; plain?: boolean; selection?: { start: number; end: number } }): { prevented: boolean };
  /** Undo asked for in an editor: its `onUndo` hears it, or, after `type` with `composing`, the field takes the composition back instead. What the field then does by itself is not played, since a page test keeps no typing history. `selection` as in `paste`. */
  undo(element: TestElement, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Redo asked for in an editor; as `undo`. */
  redo(element: TestElement, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Copy asked for in an editor: its `onCopy` hears it first, then, unless it prevented that or called `copy()`, the selected text lands on `clipboard`. `selection` as in `paste`. */
  copy(element: TestElement, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Cut asked for in an editor: as `copy` with its `onCut`, and unprevented the selected text then goes as `onChange`. */
  cut(element: TestElement, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Select all asked for in an editor: its `onSelectAll` hears it first, then, unless it called `preventDefault()`, the whole text is selected, as with `selectText`. `selection` as in `paste`. */
  selectAll(element: TestElement, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Files dragged from the desktop and dropped: `onDropOver` hears `over: true` then `false`, then `onDrop` the files; `omitted` adds `"files"`. */
  drop(element: TestElement, files: readonly TestFile[], options?: { omitted?: boolean }): void;
  /** A file drag entering an `onDrop` view (`over`, the default) or leaving it without a drop: its `onDropOver`. */
  dragOver(element: TestElement, over?: boolean): void;
  /** An `<image>` loading, or failing with an `ImageError` of `code` (`E_NETWORK` unless given), with the reason the host gives that code. */
  image(element: TestElement, outcome: "load" | "error", code?: "E_INVALID_ARG" | "E_NOT_FOUND" | "E_NETWORK" | "E_QUOTA" | "E_NOT_SUPPORTED" | "E_INVALID_DATA"): void;
  /** Delivers `<video>` status updates and playback events (`play`, `timeupdate`, `loadedmetadata`, `error`, …) to a `<video>` element. */
  video(element: TestElement, update: { status?: TestVideoStatus; events?: readonly TestVideoEvent[] }): void;
  /** Delivers one or more `<webview>` events (`state`, `load`, `message`, `blocked`, `fullscreenchange`, `error`) to a `<webview>` element; its `useWebView()` handle is `done` after a `load`, `failed` after an `error`, and whatever a `state` says. */
  webview(element: TestElement, event: TestWebViewEvent | readonly TestWebViewEvent[]): void;
  /** What the page asked of the document in this `<webview>` since the last call, in order; nothing answers, so send the `state` that follows. */
  takeWebViewCommands(element: TestElement): Array<"reload" | "goBack">;
  /** A `<scroll>`/`<List>`'s `scrollEdgeAction`: the content arrived at `edge` (`at`, the default) or left it; `layout` reports an edge still at after the content changed. */
  scrollEdge(element: TestElement, edge: "start" | "end", at?: boolean, reason?: "scroll" | "layout"): void;
  /** A `<scroll>`/`<List>`'s `onVisibleChange` with these children on screen, in order: an element by `id`, a `List` row by `index`. */
  visible(element: TestElement, items: ReadonlyArray<{ id?: string; index?: number; ratio: number; top: number }>): void;
  /** A snapping `<scroll>` coming to rest on snap point `index`. */
  snap(element: TestElement, index: number): void;
  /** An `onPointer` event; `pointerId` defaults to 0, `button` to `primary`, `pointerType` to `touch` (`mouse` for `middle`), `timeStamp` to the test clock. */
  pointer(element: TestElement, event: At & { phase: "down" | "move" | "up" | "cancel" | "hover" | "leave" | "hold"; pointerId?: number; button?: "primary" | "middle"; pointerType?: "touch" | "mouse" | "pen"; pressure?: number; taps?: number; velocityX?: number; velocityY?: number; shiftKey?: boolean; altKey?: boolean; metaKey?: boolean; ctrlKey?: boolean; samples?: { x: number; y: number; pageX: number; pageY: number; pressure?: number; timeStamp: number }[]; timeStamp?: number }): void;
  /** An `onPinch` event; `phase` defaults to `move`, `scale` to 1, `source` to `touch`. */
  pinch(element: TestElement, event: At & { phase?: "start" | "move" | "end" | "cancel"; scale?: number; panX?: number; panY?: number; source?: "touch" | "trackpad" | "mouse" | "keyboard"; velocityX?: number; velocityY?: number; timeStamp?: number }): void;
  /** An `onWheel` event, `deltaX`/`deltaY` in px; `phase` defaults to `move`. */
  wheel(element: TestElement, event: At & { phase?: "start" | "move" | "end"; deltaX?: number; deltaY?: number; momentum?: boolean; shiftKey?: boolean; altKey?: boolean; metaKey?: boolean; ctrlKey?: boolean; timeStamp?: number }): void;
  /** One `onAdjust` step, as an arrow key or a screen reader's adjust sends it. */
  adjust(element: TestElement, direction: "increment" | "decrement"): void;
  /** Lays the element out at this content size, with its content's min- and max-content widths and whether a text is cut: its `onLayout` and a `useElement()` handle's `box` take it. */
  layout(element: TestElement, box: { width: number; height: number; minContentWidth?: number; maxContentWidth?: number; truncated?: boolean }): void;
  /** A `drag` element's gesture: `start`, `end` (`index`, `velocity`) or `settle` (`index`, `hidden`). */
  drag(element: TestElement, event: { phase: "start" | "end" | "settle"; index?: number; velocity?: number; hidden?: boolean }): void;
  /** An `onReorder` element's drop: the child at `fromIndex` dropped at place `toIndex`. */
  reorder(element: TestElement, fromIndex: number, toIndex: number): void;

  /** The Back or Escape a device sends: closes the topmost overlay; false when none was open. */
  escape(reason?: "escape" | "back" | "dismiss"): boolean;
  /** Simulates a host leave request (`"back"` or `"home"`), dispatching to `useBackHandler` and `useConfirmLeave`. */
  requestLeave(reason?: "back" | "home"): void;
  /** Runs the page's `useKeyCommand` for a key (`"Mod+K"`, `"ChannelUp"`), as if no editor were focused; a media key no binding takes goes to the page's player; false when nothing takes it. */
  command(key: KeyCommandName): boolean;
  /** The pulse a handler asked for with `haptics()` since the last call; `null` for none. */
  haptics(): HapticKind | null;
  /** What went on the clipboard, by the page's `copy` or a field's own, oldest first; each succeeds. */
  readonly clipboard: readonly ClipboardContent[];
  /** The other messages the page sent (`nav.go`, …), unanswered, oldest first. */
  takeRequests(): Array<{ kind: string; [field: string]: unknown }>;
  /** The test's clock, epoch ms. */
  readonly now: number;
  /**
   * Moves the clock on by `ms`: `useNow` re-renders when its step changes, and each `useTimer` and
   * `useEvery` that comes due on the way runs at its own time, in order, and what it changed is drawn.
   * Nothing fires without it. A timer callback that throws, or more than 1000 runs in one step, throws here.
   */
  advance(ms: number): void;
  /** Merges `data` and `env` into the current view and re-renders; local state is kept. */
  rerender(view: ViewInput): void;
  /** Waits until the page's action answers, channel frames and the promises they settle have run out, drawing what they change. */
  settle(): Promise<void>;
  /** Settles pending work and retries `assertion` while advancing the test clock by `stepMs` (default 50 ms) up to `timeoutMs` (default 1000 ms). */
  waitFor<T>(assertion: () => T | Promise<T>, options?: { timeoutMs?: number; stepMs?: number }): Promise<T>;
}

/** A phone: 390×844 light, ltr, `en-US`, coarse pointer, no insets; `overrides` replace fields. */
export function defaultEnv(overrides?: Partial<Env>): Env;

/**
 * Builds a GPU page with the View compiler and renders it in Node. `root` is its project (default: the
 * nearest directory with a package.json or lxapp.json). `messages` is what `t` reads: a compiled i18n
 * `index.js`, or a `.lingxia/i18n/build`; by default the project's, once `lingxia gen` wrote it (a project
 * with `i18n/` and none throws); `null` for none.
 */
export function render(page: string, view?: ViewInput, options?: { root?: string; messages?: string | null }): Promise<Screen>;
