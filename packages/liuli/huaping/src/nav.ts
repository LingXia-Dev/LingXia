import { type Local, useAbortSignal, useLocal, useRef } from '@lingxia/view';
import { DEFAULT_STYLE, type Style } from './edit/create';
import type { Box } from './geometry/box';
import type { Sketch } from './schema/sketch';
import type { DrawingElement } from './schema/types';
import type { BoardProblem } from './source/types';
import { report } from './source/report';

/** What the tool bar offers. `image` opens the picture picker instead of staying in hand, and needs `pickImage` on the source. */
export type HuapingEditorTool = 'select' | 'hand' | 'rectangle' | 'diamond' | 'ellipse' | 'arrow' | 'line' | 'pen' | 'text' | 'stickynote' | 'frame' | 'eraser' | 'laser' | 'image';

/** Where a board stands. */
export interface HuapingNavState {
  /** Whether the drawing can only be read, whoever said so: the page, or its source. The calls that change it then tell the person and do nothing. */
  readonly readOnly: boolean;
  /** The tool in hand; on a board that only shows `hand`, or `laser`. */
  readonly tool: Exclude<HuapingEditorTool, 'image'>;
  /** In the order they were picked. */
  readonly selectedIds: readonly string[];
  /** 1 is 100%. It follows a pinch when the fingers lift. */
  readonly zoom: number;
  /** What the next thing is drawn with. */
  readonly style: Style;
  /** The selected elements as they are now, for a panel of the page's own: `nav.state.selected[0]?.strokeColor`. */
  readonly selected: readonly DrawingElement[];
  /** Whether there is a step for `undo`, and one for `redo`. */
  readonly canUndo: boolean;
  /** See `canUndo`. */
  readonly canRedo: boolean;
}

/** What `nav.toImage` makes a picture of. */
export interface HuapingImageOptions {
  /** Pixels to a unit of the drawing, 0.1 to 4; less when the picture would be over 8,192 pixels a side. @default 2 */
  readonly scale?: number;
  /** Only these elements. */
  readonly ids?: string | Iterable<string>;
  /** Whether the drawing's background is painted. @default true */
  readonly hasBackground?: boolean;
  /** Maps the colors as a dark page does. @default false */
  readonly dark?: boolean;
}

/**
 * Drives the `HuapingView` or `HuapingEditor` it is given to, for a page's own buttons. A call acts on the board
 * the handler leaves on the page, and waits while that board loads: `drawingKey.set('b'); nav.show('pay')`.
 */
export interface HuapingNavHandle {
  /** Read in render, the page follows it. In a handler it is what was so before the handler's own calls. */
  readonly state: HuapingNavState;
  /** Brings elements, or a box of the drawing, into the middle of the view, as large as fits at up to 100%; ids that are not there are passed over. */
  show(target: string | Iterable<string> | Box): void;
  /** Zooms about the middle of the view, from 0.1 to 10; 1 is 100%. After `show` in one handler, about what that shows. */
  setZoom(zoom: number): void;
  /** Shows the whole drawing, and follows it as it grows until the person moves it. */
  fit(): void;
  /** The drawing as it is now: the temporary path of a PNG file, from a handler. Several are made one after another. Rejects on a drawing too full for one picture, which `drawingToSvg` takes. */
  toImage(options?: HuapingImageOptions): Promise<string>;
  /** Takes a tool in hand, one of the board’s `tools`. On a board that only shows, only `laser`, and `select` or `hand` to put it away. Editor only, as are the ones below. */
  setTool(tool: Exclude<HuapingEditorTool, 'image'>): void;
  /** Lets the person pick a picture and puts it in the middle, as the tool bar's picture button does. Nothing happens without `pickImage` on the source. */
  pickImage(): void;
  /** Selects just these elements, or clears the selection for an empty list, and does nothing on a read-only board. */
  select(ids: string | Iterable<string>): void;
  /** Styles what is selected, and what is drawn next: `nav.setStyle({ strokeColor: '#1971c2' })`. */
  setStyle(style: Partial<Style>): void;
  /** Changes the drawing with the calls of `sketch()`, as one step of the person's: `nav.edit(plan => plan.move('try', 0, 120))`. An id that is gone changes nothing. */
  edit(recipe: (plan: Sketch) => unknown): void;
  /** Opens the search for words on the board, as Mod+F does. */
  openFind(): void;
  /** Takes back the person's last step, including an accepted suggestion, and leaves an agent's direct changes in place. */
  undo(): void;
  /** Does the step again that was taken back last. */
  redo(): void;
}

