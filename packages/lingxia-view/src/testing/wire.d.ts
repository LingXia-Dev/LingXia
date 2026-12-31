/**
 * The View test host at the wire: decoded nodes with their props by wire field name, raw dispatch
 * and untyped events. Unstable, for the engine and component libraries; an lxapp's tests use
 * `@lingxia/view/testing`.
 */
import type { ClipboardContent, Env, HapticKind, HeldKeyName, KeyCommandName, PageChannel, TextChangeEvent } from "../index.js";

/** A decoded wire node: the element, its test id, own text and the props it sent, by field name. */
export interface WireNode {
  tag: string;
  key: string | null;
  testId: string | null;
  text: string | null;
  props: Record<string, any>;
  children: WireNode[];
  /** Non-enumerable; null at the root. */
  readonly parent: WireNode | null;
}

/** The page's runtime, isolated in its own context. */
export type Host = object;

/** Logic's end of a page channel, as a `channels` handler gets it; its `send` reaches the page's `onData`. */
export type ServedChannel = PageChannel<unknown, unknown>;

/**
 * `env` defaults to `defaultEnv()`; the fields given replace its own. `actions` and `channels` play
 * Logic's side of the page bridge: each name is in the page's action catalog, so `useRead`,
 * `useAction` and `useChannel` take it. An action is called with a copy of its params as the page
 * sends it and `{ signal }`, which aborts when the page cancels the call, as Logic's action gets them;
 * its value (or promise) answers, and an `async function*` streams its yields. A channel
 * handler is called once per open with the params and Logic's end, as the Logic action is.
 */
/** A file a test pastes or drops: its name (typed by its extension), or the copy's fields; `path` defaults to a fresh `lx://temp/…`, `size` to 1024. */
export type TestFile = string | { name?: string; type?: string; size?: number; path?: string };
export interface ViewInput {
  data?: Record<string, unknown>; env?: Partial<Env>; actions?: Record<string, (params: any, context: { readonly signal: AbortSignal }) => unknown>;
  channels?: Record<string, (params: unknown, channel: ServedChannel) => void>;
  /** The clock `useNow` and event `timeStamp`s read, epoch ms; it moves only by `advance`. Defaults to when `render` ran. */
  now?: number;
}

