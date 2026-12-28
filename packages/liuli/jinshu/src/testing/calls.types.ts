// Type test, checked by `tsc`: calls that mean nothing do not compile, and those a store or a form makes do.
import { lx } from '@lingxia/logic';
import { createDocument, defineBlock, paragraph, run, type AnyJinshuOp, type BlockInput, type JinshuDocument, type JinshuOp, type JinshuProgress } from '../schema/index';
import type { AgentReadOptions, JinshuAgent, JinshuDraftStorage, JinshuProgressStore, JinshuSource, JinshuSourceOptions, JinshuSources, JinshuTool, JinshuToolCall } from '../source/index';

declare const source: JinshuSource;
declare const agent: JinshuAgent;
declare const documents: JinshuSources;
declare const doc: JinshuDocument;

export const ops: readonly AnyJinshuOp[] = [
  // @ts-expect-error a row that goes or moves is named, and moves to a place
  { op: 'table-row', id: 't', action: 'delete' },
  // @ts-expect-error
  { op: 'table-row', id: 't', action: 'move', rowId: 'r' },
  // @ts-expect-error one place, not two
  { op: 'table-row', id: 't', action: 'insert', before: 'a', after: 'b' },
  // @ts-expect-error
  { op: 'insert', at: { before: 'a', after: 'b' }, blocks: [paragraph('x')] },
  // @ts-expect-error
  { op: 'table-column', id: 't', action: 'move', index: 1 },
  // @ts-expect-error a column that goes has no width
  { op: 'table-column', id: 't', action: 'delete', index: 1, width: 2 },
  // @ts-expect-error a paragraph has no level
  { op: 'set-type', id: 'a', type: 'paragraph', level: 3 },
  // @ts-expect-error a note belongs to the edit, not to an op
  { op: 'delete', id: 'a', note: 'Why' },
  { op: 'set-meta', title: null },
  { op: 'edit', id: 'a', find: 'x', replace: [run('List<String>')] },
  { op: 'rewrite', blocks: [paragraph('x')] },
];

export const blocks: readonly BlockInput[] = [
  // @ts-expect-error a block holds what makes it one
  { type: 'table' },
  // @ts-expect-error
  { type: 'quote' },
  // @ts-expect-error
  { type: 'list', style: 'bullet' },
  // @ts-expect-error and nothing of another
  { type: 'divider', rows: [] },
  createDocument().blocks[0],
];

export const options: readonly JinshuSourceOptions[] = [
  // @ts-expect-error a bare conflict needs a `load` to read the other version with
  { save: async () => ({ status: 'saved' }) },
  { load: async () => ({ missing: 'access-revoked' }) },
  { load: async () => null, storage: lx.storage },
];
export const storage: JinshuDraftStorage = lx.storage;
export const progress: JinshuProgressStore = { load: async () => null, save: () => {} };
export const store = (kept: JinshuProgress) => Promise.all([lx.storage.set('a', doc), lx.storage.set('b', kept)]);
export const reading: AgentReadOptions = { since: undefined, range: undefined };
export const waiting = (signal: AbortSignal) => agent.waitForChange(1, signal);

export async function close(leave: () => void): Promise<void> {
  const left = await documents.saveAll();
  // @ts-expect-error the documents that would go are named only when some would
  void [left.keys];
  if (left.status === 'safe') leave();
}

export async function host(tool: JinshuTool, args: Record<string, unknown>, call: JinshuToolCall, ask: (what: string) => Promise<boolean>) {
  // @ts-expect-error what a call does is asked of `assess`, so no host forgets that it depends on the arguments
  void tool.effect;
  const { effect, summary } = await tool.assess(args, call);
  return effect === 'write' && !(await ask(summary)) ? undefined : tool.run(args, call);
}

export async function review(id: string): Promise<readonly string[]> {
  // @ts-expect-error a part is named by the ids of its changes
  source.answerSuggestion(id, 'accept', { only: [7] });
  const answer = await agent.waitForReview(id);
  // @ts-expect-error only a part accepted leaves some
  void [answer.unacceptedIds];
  return answer.outcome === 'accepted-in-part' ? answer.unacceptedIds : [];
}

export function outdated(): string {
  for (const item of source.getState().waiting) {
    // @ts-expect-error only an outdated one says why
    if (item.kind === 'suggestion') void [item.suggestion.reason];
    if (item.kind === 'suggestion' && item.suggestion.status === 'outdated') return item.suggestion.reason;
  }
  return '';
}

export const quiz = defineBlock<{ question: string }>({
  type: 'x-school-quiz',
  version: 2,
  upgrade: attributes => ({ question: String(attributes.q) }),
  attributesSchema: { type: 'object', required: ['question'], properties: { question: { type: 'string' } } },
  content: 'none',
  aiDescription: 'A question.',
  fallbackText: ({ question }) => question,
});
export const op: JinshuOp = ops[0] as JinshuOp;
