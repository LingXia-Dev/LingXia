import { useAbortSignal, useLocal, useRef } from '@lingxia/view';
import { newId } from '../edit/create';
import { emptyDrawing, parseDrawing, picturesMissing } from '../schema/parse';
import { type DrawingOp, applyOps } from '../schema/ops';
import { withoutEdits } from '../schema/originals';
import type { Drawing, Problem } from '../schema/types';
import { type Began, beganBefore, beginning, goOn, leftOf } from '../source/began';
import { isTooLarge, overLimit } from '../source/limits';
import { report } from '../source/report';
import type { BoardProblem, DraftState } from '../source/types';
import { epochNow } from './clock';
import { type Part, passing } from './handOver';
import type { LiveDrawing, LiveEvents } from './useDrawing';

interface Step {
  readonly id: string;
  /** What takes it back, newest first. */
  readonly inverses: readonly (readonly DrawingOp[])[];
}

/** A drawing, its file's text, or null while it is still on its way. */
export type DrawingValue = Drawing | string | null;

const MOST_STEPS = 200;

type Failure = 'failed' | 'too-large';

const read = (value: DrawingValue | undefined, prop: 'drawing' | 'defaultDrawing'): { readonly drawing: Drawing | null; readonly unreadable: number; readonly repaired: number; readonly missing: number } => {
  if (value === undefined) return { drawing: emptyDrawing(), unreadable: 0, repaired: 0, missing: 0 };
  if (value === null) return { drawing: null, unreadable: 0, repaired: 0, missing: 0 };
  // An object may be a file just read as JSON: that has not been checked either.
  const { drawing, problems } = parseDrawing(value);
  if (!drawing) report(`\`${prop}\` holds no drawing`, problems[0]);
  const count = (kind: Problem['code']) => problems.filter(({ code }) => code === kind).length;
  return { drawing, unreadable: count('BAD_ELEMENT'), repaired: count('BAD_FIELD'), missing: drawing ? picturesMissing(drawing).length : 0 };
};

/** What a page was given to show, read once for each value. */
export function useDrawingValue(value: DrawingValue): { readonly drawing: Drawing | null; readonly hasFailed: boolean } {
  const kept = useRef<{ value: DrawingValue; drawing: Drawing | null } | null>(null);
  if (!kept.current || kept.current.value !== value) kept.current = { value, drawing: read(value, 'drawing').drawing };
  return { drawing: kept.current.drawing, hasFailed: value !== null && kept.current.drawing === null };
}

/** How the page hears of what is drawn. */
export interface PageCalls {
  readonly onChange?: (drawing: Drawing) => void;
  readonly onOps?: (ops: readonly DrawingOp[]) => void;
}

/** View's words for a call with more than a page's action takes. */
const isForSize = (error: unknown) => String((error as { readonly message?: unknown } | null)?.message).includes('VIEW_LIMIT');