export interface Screen {
  readonly root: WireNode;
  readonly nodes: WireNode[];
  /** The page's runtime, for `dispatch` and the other low-level calls. */
  readonly host: Host;
  /** The wire buffer of what the screen shows, once what waits is drawn. */
  wire(): unknown[];
  /** Throws on no match, listing the test ids on screen, and on several, naming each. */
  getByTestId(id: string): WireNode;
  /** The innermost node whose text, descendants' included, equals `text`. */
  getByText(text: string): WireNode;
  queryAll(test: (node: WireNode) => boolean): WireNode[];
  /** Delivers `value` to the node's handler, named as authored (`onChange` on a `<checkbox>`) or as its wire field, then re-renders. */
  fire(node: WireNode, field: string, value?: unknown): void;
  /** `onClick`, by default one touch with no modifier keys; `click.text` is the `<text>` and offset the finger landed on, as a pointer press reports. */
  press(node: WireNode, click?: { source?: "touch" | "mouse" | "pen" | "keyboard" | "assistive"; detail?: number; shiftKey?: boolean; altKey?: boolean; metaKey?: boolean; ctrlKey?: boolean; text?: { id: string; offset: number } }): void;
  /** The pulse a handler asked for with `haptics()` since the last call, as the host would play it; `null` for none. */
  haptics(): HapticKind | null;
  /** A `<button repeat>` held for `ms` past the long-press time: a press now, one every 100 ms after, then the release. */
  hold(node: WireNode, ms: number): void;
  /** An editor's `onChange`. */
  type(node: WireNode, text: string, event?: Pick<TextChangeEvent, "composing">): void;
  /** `onSubmit`, by default with the editor's current value. */
  submit(node: WireNode, text?: string): void;
  /**
   * Flips a checkbox or switch. With `checked`, throws when it is already in that
   * state, or when it is not in it afterwards (a controlled `onChange` that did not update `value`).
   */
  toggle(node: WireNode, checked?: boolean): void;
  /** `<slider>` `onChange`; the value snaps to the step. */
  slide(node: WireNode, value: number): void;
  /** `<select>` `onChange` with an option's value. */
  select(node: WireNode, value: string): void;
  /** A `<scroll>`/`<List>`'s `scrollEdgeAction`: the content arrived at `edge` (`at`, the default) or left it; `layout` is a report again for an edge still at, after the content changed. */
  scrollEdge(node: WireNode, edge: "start" | "end", at?: boolean, reason?: "scroll" | "layout"): void;
  /** A `<scroll>`/`<List>`'s `onVisibleChange` with these children on screen, in order: an element by `id`, a `List` row by `index`. */
  visible(node: WireNode, items: ReadonlyArray<{ id?: string; index?: number; ratio: number; top: number }>): void;
  /** `<image>` `onLoad`, or `onError` with an `ImageError` of `code` (`E_NETWORK` unless given), with the reason the host gives that code. */
  image(node: WireNode, outcome: "load" | "error", code?: "E_INVALID_ARG" | "E_NOT_FOUND" | "E_NETWORK" | "E_QUOTA" | "E_NOT_SUPPORTED" | "E_INVALID_DATA"): void;
  /** A snapping `<scroll>` coming to rest on snap point `index`. */
  snap(node: WireNode, index: number): void;
  /** A key the editor's `keys` lists, at `selection` (default: where `selectText` left the caret, else the end); unless its handler calls `preventDefault()`, Enter submits or breaks the line and Shift+Enter breaks it, as `onChange` and `onSubmit`. Backspace, Delete, ArrowLeft and ArrowRight act by themselves away from the edge, and their handlers hear them only there. `event.edge` is told from the text alone: read from left to right, with a line for each line break. */
  key(node: WireNode, key: string, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Holds a listed physical key until the callback finishes, even if it throws or rejects. */
  holdKey(node: WireNode, key: HeldKeyName, run: () => Promise<void>): Promise<void>;
  holdKey(node: WireNode, key: HeldKeyName, run: () => void): void;
  /** The person moves the caret to `start`, or selects `start..end`, in an editor: its `onSelectionChange`, with the caret's laid-out `line` of `lineCount` when given. */
  selectText(node: WireNode, start: number, end?: number, lines?: { line: number; lineCount: number }): void;
  /** A paste into an editor: `onPaste` hears it first, then, unless it called `preventDefault()`, the plain text goes in at `selection` (default: where `selectText` left the caret, else the end) as `onChange`. Without text, nothing changes. */
  paste(node: WireNode, clipboard: { text: string; html?: string; files?: readonly TestFile[]; plain?: boolean; selection?: { start: number; end: number } }): { prevented: boolean };
  /** Undo asked for in an editor: its `onUndo` hears it. What the field then does by itself is not played, since a page test keeps no typing history. `selection` as in `paste`. */
  undo(node: WireNode, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Redo asked for in an editor; as `undo`. */
  redo(node: WireNode, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Copy asked for in an editor: its `onCopy` hears it first, then, unless it prevented that or called `copy()`, the selected text lands on `clipboard`. `selection` as in `paste`. */
  copy(node: WireNode, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Cut asked for in an editor: as `copy` with its `onCut`, and unprevented the selected text then goes as `onChange`. */
  cut(node: WireNode, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** Select all asked for in an editor: its `onSelectAll` hears it first, then, unless it called `preventDefault()`, the whole text is selected, as with `selectText`. `selection` as in `paste`. */
  selectAll(node: WireNode, at?: { selection?: { start: number; end: number } }): { prevented: boolean };
  /** `onFocus` on an editor, button, link or select. An editor's `focusVisible` is always true; a control's is `visible` (a key moved it), false by default; `relatedId` is where focus came from. */
  focus(node: WireNode, options?: { visible?: boolean; relatedId?: string }): void;
  /** `onBlur`, with `focusVisible` as `focus` reports it; `relatedId` is where focus went. */
  blur(node: WireNode, options?: { visible?: boolean; relatedId?: string }): void;
  /** An `onPointer` event at a point of the node's content box; `pointerId` defaults to 0, `button` to `primary`, `pointerType` to `touch` (`mouse` for `middle`), `timeStamp` to the test clock. The engine's arbitration is not run. */
  pointer(node: WireNode, event: { phase: "down" | "move" | "up" | "cancel" | "hover" | "leave" | "hold"; x: number; y: number; /** Default `x` and `y`: Node lays nothing out. */ pageX?: number; pageY?: number; width: number; height: number; pointerId?: number; button?: "primary" | "middle"; pointerType?: "touch" | "mouse" | "pen"; pressure?: number; taps?: number; velocityX?: number; velocityY?: number; shiftKey?: boolean; altKey?: boolean; metaKey?: boolean; ctrlKey?: boolean; samples?: { x: number; y: number; pageX: number; pageY: number; pressure?: number; timeStamp: number }[]; timeStamp?: number }): void;
  /** An `onPinch` event centered at a point of the node's content box (`pageX`/`pageY` default to it); `phase` defaults to `move`, `scale` to 1, `source` to `touch`. */
  pinch(node: WireNode, event: { phase?: "start" | "move" | "end" | "cancel"; x: number; y: number; pageX?: number; pageY?: number; width: number; height: number; scale?: number; panX?: number; panY?: number; source?: "touch" | "trackpad" | "mouse" | "keyboard"; velocityX?: number; velocityY?: number; timeStamp?: number }): void;
  /** An `onWheel` event at a point of the node's content box (`pageX`/`pageY` default to it), `deltaX`/`deltaY` in px; `phase` defaults to `move`. */
  wheel(node: WireNode, event: { phase?: "start" | "move" | "end"; x: number; y: number; pageX?: number; pageY?: number; width: number; height: number; deltaX?: number; deltaY?: number; momentum?: boolean; shiftKey?: boolean; altKey?: boolean; metaKey?: boolean; ctrlKey?: boolean; timeStamp?: number }): void;
  /** One `onAdjust` step, as an arrow key or a screen reader's adjust sends it. */
  adjust(node: WireNode, direction: "increment" | "decrement"): void;
  /** Lays the node out at this content size, with its content's min- and max-content widths and whether a text is cut, when given: its `onLayout` and a `useElement()` handle's `box` take it. */
  layout(node: WireNode, box: { width: number; height: number; minContentWidth?: number; maxContentWidth?: number; truncated?: boolean }): void;
  /** A `drag` element's gesture: `start`, `end` (`index`, `velocity`) or `settle` (`index`, `hidden`). */
  drag(node: WireNode, event: { phase: "start" | "end" | "settle"; index?: number; velocity?: number; hidden?: boolean }): void;
  /** An `onReorder` element's drop: the child at `fromIndex` dropped at place `toIndex`. */
  reorder(node: WireNode, fromIndex: number, toIndex: number): void;
  /** Files dragged from the desktop and dropped on an `onDrop` view: its `onDropOver` hears `over: true` then `false`, then `onDrop` the files; `omitted` adds `"files"`. */
  drop(node: WireNode, files: readonly TestFile[], options?: { omitted?: boolean }): void;
  /** A file drag entering an `onDrop` view (`over`, the default) or leaving it without a drop: its `onDropOver`. */
  dragOver(node: WireNode, over?: boolean): void;
  /** `<video>` events (`{ type: "play" }`, …) with the player's status. */
  video(node: WireNode, status: object, events?: ReadonlyArray<{ type: string; [detail: string]: unknown }>): void;
  /** What the page asked of the document in this `<webview>` since the last call, in order. */
  takeWebViewCommands(node: WireNode): Array<"reload" | "goBack">;
  /** `<webview>` events (`{ type: "load", url, title }`, `{ type: "message", json, origin }`, …). */
  webview(node: WireNode, events?: ReadonlyArray<{ type: string; [detail: string]: unknown }>): void;
  /** The Back or Escape a device sends: closes the topmost overlay; false when none was open. */
  escape(reason?: "escape" | "back" | "dismiss"): boolean;
  /** Simulates a host leave request (`"back"` or `"home"`), dispatching to `useBackHandler` and `useConfirmLeave`. */
  requestLeave(reason?: "back" | "home"): void;
  /** Runs the page's `useKeyCommand` for a key (`"Mod+K"`, `"ChannelUp"`), as if no editor were focused; a media key no binding takes goes to the page's player; false when nothing takes it. */
  command(key: KeyCommandName): boolean;
  /**
   * Moves the clock on by `ms`: `useNow` re-renders when its step changes, and each `useTimer` and
   * `useEvery` that comes due on the way runs at its own time, in order (one a callback starts
   * included), and what it changed is drawn. Nothing fires without it. A timer callback that
   * throws, or more than 1000 runs in one step, throws here.
   */
  advance(ms: number): void;
  /** The test's clock, epoch ms. */
  readonly now: number;
  /** Merges `data` and `env` into the current view and re-renders; local state is kept. */
  rerender(view: ViewInput): void;
  /** Waits until the page's action answers, channel frames and the promises they settle have run out, drawing what they change. */
  settle(): Promise<void>;
  /** What the last render did: wire nodes sent, and component functions called (reused subtrees not counted). */
  lastRender(): { nodes: number; components: number };
  /** The other messages the page sent (`nav.go`, …), unanswered, oldest first. */
  takeRequests(): Array<{ kind: string; [field: string]: unknown }>;
  /** What went on the clipboard, by the page's `copy` or a field's own, oldest first; each succeeds. */
  readonly clipboard: readonly ClipboardContent[];
}

/** A phone: 390×844 light, ltr, `en-US`, coarse pointer, no insets; `overrides` replace fields. */
export function defaultEnv(overrides?: Partial<Env>): Env;

/**
 * Builds a GPU page with the View compiler and renders it in Node. With `points`, every node's props
 * read in points under the built-in theme (see `points`), across re-renders. `messages` is what `t`
 * reads: a compiled i18n `index.js`, or a `.lingxia/i18n/build`; by default the project's, once
 * `lingxia gen` wrote it (a project with `i18n/` and none throws); `null` for none.
 */
export function render(page: string, view?: ViewInput, options?: { root?: string; points?: boolean; messages?: string | null }): Promise<Screen>;
export function installHost(source: string): Host;
export function describePage(host: Host, view?: ViewInput): unknown[];
export function dispatch(host: Host, handle: number, value?: unknown): boolean;
export function decode(buffer: unknown[]): WireNode[];
export function find(root: WireNode, test: (node: WireNode) => boolean): WireNode | undefined;
export function textOf(node: WireNode): string;
/**
 * `value` with every theme step (`[slot, times, plus]`: `p-4`, `text-sm`, `rounded-lg`, `duration-fast`)
 * resolved as a host does under the built-in theme, at any depth; `em` steps stay as they are, and a
 * list on a field that takes no step is left alone.
 */
export function points<T>(value: T): T;
