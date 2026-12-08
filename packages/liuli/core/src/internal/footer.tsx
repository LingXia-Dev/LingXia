import { createContext, useLocal, useRef, useView, type Child, type ScrollEdgeEvent } from '@lingxia/view';
import { LayerContext } from './layer';

/** True in a modal footer at compact width: its Buttons share the row equally, the main one last. */
export const SharedRowContext = createContext(false);

/** A Dialog's footer. On a phone its actions span the width; wider, they keep theirs at the end. */
export function Footer({ className, children }: { className: string; children: Child }) {
  const shares = useView().env.sizeClass === 'compact';
  return (
    <LayerContext.Provider value="overlay">
      <SharedRowContext.Provider value={shares}>
        <view className={className}>{children}</view>
      </SharedRowContext.Provider>
    </LayerContext.Provider>
  );
}

// A body that runs on under its header or footer shows a hairline there; the negative margin
// gives the line's point back, so the content does not move when it appears.
const lines = {
  start: 'border-t border-line -mt-px',
  end: 'border-b border-line -mb-px',
  both: 'border-y border-line -my-px',
} as const;

/**
 * Counts a panel's openings, however the last one closed: by its own close or the app's `isOpen={false}`.
 * State keyed by it starts afresh on each opening, since state cannot be set during render.
 */
export function useOpenings(isOpen: boolean) {
  const seen = useRef({ isOpen, count: 0 });
  if (isOpen && !seen.current.isOpen) seen.current.count += 1;
  seen.current.isOpen = isOpen;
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
    onScrollEdge: ({ edge, at }: ScrollEdgeEvent) => edges.set(latest => ({ ...(latest.opening === opening ? latest : fresh), reported: true, [edge]: at })),
    className: under && lines[under],
  };
}
