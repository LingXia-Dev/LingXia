import { List, reveal, useEnv, useLocal, useRef, useTimer, type JSX, type Local, type ReorderEvent, type VisibleChangeEvent } from '@lingxia/view';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';
import { MANY } from './cost';
import { EMPTY, isCounting, relieve, scrolled, take, type Load } from './load';
import type { RowSizes } from './plan';

/** A row to bring on screen, or something in one. */
export interface RowAim {
  /** The element to bring there, once built. */
  readonly id: string;
  readonly block?: 'nearest' | 'start';
  /** Its row's place among the items. */
  readonly index?: number;
  /** Without an index: the ids of the target and of all around it, one of them the key of the row it is in. */
  readonly path?: readonly string[];
  /** The innermost row on the way that may not be built. */
  readonly row?: string;
}

/** How often to look again: the place of a row is guessed better with each row measured on the way. */
const TRIES = 5;

/**
 * Shows the aimed row; one not built has no element, so first the place it will take, which builds it.
 * `drawn` holds the aim whose row was built in the last render.
 */
function AimMark({ aim, target, share, isLast, drawn, onShow }: {
  readonly aim: Local<RowAim | null>;
  readonly target: RowAim;
  readonly share: number | null;
  readonly isLast: boolean;
  readonly drawn: { readonly current: RowAim | null };
  /** The row is no longer aimed at, and stays built all the same. */
  readonly onShow: () => void;
}) {
  const timer = useTimer();
  const markId = `${target.id}-aim-${share ?? 0}`;
  const go = (left: number) => {
    if (aim.value !== target) return;
    if (share !== null && drawn.current !== target && left > 0) {
      reveal(markId);
      timer.after(60, () => go(left - 1));
      return;
    }
    reveal(target.id, { block: target.block });
    // Rows of their own inside this one take the aim on from here.
    if (!isLast) return;
    onShow();
    aim.set(null);
  };
  const started = useRef<RowAim | null>(null);
  return (
    <view
      id={markId}
      aria-hidden
      className={r.many.aim}
      style={share === null ? undefined : { top: `${share * 100}%` }}
      onLayout={() => {
        if (started.current === target) return;
        started.current = target;
        go(TRIES);
      }}
    />
  );
}

/** Which rows of a list are built, when it can ask for more than one page draws. The others are empty boxes, all of them away from the screen. */
export interface NearRows {
  /** How row `index` is drawn in this render; one that is `kept` is built wherever it is. */
  readonly formOf: (index: number, kept?: 'whole' | 'small') => RowForm;
  /** Row `index` as an empty box, as high as it last was, else about as high as it will be. */
  readonly box: (index: number) => JSX.Element;
  /** For a jump to row `index`, so that it is built as it arrives. */
  readonly goTo: (index: number) => void;
  /** For the list. */
  readonly onVisibleChange: (event: VisibleChangeEvent) => void;
}

/** `small`: all in it is to be small. */
type RowForm = 'whole' | 'small' | 'box';

type Span = readonly [from: number, to: number];

/** Rows `from` to `to`, with those up to `px` away on either side while `nodesOf` them all is not past `room`. */
function widen([from, to]: Span, count: number, heightOf: RowSizes['heightOf'], nodesOf: RowSizes['nodesOf'], room: number, px: number): Span {
  let nodes = 0;
  for (let row = from; row <= to; row++) nodes += nodesOf(row);
  let [above, below] = [0, 0];
  for (;;) {
    const canUp = from > 0 && above < px && nodes + nodesOf(from - 1) <= room;
    const canDown = to < count - 1 && below < px && nodes + nodesOf(to + 1) <= room;
    if (!canUp && !canDown) return [from, to];
    if (canDown && (!canUp || below <= above)) {
      nodes += nodesOf(++to);
      below += heightOf(to);
    } else {
      nodes += nodesOf(--from);
      above += heightOf(from);
    }
  }
}
/** Half a screen more on either side, which the plan has room for. */
const withHalf = (span: Span, count: number, { heightOf, nodesOf, room }: RowSizes, screen: number) => widen(span, count, heightOf, nodesOf, room, screen / 2);
/** A whole screen more, where all of it fits. */
const withWhole = (span: Span, count: number, { heightOf, allOf, room }: RowSizes, screen: number) => widen(span, count, heightOf, allOf, room, screen);

