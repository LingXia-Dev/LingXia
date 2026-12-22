import { childrenToArray, createContext, cx, elementKey, Fragment, useAbortSignal, useEnv, useLocal, useRef, type BoxSize, type Child, type ScrollEdgeEvent } from '@lingxia/view';
import { LayerContext } from './layer';

/**
 * A modal footer's actions. At compact width its Buttons share the row equally, the main one last; when
 * one label would not fit its share on one line they stack, a row each, the main one on top.
 */
export interface SharedRow {
  shares: boolean;
  stacked: boolean;
  /** A sharing Button's content box: its one-line width is the same in the row or stacked. */
  report(id: string, box: BoxSize): void;
  leave(id: string): void;
}

/** Set in a Dialog's footer, null elsewhere. */
export const SharedRowContext = createContext<SharedRow | null>(null);

// `rows` is each Button's width in the row, kept while stacked: there each is the whole width and fits,
// so its row width is what says whether the row would hold it again. A new footer width tries the row.
interface Seats { room?: number; rows: Readonly<Record<string, number>>; needs: Readonly<Record<string, number>> }

const isStacked = ({ rows, needs }: Seats) => {
  const labels = Object.entries(needs);
  return labels.length > 1 && labels.every(([id]) => rows[id] !== undefined) && labels.some(([id, need]) => need > (rows[id] ?? Infinity) + 0.5);
};

/** A Dialog's footer. On a phone its actions span the width, side by side or stacked; wider, they keep theirs at the end. */
export function Footer({ className, rowClassName, stackedClassName, children }: { className: string; rowClassName: string; stackedClassName: string; children: Child }) {
  const shares = useEnv().sizeClass === 'compact';
  const seats = useLocal<Seats>({ rows: {}, needs: {} });
  const stacked = shares && isStacked(seats.value);
  const row: SharedRow = {
    shares,
    stacked,
    report: (id, { width, maxContentWidth }) => seats.set(s => {
      const keep = isStacked(s);
      if (s.needs[id] === maxContentWidth && (keep || s.rows[id] === width)) return s;
      return { ...s, needs: { ...s.needs, [id]: maxContentWidth }, rows: keep ? s.rows : { ...s.rows, [id]: width } };
    }),
    leave: id => seats.set(s => {
      const { [id]: _need, ...needs } = s.needs;
      const { [id]: _row, ...rows } = s.rows;
      return { ...s, needs, rows };
    }),
  };
  // Keyed, so stacking moves each action rather than remounting it: the main one first, to see, read and focus.
  const actions = childrenToArray(children).map((child, at) => <Fragment key={elementKey(child) ?? `#${at}`}>{child}</Fragment>);
  const measure = ({ width }: BoxSize) => seats.set(s => (s.room === width ? s : { ...s, room: width, rows: isStacked(s) ? {} : s.rows }));
  return (
    <LayerContext.Provider value="overlay">
      <SharedRowContext.Provider value={row}>
        <view onLayout={shares ? measure : undefined} className={cx(className, stacked ? stackedClassName : rowClassName)}>{stacked ? actions.reverse() : actions}</view>
      </SharedRowContext.Provider>
    </LayerContext.Provider>
  );
}

/** A Button's seat in a footer's shared row: the report its box gives, and its leaving when it unmounts. */
export function useSeat(row: SharedRow, id: string): (box: BoxSize) => void {
  const signal = useAbortSignal();
  const joined = useRef(false);
  if (!joined.current) {
    joined.current = true;
    signal.addEventListener('abort', () => row.leave(id));
  }
  return box => row.report(id, box);
}

// A body that runs on under its header or footer shows a hairline there; the negative margin
// gives the line's point back, so the content does not move when it appears.
const lines = {
  start: 'border-t border-line -mt-px',
  end: 'border-b border-line -mb-px',
  both: 'border-y border-line -my-px',
} as const;

/**
 * Counts a panel's openings, however the last one closed: by its own close or the app's `open={false}`.
 * State keyed by it starts afresh on each opening, since state cannot be set during render.
 */
export function useOpenings(open: boolean) {
  const seen = useRef({ open, count: 0 });
  if (open && !seen.current.open) seen.current.count += 1;
  seen.current.open = open;
  return seen.current.count;
}

/** A modal body's scroll edges, afresh at each `opening`: a hairline at the top while content is scrolled under the header, at the bottom while more lies under the footer. */
export function useBodyEdges(opening: number) {
  // On mount a body reports the edges its content starts at: `start` alone when it runs on, both when it fits.
  // So `end` is unreached unless reported, and nothing is drawn before the first report: a body that fits never flashes a line.
  const fresh = { opening, reported: false, start: true, end: false };
  const edges = useLocal(fresh);
  const current = edges.value.opening === opening ? edges.value : fresh;
  const { reported, start, end } = current;
  const under = !reported ? undefined : !start && !end ? 'both' : !start ? 'start' : !end ? 'end' : undefined;
  return {
    scrollEdgeAction: ({ edge, at }: ScrollEdgeEvent) => edges.set(latest => ({ ...(latest.opening === opening ? latest : fresh), reported: true, [edge]: at })),
    className: under && lines[under],
  };
}