/** A drawing the page itself holds: it can be drawn on and undone, and nothing saves it but the page. */
export function usePageDrawing(initial: DrawingValue | undefined, { onChange, onOps }: PageCalls = {}, on: LiveEvents = {}): LiveDrawing {
  const tick = useLocal(0);
  const signal = useAbortSignal();
  const leaving = useRef<(() => void) | null>(null);
  if (!leaving.current) signal.addEventListener('abort', () => leaving.current!());
  leaving.current = () => {
    on.onLeave?.();
    void handOver();
  };
  /** How the drawing was before the last step that was done, as long as that is the last. */
  const latest = useRef<{ readonly step: Step; readonly began: Began } | null>(null);
  const model = useRef<{ first: Drawing | null; drawing: Drawing | null; done: Step[]; undone: Step[]; problem: BoardProblem | null; unreadable: number; repaired: number; missing: number; isTooLarge: boolean; hasFailed: boolean; told: number; answered: number; failure: Failure | null; /** What the page has by `onOps`. */ given: Drawing | null; /** It has no answer yet, or a refusal. */ part: Part | null; /** The page has only a part of the last change. */ hasMore: boolean; handing: Promise<Failure | null> | null; lostWords: string | null; /** The board shows that the page has not answered yet. */ isShownAhead: boolean } | null>(null);
  // Taken once, when it comes; from then on the editor keeps it.
  if (!model.current || (!model.current.first && !model.current.hasFailed && initial !== null)) {
    const { drawing, unreadable, repaired, missing } = read(initial, 'defaultDrawing');
    model.current = { first: drawing, drawing, done: [], undone: [], problem: null, unreadable, repaired, missing, isTooLarge: drawing !== null && isTooLarge(drawing), hasFailed: drawing === null && initial !== null, told: 0, answered: 0, failure: null, given: drawing, part: null, hasMore: false, handing: null, lostWords: null, isShownAhead: false };
  }
  const { current } = model;
  const show = () => tick.set(tick.value + 1);
  /** Calls the page, and says how it failed. A mistake there must not stop the pen, but the person hears of it. */
  const call = async (name: string, run: () => unknown): Promise<Failure | null> => {
    try {
      const answer = run();
      // A page's action answers later.
      if (answer instanceof Promise) await answer;
      return null;
    } catch (thrown) {
      const isTooLarge = isForSize(thrown);
      report(isTooLarge ? `${name} was given more than the 64 KB that a page action takes; use \`onOps\`, or save the drawing through a source` : `${name} failed`, thrown ?? new Error('It gave no reason.'));
      return isTooLarge ? 'too-large' : 'failed';
    }
  };
  /** Hands over with `onOps` what the page does not have yet, a part after the other. One that failed goes again as it was: it may have arrived. */
  const handOver = (): Promise<Failure | null> => {
    const run = async (): Promise<Failure | null> => {
      const { next } = passing();
      for (;;) {
        const part = current.part ?? next(current.given!, current.drawing!);
        if (part === null || part === 'too-large') {
          if (part === null) current.hasMore = false;
          return part;
        }
        if (part === 'stuck') {
          report('`onOps` was not given all of a change', new Error('What the page has did not become what the board shows.'));
          return 'failed';
        }
        current.part = part;
        if (current.hasMore !== part.hasMore && !signal.aborted) {
          current.hasMore = part.hasMore;
          show();
        }
        const failure = await call('onOps', () => onOps!(part.ops));
        if (failure) return failure;
        Object.assign(current, { given: part.drawing, part: null });
      }
    };
    if (!onOps || !current.drawing) return Promise.resolve(null);
    return (current.handing ??= run().finally(() => (current.handing = null)));
  };
  /** Tells the page, and whether it took all of it. */
  const tell = async (): Promise<boolean> => {
    if (!onChange && !onOps) return false;
    const turn = ++current.told;
    const failures = await Promise.all([onChange && call('onChange', () => onChange(current.drawing!)), handOver()]);
    const failure = failures.find(each => each === 'too-large') ?? failures.find(each => each) ?? null;
    // A later drawing has all that an earlier one had.
    if (turn > current.answered) {
      current.answered = turn;
      if ((current.failure !== failure || current.isShownAhead) && !signal.aborted) {
        current.failure = failure;
        show();
      }
    }
    return failure === null;
  };
  const history = () => ({ canUndo: current.done.length > 0, canRedo: current.undone.length > 0 });
  const run = (ops: readonly DrawingOp[], lenient = false, isBack = false, began?: Began) => {
    const before = current.drawing!;
    const { drawing, inverse, problems, touched } = applyOps(before, ops, { at: epochNow(), lenient });
    current.problem = problems[0] ?? (lenient ? null : overLimit(drawing, before, touched));
    if (current.problem) return null;
    if (began) goOn(began, before, { touched, inverse });
    current.drawing = isBack ? withoutEdits(before, drawing, [inverse]) : drawing;
    return inverse;
  };
  /** Takes the last step of `from` back and leaves on `to` what brings it back. */
  const turn = (from: 'done' | 'undone', to: 'done' | 'undone') => {
    const step = current[from].pop();
    if (!step) return;
    const inverses = step.inverses.map(ops => run(ops, true, from === 'done') ?? []).reverse();
    current[to].push({ id: step.id, inverses });
    show();
    on.onChanged?.();
    on.onHistory?.(history());
    void tell();
  };
  const state: DraftState = {
    saveStatus: current.failure ? 'failed' : 'saved', ...(current.failure === 'too-large' ? { saveFailure: 'too-large' } : {}), readOnly: false, unreadable: current.unreadable, repaired: current.repaired, picturesMissing: current.missing, isTooLarge: current.isTooLarge, isNotWhole: false, draft: 'none', autoSaved: !current.failure, hasSave: false, hasSaveAs: false, canPickImage: false, canKeepShapes: false, canAddFiles: false,
    ...history(),
  };
  void tick.value;
  /** The page was called and has not answered. */
  const isAhead = (current.isShownAhead = current.told > current.answered);
  return {
    drawing: current.drawing, suggestions: [], state, hasFailed: current.hasFailed, isLost: false, isMissing: false, isGone: false, remote: null, copied: null, isServed: false, hasUnsent: isAhead || current.hasMore || (!onChange && !onOps && current.drawing !== current.first), problem: current.problem, agentBatch: null, lostWords: current.lostWords,
    now: () => current.drawing,
    commit(ops, id = newId()) {
      if (!ops.length || !current.drawing) return null;
      const was = current.drawing;
      const last = current.done[current.done.length - 1];
      const isMore = last?.id === id;
      const began = !isMore ? beginning(was) : latest.current?.step === last ? latest.current.began : beganBefore(was, last.inverses);
      const inverse = run(ops, false, false, began);
      if (inverse?.length) {
        const rest = isMore ? leftOf(began, current.drawing) : null;
        // Gone on with until nothing is left of it, it is no step: undo would do nothing.
        if (rest) {
          if (rest.length) run(rest);
          current.done.pop();
        } else if (isMore) current.done[current.done.length - 1] = { id, inverses: [inverse, ...last.inverses] };
        else current.done = [...current.done, { id, inverses: [inverse] }].slice(-MOST_STEPS);
        latest.current = rest ? null : { step: current.done[current.done.length - 1], began };
        current.undone = [];
      }
      show();
      on.onHistory?.(history());
      if (current.drawing !== was) void tell();
      return current.problem;
    },
    say(message) {
      if (message.t === 'undo') turn('done', 'undone');
      else if (message.t === 'redo') turn('undone', 'done');
    },
    tell(problem) {
      current.problem = problem;
      show();
    },
    keepWords(words) {
      if (words.trim()) current.lostWords = [...(current.lostWords === null ? [] : [current.lostWords]), words].join('\n\n');
      show();
    },
    dropWords() {
      current.lostWords = null;
      show();
    },
    dismiss() {
      current.problem = null;
      show();
    },
    save: tell,
    keepClip: async () => false,
    retry() {
      // Read again on the next render, in case the page has another by then.
      model.current = null;
      show();
      return Promise.resolve();
    },
  };
}