/** From `first` down, the rows that fill a screen. */
function fill(first: number, count: number, sizes: RowSizes, screen: number): Span {
  const from = Math.max(0, Math.min(first, count - 1));
  let to = from;
  let nodes = sizes.nodesOf(from);
  for (let px = sizes.heightOf(from); to < count - 1 && px < screen && (nodes += sizes.nodesOf(to + 1)) <= sizes.room; px += sizes.heightOf(to)) to++;
  return [from, to];
}

type Shown = readonly { readonly index: number; readonly top: number }[];
/** What a list last told, kept also while all it asks for is built: a page can come to hold too much while nothing scrolls. */
export interface NearCell {
  readonly tick: Local<number>;
  readonly state: { current: NearState };
}
interface NearState {
  readonly count: number;
  span: Span | null;
  shown: Shown | null;
  /** The row being dragged, once its own place is off the screen: the engine keeps it built, apart from the others. */
  lifted: number | null;
  /** The row that last found no room. */
  short: number | null;
  /** Of the rows it had built: a box of another height would move the rest. */
  readonly heights: Map<number, number>;
}
export function useNearCell(): NearCell {
  const tick = useLocal(0);
  const state = useRef<NearState>({ count: 0, span: null, shown: null, lifted: null, short: null, heights: new Map() });
  return { tick, state };
}

/** The rows on screen in their order, without one that is dragged: that one is told where it is held, out of the run of the others. */
function withoutLifted(told: Shown, before: Shown | null): { readonly shown: Shown; readonly lifted: number | null } {
  const shown = [...told].sort((a, b) => a.index - b.index);
  if (shown.length < 2) return { shown, lifted: null };
  const [first, second, beside, last] = [...shown.slice(0, 2), ...shown.slice(-2)].map(({ index }) => index);
  const ends = [...(second > first + 1 ? [first] : []), ...(last > beside + 1 ? [last] : [])];
  if (ends.length === 0) return { shown, lifted: null };
  // Of two rows, the one that is not among those before.
  const at = before?.[0]?.index ?? 0;
  const lifted = ends.length === 1 || Math.abs(ends[0] - at) > Math.abs(ends[1] - at) ? ends[0] : ends[1];
  return { shown: shown.filter(({ index }) => index !== lifted), lifted };
}

/**
 * `first` gives the row the list opens at. A list that scrolls by itself names the rows on screen, and has at least half
 * a screen more built on either side, and up to a whole one. One inside another scroll names all it was given. Either
 * leaves rows empty nearer than that only where the page would hold too much.
 */
