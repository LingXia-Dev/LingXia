// Type test, checked by `tsc`: a field exists only with the status it belongs to, and nobody acts as somebody else.
import type { AgentEditResult, AgentUndoResult, AnswerResult, EditResult, HuapingAgent, HuapingSource, HuapingSourceOptions, RefreshResult, RemoveResult, ReviewRecord, SaveAnswer, SaveAsAnswer, SaveAsResult, SaveResult, WaitingItem, WaitingKind } from '../source/index';
import { type Drawing, applyOps, drawingToSvg, serializeDrawing, sketch, textOf } from '../schema/index';

type ReadonlyDeep<Value> = { readonly [Key in keyof Value]: ReadonlyDeep<Value[Key]> };

declare const source: HuapingSource;
const never = (left: never): never => left;

/** Each `switch` names every status there is: one more would not be `never`. */
export function edited(result: AgentEditResult | AgentUndoResult): string {
  switch (result.status) {
    case 'applied': return result.batchId;
    case 'suggested': return `${result.suggestionId} ${result.downgraded === 'selected'}`;
    case 'withdrawn': return result.suggestionId;
    case 'refused': return result.reason;
    case 'unchanged': return '';
    default: return never(result);
  }
}
export function saved(result: SaveResult | SaveAsResult | RefreshResult | AnswerResult | RemoveResult): string | undefined {
  switch (result.status) {
    case 'failed': return 'notice' in result ? result.notice : result.error;
    case 'missing': return result.reason;
    case 'refused': return result.reason;
    case 'conflict': return result.id;
    case 'saved': case 'canceled': case 'unchanged': case 'reloaded': case 'settled': case 'none-waiting': case 'removed': return undefined;
    default: return never(result);
  }
}
export function waits(item: WaitingItem): unknown {
  switch (item.kind) {
    case 'conflict': return item.remoteDrawing?.elements ?? item.remoteVersion;
    case 'unread-draft': return item.reason;
    case 'restored-draft': return item.updatedAt;
    case 'suggestion': return item.suggestion.ops;
    default: return never(item);
  }
}

/** Early returns leave one status, as each is a member of its own. */
export function narrows(save: SaveResult, look: RefreshResult, answer: AnswerResult): string {
  if (look.status === 'unchanged' || look.status === 'reloaded' || look.status === 'missing' || look.status === 'conflict') return '';
  if (answer.status === 'settled' || answer.status === 'canceled' || answer.status === 'none-waiting' || answer.status === 'refused') return look.error;
  if (save.status !== 'saved') return answer.error;
  void source.save({ skipUnfinishedText: true });
  void source.saveAs({ skipUnfinishedText: true });
  void source.answerConflict('id', 'copy', { skipUnfinishedText: true });
  void source.refresh({ discardEdits: true });
  return save.version;
}

export function decided(review: ReviewRecord): string {
  switch (review.kind) {
    case 'suggestion': return `${review.suggestionId} ${review.outcome} ${review.elementIds?.length}`;
    case 'conflict': return review.answer;
    case 'undone': case 'redone': return review.batchId;
    default: return never(review);
  }
}

/** Every kind that waits has the method of its name, which takes the item's id first. */
type Named<Kind extends string> = Kind extends `${infer First}-${infer Rest}` ? `${Capitalize<First>}${Named<Rest>}` : Capitalize<Kind>;
export const answersTo: { readonly [Kind in WaitingKind]: (id: string, answer: never) => unknown } = {} as { readonly [Kind in WaitingKind]: HuapingSource[`answer${Named<Kind>}`] };

export function refusedByTypes(edit: EditResult, save: SaveResult, agent: HuapingAgent, id: string | undefined) {
  // @ts-expect-error there is a batch only once something was applied
  void edit.batchId;
  // @ts-expect-error a reason belongs to a refusal
  void edit.reason;
  // @ts-expect-error the person's own edit never waits as a suggestion
  if (edit.status === 'suggested') return;
  // @ts-expect-error why it failed is known only when it did
  void save.error;
  // @ts-expect-error an agent acts through `agent()`
  source.apply([], { by: 'agent' });
  // @ts-expect-error nor under a name of its own making
  source.edit(plan => plan, { by: { kind: 'agent', id: 'ada' } });
  // @ts-expect-error a conflict is answered by its id
  void source.answerConflict('mine');
  // @ts-expect-error boards are served by `drawings`
  void source.serve;
  // @ts-expect-error an id that may be missing would undo the last step instead
  source.undo(id);
  // @ts-expect-error nor for an agent
  agent.undo(id);
  // @ts-expect-error one that is missing would answer nothing, or all
  source.answerSuggestion(id, 'accept');
  // @ts-expect-error a list that may be missing would answer all of it
  source.answerSuggestion('id', 'accept', { only: undefined });
  // @ts-expect-error a part has its ids
  source.answerSuggestion('id', 'reject', {});
  // @ts-expect-error a source ends by itself, once `drawings.release` let go of it
  void source.close;
}

// @ts-expect-error automatic saving needs a writer
export const noWriter: HuapingSourceOptions = { saveMode: 'auto' };

export const answers: readonly (SaveAnswer | SaveAsAnswer)[] = [
  { status: 'saved', version: '2' },
  { status: 'conflict' },
  { status: 'conflict', remoteVersion: '2', remoteText: '' },
  { status: 'missing' },
  { status: 'failed', error: 'HTTP 507', notice: 'Your plan is full' },
  { status: 'canceled' },
];
export const wrong: readonly SaveAnswer[] = [
  // @ts-expect-error a version comes with every save
  { status: 'saved' },
  // @ts-expect-error the other version comes with what it holds
  { status: 'conflict', remoteVersion: '2' },
  // @ts-expect-error a failure says why
  { status: 'failed' },
];

/** What a page or the app kept of a drawing goes back in as it is. */
export function goesBack(kept: ReadonlyDeep<Drawing>): void {
  const drawing: Drawing = kept;
  const plan = sketch(kept).insert(drawing, { prefix: 'b-' }).style('b-a', { textColor: null });
  plan.text('note', 'Words', [0, 0], { width: 80 });
  // @ts-expect-error the lines determine the height
  plan.text('note', 'Words', { place: { of: 'a', side: 'top' }, height: 30 });
  // @ts-expect-error only an edit can clear a label color
  plan.shape('box', 'rectangle', [0, 0, 90, 90], { text: 'Box', textColor: null });
  void [applyOps(drawing, sketch(kept).align('a', 'left').ops()).drawing, serializeDrawing(kept), drawingToSvg(kept), textOf(kept), sketch(kept)];
}