/** What a board does of it; `show` of a box is asked for as `showBox`. */
type NavCalls = Omit<HuapingNavHandle, 'state'> & { showBox(box: Box): void };
export type NavTarget = Partial<NavCalls>;

export function readOnlyCalls(tell: (problem: BoardProblem) => void, point?: (isOn: boolean) => void) {
  const refuse = () => tell({ code: 'READ_ONLY', message: 'This drawing can only be read.' });
  const setTool = (tool: HuapingEditorTool) => (point && (tool === 'laser' || tool === 'select' || tool === 'hand') ? point(tool === 'laser') : refuse());
  return { edit: refuse, select: () => {}, setTool, setStyle: refuse, pickImage: refuse };
}

interface Call {
  readonly name: keyof NavCalls;
  readonly args: readonly unknown[];
  readonly done: (result: unknown) => void;
  readonly fail: (error: unknown) => void;
}

interface Link {
  state: HuapingNavState;
  /** Stepped when `state` changes: elements kept in a cell would be copied each time. */
  readonly changes: Local<number>;
  /** The render on the page: what it was given by `turn`, and what ends with the next one. */
  turn: number;
  rendered: AbortSignal | null;
  /** The component the handle was given to, whether or not its drawing is there yet. */
  place: AbortSignal | null;
  board: AbortSignal | null;
  target: NavTarget | null;
  calls: Call[];
}

const links = new WeakMap<HuapingNavHandle, Link>();
const listOf = (ids: string | Iterable<string>) => (typeof ids === 'string' ? [ids] : [...ids]);
const areIds = (target: string | Iterable<string> | Box): target is string | Iterable<string> => typeof target === 'string' || typeof (target as Iterable<string> | undefined)?.[Symbol.iterator] === 'function';
const START: HuapingNavState = { readOnly: false, tool: 'select', selectedIds: [], selected: [], zoom: 1, style: DEFAULT_STYLE, canUndo: false, canRedo: false };

/** A handle for one board, which takes it as its `nav`. */
export function useHuapingNav(): HuapingNavHandle {
  const changes = useLocal(0);
  const turn = useLocal(0);
  const kept = useRef<HuapingNavHandle | null>(null);
  // The signal a render leaves out ends once that render is on the page: only then is it known which board a handler left there.
  const rendered = turn.value % 2 ? useAbortSignal() : useAbortSignal();
  if (!kept.current) {
    const link: Link = { state: START, changes, turn: 0, rendered: null, place: null, board: null, target: null, calls: [] };
    const ask = (name: Call['name'], args: Call['args'] = [], done: Call['done'] = () => {}, fail: Call['fail'] = error => report(`nav.${name} failed`, error)) => {
      link.calls.push({ name, args, done, fail });
      // The same for every call of one handler, which waits for one render.
      turn.set(link.turn + 1);
    };
    const handle: HuapingNavHandle = Object.freeze({
      get state() {
        void changes.value;
        return link.state;
      },
      show(target: string | Iterable<string> | Box) {
        if (areIds(target)) return ask('show', [listOf(target)]);
        const { x, y, width, height } = target ?? {};
        if (![x, y, width, height].every(Number.isFinite)) throw TypeError('Huaping: `nav.show` takes ids, or a box { x, y, width, height } of the drawing.');
        ask('showBox', [{ x, y, width, height }]);
      },
      setZoom(zoom: number) {
        if (!(zoom > 0)) throw RangeError(`Huaping: \`nav.setZoom\` takes 0.1 to 10, where 1 is 100%, not ${String(zoom)}.`);
        ask('setZoom', [zoom]);
      },
      fit: () => ask('fit'),
      toImage: (options?: HuapingImageOptions) => new Promise<string>((resolve, reject) => ask('toImage', [options], path => resolve(path as Promise<string>), reject)),
      setTool: (tool: Exclude<HuapingEditorTool, 'image'>) => ask('setTool', [tool]),
      pickImage: () => ask('pickImage'),
      select: (ids: string | Iterable<string>) => ask('select', [listOf(ids)]),
      setStyle: (style: Partial<Style>) => ask('setStyle', [style]),
      edit: (recipe: (plan: Sketch) => unknown) => ask('edit', [recipe]),
      openFind: () => ask('openFind'),
      undo: () => ask('undo'),
      redo: () => ask('redo'),
    });
    links.set(handle, link);
    kept.current = handle;
  }
  const link = links.get(kept.current)!;
  if (link.rendered !== rendered) {
    link.rendered = rendered;
    link.turn = turn.value;
    // A step later, when the boards that leave with this render have gone too.
    rendered.addEventListener('abort', () => void Promise.resolve().then(() => carryOut(link)));
  }
  return kept.current;
}