export function nearRows({ tick, state }: NearCell, count: number, guessed: RowSizes | undefined, screen: number, load: Load | undefined, scroller?: { readonly first: () => number }): NearRows {
  void tick.value;
  if (state.current.count !== count) state.current = { ...state.current, count, lifted: null, heights: new Map() };
  const held = state.current;
  const note = ({ items }: VisibleChangeEvent, isBuilt: (index: number) => boolean): Shown => {
    const all = items.flatMap(({ index, top }) => (index === undefined || index >= count ? [] : [{ index, top }]));
    const { shown, lifted } = withoutLifted(all, held.shown);
    if (lifted !== held.lifted) {
      held.lifted = lifted;
      // Its nodes are set aside first, so the rows around the screen are worked out again.
      held.span = null;
      if (isCounting(load)) tick.set(tick.value + 1);
    }
    // While one is dragged the others make way for it.
    const isStill = lifted === null && all.every(({ index }, i) => index === shown[i].index);
    if (isStill) shown.forEach(({ index, top }, i) => {
      if (shown[i + 1]?.index === index + 1 && isBuilt(index)) held.heights.set(index, shown[i + 1].top - top);
    });
    // The first row on screen keeps its place while others come to stand higher or lower.
    if (load && shown[0] && held.shown && shown[0].index !== held.shown[0].index) scrolled(load);
    if (shown.length > 0) held.shown = shown;
    return shown;
  };
  if (!guessed || count < 2) return { formOf: () => 'whole', box: () => <view />, goTo: () => undefined, onVisibleChange: event => void note(event, () => true) };

  const counted = isCounting(load) ? load : null;
  const heightOf = (index: number) => held.heights.get(index) ?? guessed.heightOf(index);
  const isApart = guessed.isCrowded || counted !== null;
  if (!isApart) held.span = null;
  const apart = held.lifted === null ? 0 : guessed.allOf(held.lifted);
  const sizes: RowSizes = { ...guessed, heightOf, room: Math.max(guessed.room / 2, guessed.room - apart) };
  const neededOf = (shown: Shown): Span => (scroller ? [shown[0].index, shown[shown.length - 1].index] : shownIn(shown, count, sizes, screen));
  const spanOf = (needed: Span): Span => (scroller ? withWhole(withHalf(needed, count, sizes, screen), count, sizes, screen / 2) : needed);
  const last = held.shown?.filter(({ index }) => index < count) ?? [];
  const span = isApart ? (held.span ??= last.length > 0 ? spanOf(neededOf(last)) : withHalf(fill(scroller?.first() ?? 0, count, sizes, screen), count, sizes, screen)) : null;
  const isIn = (index: number) => span === null || (index >= span[0] && index <= span[1]);
  /** Whether the dragged row, out of the others' run, is drawn as it is. */
  const isLiftedWhole = () => {
    let nodes = apart;
    if (span) for (let row = span[0]; row <= span[1]; row++) nodes += guessed.nodesOf(row);
    return nodes <= guessed.room;
  };
  const liftedForm = held.lifted !== null && !isIn(held.lifted) ? (isLiftedWhole() ? 'whole' : 'small') : null;
  const nodesAs = (index: number, form: RowForm) => (form === 'whole' ? guessed.bareOf(index) : form === 'small' ? guessed.leastOf(index) : EMPTY);
  const move = (next: Span) => {
    if (next[0] === held.span?.[0] && next[1] === held.span[1]) return;
    held.span = next;
    tick.set(tick.value + 1);
  };
  return {
    formOf: (index, kept) => {
      const isLifted = index === held.lifted && liftedForm !== null;
      const form = isLifted ? liftedForm : isIn(index) ? 'whole' : kept ?? 'box';
      if (!counted) return form;
      // Read, so that a render of the page asks for the row again.
      void tick.value;
      void counted.strain.value;
      if (take(counted, { list: state, span, index, nodes: nodesAs(index, form), isKept: kept !== undefined || isLifted || form === 'box' })) return form;
      held.short = index;
      return 'box';
    },
    box: index => {
      const isShort = held.short === index;
      if (isShort) held.short = null;
      return <view style={{ height: heightOf(index) }}>{isShort && <view key={`${load!.strain.value?.turn}`} onLayout={() => relieve(load!)} />}</view>;
    },
    goTo: index => { if (span) move(withHalf(fill(index, count, sizes, screen), count, sizes, screen)); },
    onVisibleChange: event => {
      const before = held.lifted;
      const shown = note(event, isIn);
      if (shown.length === 0 || !span || held.lifted !== before) return;
      const needed = neededOf(shown);
      const [low, high] = scroller ? withHalf(needed, count, sizes, screen) : needed;
      if (low < span[0] || high > span[1]) move(spanOf(needed));
    },
  };
}

/** Of the rows a list inside another scroll was given, all there is room for, and in any case those that can be on screen. */
function shownIn(shown: Shown, count: number, sizes: RowSizes, screen: number): Span {
  const [first, last] = [shown[0], shown[shown.length - 1]];
  const bottom = last.top + sizes.heightOf(last.index);
  const endOf = (i: number) => shown[i + 1]?.top ?? bottom;
  const [goesUp, goesDown] = [first.index > 0, last.index < count - 1];
  const all = bottom - first.top;
  // At most a screen of it shows, with as much on either side, and at least half of that again; rows at the ends may be
  // given in part.
  const sure = all - (goesUp ? sizes.heightOf(first.index) : 0) - (goesDown ? sizes.heightOf(last.index) : 0);
  const off = Math.max(0, Math.max(sure / 4, (sure - screen) / 2) - screen / 2);
  const reach = (index: number) => 2.5 * Math.min(screen, all / 1.5) + sizes.heightOf(index);
  let inside = shown.filter(({ top }, i) => (!goesUp || endOf(i) > first.top + off) && (!goesDown || top < bottom - off));
  // Near an end of the list more than two screens can be left.
  if (inside.reduce((sum, { index }) => sum + sizes.nodesOf(index), 0) > sizes.room) {
    inside = shown.filter((row, i) => inside.includes(row) && (!goesUp || row.top < first.top + reach(first.index)) && (!goesDown || endOf(i) > bottom - reach(last.index)));
  }
  if (inside.length === 0) return [first.index, last.index];
  const [from, to] = withWhole([inside[0].index, inside[inside.length - 1].index], count, sizes, screen);
  return [Math.max(from, first.index), Math.min(to, last.index)];
}

