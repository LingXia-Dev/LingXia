/** Undo and redo of what is typed in the Markdown text, a short run of typing at a time. */
import { sectionsText, type TextSection } from '../internal/sections';
import type { SourceCaret } from '../source/wire';
import { changedSpan } from './inlineMarkdown';

type Sections = readonly TextSection[];

/** Where in a section the last input of a step wrote. */
interface Written {
  readonly section: string;
  readonly from: number;
  readonly to: number;
}

interface SourceStep {
  readonly before: Sections;
  readonly after: Sections;
  /** What is typed beside it joins the step. */
  readonly written?: Written;
}

export interface SourceSteps {
  readonly done: readonly SourceStep[];
  readonly undone: readonly SourceStep[];
  /** Steps of the document taken back since: they come back before those of the text. */
  readonly past: number;
}

export const NO_SOURCE_STEPS: SourceSteps = { done: [], undone: [], past: 0 };

const MOST_STEPS = 200;

const isSamePart = (a: TextSection | undefined, b: TextSection | undefined) => a === b || (a !== undefined && b !== undefined && a.text === b.text && a.glue === b.glue);

/** What changed from `was` to `now`: the parts apart, and the span between their texts. */
function changeOf(was: Sections, now: Sections) {
  let lead = 0;
  while (lead < now.length && isSamePart(was[lead], now[lead])) lead += 1;
  let tail = 0;
  while (tail < Math.min(was.length, now.length) - lead && isSamePart(was[was.length - 1 - tail], now[now.length - 1 - tail])) tail += 1;
  const [old, parts] = [was.slice(lead, was.length - tail), now.slice(lead, now.length - tail)];
  return { lead, old, parts, span: changedSpan(sectionsText(old), sectionsText(parts)) };
}

/** The end of what changed from `was` to `now`. */
export function changedCaret(was: Sections, now: Sections): SourceCaret {
  const { lead, parts, span } = changeOf(was, now);
  let offset = span.start + span.text.length;
  for (const { id, text, glue } of parts) {
    if (offset <= text.length) return { section: id, offset };
    offset -= text.length + glue.length;
  }
  const last = now[Math.min(lead + parts.length, now.length - 1)];
  return { section: last.id, offset: parts.length > 0 && last === parts[parts.length - 1] ? last.text.length : 0 };
}

/** `steps` with an input that made `now` of `was`; `isRunning` while no pause came since the last one. */
export function withTyped(steps: SourceSteps, was: Sections, now: Sections, isRunning: boolean, composing = false): SourceSteps {
  const { old, parts, span } = changeOf(was, now);
  const last = steps.undone.length === 0 ? steps.done[steps.done.length - 1] : undefined;
  const isOne = old.length === 1 && parts.length === 1 && old[0].id === parts[0].id;
  const run = isRunning && isOne && last?.after === was && last.written?.section === parts[0].id ? last.written : undefined;
  const isDeleted = span.text === '';
  const isBeside = run && (
    (span.start >= run.from && span.end <= run.to)
    || (isDeleted && run.from === run.to && (span.end === run.from || span.start === run.from)));
  // A line begun after words starts a new step.
  const joins = (composing && last?.after === was) || isBeside && (!span.text.includes('\n') || old[0].text.slice(run.from, run.to).trim() === '');
  const written = !isOne ? undefined
    : run && joins && !isDeleted ? { ...run, to: run.to + span.text.length - (span.end - span.start) }
    : run && joins && span.start >= run.from && span.end <= run.to ? { ...run, to: run.to - (span.end - span.start) }
    : { section: parts[0].id, from: span.start, to: span.start + span.text.length };
  const step: SourceStep = { before: joins ? last!.before : was, after: now, ...(written ? { written } : {}) };
  const kept = joins ? steps.done.slice(0, -1) : steps.done;
  return { done: [...kept.slice(1 - MOST_STEPS), step], undone: [], past: 0 };
}

/** The text a step back or on makes; undefined when the next one that way is the document's. */
export function sourceStep(steps: SourceSteps, action: 'undo' | 'redo'): { readonly steps: SourceSteps; readonly sections: Sections; readonly caret: SourceCaret } | undefined {
  const isUndo = action === 'undo';
  const from = isUndo ? steps.done : steps.undone;
  const step = from[from.length - 1];
  if (!step || steps.past > 0) return undefined;
  const rest = from.slice(0, -1);
  // Typed after a step back, text is a step of its own.
  const moved = { before: step.before, after: step.after };
  const [was, now] = isUndo ? [step.after, step.before] : [step.before, step.after];
  return { steps: { done: isUndo ? rest : [...steps.done, moved], undone: isUndo ? [...steps.undone, moved] : rest, past: 0 }, sections: now, caret: changedCaret(was, now) };
}

/** The steps left once an undo or redo of the document, or another change to it, made the text say `now`. */
export function pastSource(steps: SourceSteps, action: 'undo' | 'redo' | null, now: Sections): SourceSteps {
  if (action === null || steps.done.length > 0) return NO_SOURCE_STEPS;
  const past = action === 'undo' ? steps.past + 1 : Math.max(0, steps.past - 1);
  const next = steps.undone[steps.undone.length - 1];
  // Text over a document that is another by now cannot come back.
  const fits = past > 0 || !next || sectionsText(next.before) === sectionsText(now);
  return { done: [], undone: fits ? steps.undone : [], past };
}