/** Does what was asked for, or says why it cannot be done; what waits for a drawing stays. */
function carryOut(link: Link): void {
  const { target, calls } = link;
  if (!target && link.place) return;
  link.calls = [];
  for (const { name, args, done, fail } of calls)
    try {
      if (!target) throw Error('Huaping: this handle is on no board; give it to one with `nav={nav}`.');
      const act = target[name] as ((...args: readonly unknown[]) => unknown) | undefined;
      if (!act) throw Error(`Huaping: only a HuapingEditor has \`${name}\`.`);
      done(act(...args));
    } catch (error) {
      fail(error);
    }
}

function put(link: Link, state: HuapingNavState): void {
  if (isSameState(link.state, state)) return;
  link.state = state;
  link.changes.set(link.changes.value + 1);
}

/** For the component that takes `nav`, whatever it shows: what is asked of the handle then waits for its board. */
export function useNavPlace(nav: HuapingNavHandle | undefined): void {
  const signal = useAbortSignal();
  const link = nav && links.get(nav);
  if (!link || link.place === signal) return;
  link.place = signal;
  signal.addEventListener('abort', () => {
    if (link.place !== signal) return;
    link.place = null;
    void Promise.resolve().then(() => carryOut(link));
  });
}

/** For the board itself. Its `onLayout` calls what this returns, with where the board stands: the handle then drives it for as long as it is on the page. */
export function useNavBoard(nav: HuapingNavHandle | undefined, target: NavTarget): (state: Partial<HuapingNavState>) => void {
  const signal = useAbortSignal();
  const link = nav && links.get(nav);
  if (link?.board === signal) link.target = target;
  return state => {
    if (!link || link.board === signal) return;
    link.board = signal;
    link.target = target;
    put(link, { ...START, ...state });
    signal.addEventListener('abort', () => {
      if (link.board !== signal) return;
      link.board = null;
      link.target = null;
      put(link, START);
    });
    carryOut(link);
  };
}

const isSameList = <T>(a: readonly T[], b: readonly T[]) => a.length === b.length && a.every((each, i) => each === b[i]);
const isSameState = (a: HuapingNavState, b: HuapingNavState) =>
  a.readOnly === b.readOnly && a.tool === b.tool && isSameList(Object.values(a.style), Object.values(b.style)) && a.canUndo === b.canUndo && a.canRedo === b.canRedo && Math.round(a.zoom * 100) === Math.round(b.zoom * 100) && isSameList(a.selectedIds, b.selectedIds) && isSameList(a.selected, b.selected);

/** Tells the page where the board stands. */
export function tellNav(nav: HuapingNavHandle | undefined, change: Partial<HuapingNavState>): void {
  const link = nav && links.get(nav);
  if (link) put(link, { ...link.state, ...change });
}
