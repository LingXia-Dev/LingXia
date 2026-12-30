// Type test, checked by `tsc`: what came of a call is read by its `status`, and code that skips that does not compile.
import type { JinshuAgent, JinshuSource, JinshuSources } from '../source/index';

declare const source: JinshuSource;
declare const agent: JinshuAgent;
declare const documents: JinshuSources;

export async function read(): Promise<string | undefined> {
  const edit = agent.apply([], { base: 1 });
  const wrote = agent.stream({ at: { end: 'doc' } }).finish();
  const undone = agent.undo();
  const [answer, saved, asked, removed] = [await source.answerConflict('id', 'mine'), await source.save(), await agent.requestSave(), await documents.remove('key')];
  // @ts-expect-error an edit may land, wait or be refused
  void [edit.reason];
  // @ts-expect-error
  void [edit.suggestionId];
  // @ts-expect-error the person's own edit never waits as a suggestion
  void (source.apply([]).status === 'suggested');
  // @ts-expect-error a refusal has a reason, a failure an error
  void [answer.reason];
  // @ts-expect-error
  void [saved.version];
  // @ts-expect-error only a conflict or lost lines wait
  void [saved.id];
  // @ts-expect-error
  void [asked.message];
  // @ts-expect-error
  void [removed.error];
  if (edit.status === 'suggested') return edit.suggestionId;
  if (edit.status === 'refused') return edit.reason;
  if (wrote.status === 'suggested') return wrote.reason;
  if (undone.status === 'withdrawn') return undone.suggestionId;
  if (answer.status === 'failed') return answer.error;
  if (saved.status === 'saved') return saved.version;
  if (saved.status === 'conflict') return (await source.answerConflict(saved.id, 'mine')).status;
  if (asked.status === 'refused' || asked.status === 'failed') return asked.message;
  return removed.status === 'failed' ? removed.error : undefined;
}

/** Each status is a member of its own, so what an early return dealt with is gone from the rest. */
export async function early(): Promise<string> {
  const [asked, answer, copied, looked, moved] = [await agent.requestSave(), await source.answerSaveRequest('id', 'save'), await source.saveAs(), await source.refresh(), await documents.moveDraft('a', 'b')];
  if (asked.status === 'saved') return '';
  // @ts-expect-error it may be `waiting`, which has no message
  void [asked.message];
  if (asked.status === 'waiting') return '';
  if (answer.status === 'settled' || answer.status === 'none-waiting') return '';
  if (answer.status === 'canceled') return '';
  if (copied.status === 'saved') return '';
  if (copied.status === 'canceled') return '';
  if (looked.status === 'unchanged' || looked.status === 'reloaded') return '';
  if (looked.status === 'conflict') return (await source.answerConflict(looked.id, 'theirs')).status;
  if (moved.status === 'moved') return '';
  if (moved.status === 'unchanged') return '';
  return [asked.message, answer.status === 'failed' ? answer.error : answer.reason, copied.status === 'failed' ? copied.error : copied.reason, looked.status === 'failed' ? looked.error : looked.reason, moved.status === 'failed' ? moved.error : moved.reason].join();
}

/** The lines that stopped a save come with the refusal, and only with that one. */
export async function lines(): Promise<readonly string[]> {
  const saved = await source.save({ skipUnfinishedText: true });
  if (saved.status !== 'refused') return [];
  // @ts-expect-error a file that is read-only loses no lines
  void [saved.lines];
  if (saved.reason !== 'would-drop') return [];
  await source.answerWouldDrop(saved.id, 'drop');
  // @ts-expect-error a draft that belongs to no block cannot be inserted
  await source.answerAsideDraft('id', 'insert');
  return saved.lines;
}