interface RowsProps<T> {
  readonly items: readonly T[];
  readonly keyOf: (item: T, index: number) => string;
  /** `isAway` for a row kept off the screen: all in it is to be small. */
  readonly renderRow: (item: T, index: number, isAway: boolean) => JSX.Element;
  /** What the rows take, for a list that may ask for more than one page draws. */
  readonly sizes?: RowSizes;
  /** What counts the rows of all lists on the page; left out for a list planned apart from it. */
  readonly load?: Load;
  /** A row that is built wherever it is, as one being typed in. */
  readonly isKept?: (item: T) => boolean;
  /** Only the rows near the screen are built. @default true from 60 rows on */
  readonly isLong?: boolean;
  readonly id?: string;
  readonly testId?: string;
  readonly role?: 'list';
  readonly className?: string;
  /** The most height a long one takes, in px; it scrolls in it. */
  readonly maxHeight?: number;
  /** Set to bring a row on screen, also one not built yet. */
  readonly aim?: Local<RowAim | null>;
  /** Rows can be dragged to another place. */
  readonly onReorder?: (event: ReorderEvent) => void;
}

/** The rows of a list, a table or a code block, of any number: a component only when there are many, since most have few. */
export function drawRows<T extends object>(props: RowsProps<T>): JSX.Element {
  return props.isLong ?? props.items.length >= MANY ? <Rows {...props} /> : plainRows(props);
}

function plainRows<T extends object>({ items, renderRow, id, testId, role, className }: RowsProps<T>, mark: JSX.Element | null = null): JSX.Element {
  const rows = items.map((item, index) => renderRow(item, index, false));
  // A plain run of rows needs no box of its own.
  if (id === undefined && className === undefined && !mark) return <>{rows}</>;
  return <view id={id} data-testid={testId} role={role} className={className}>{rows}{mark}</view>;
}

/** `drawRows` as a component, for rows that `aim` reaches by index however few they are. */
export function Rows<T extends object>(props: RowsProps<T>): JSX.Element {
  const { items, keyOf, renderRow, id, testId, role, className, maxHeight, aim } = props;
  const isLong = props.isLong ?? items.length >= MANY;
  const drawn = useRef<RowAim | null>(null);
  const cell = useNearCell();
  const { viewport } = useEnv();
  const near = nearRows(cell, items.length, isLong ? props.sizes : undefined, maxHeight ?? viewport.height, props.load, maxHeight === undefined ? undefined : { first: () => 0 });
  // Rows that are all built need no aim for something in them.
  const target = aim?.value && (isLong || !aim.value.path) ? aim.value : null;
  const index = target ? target.index ?? items.findIndex((item, at) => target.path!.includes(keyOf(item, at))) : -1;
  const mark = target && index >= 0 ? (
    <AimMark key={target.id} aim={aim!} target={target} share={isLong ? index / items.length : null} isLast={target.row === undefined || target.row === keyOf(items[index], index)} drawn={drawn} onShow={() => near.goTo(index)} />
  ) : null;
  if (isLong) {
    const renderItem = (item: T, at: number) => {
      const isAimed = mark !== null && at === index;
      if (isAimed) drawn.current = target;
      const form = near.formOf(at, isAimed ? 'whole' : props.isKept?.(item) ? 'small' : undefined);
      return form === 'box' ? near.box(at) : renderRow(item, at, form === 'small');
    };
    const list = <List id={id} data-testid={testId} role={role} items={items as T[]} getKey={keyOf} renderItem={renderItem} onReorder={props.onReorder} onVisibleChange={near.onVisibleChange} className={className} style={maxHeight === undefined ? undefined : { maxHeight }} />;
    return aim ? <view className={r.many.base}>{list}{mark}</view> : list;
  }
  return plainRows(props, mark);
}
