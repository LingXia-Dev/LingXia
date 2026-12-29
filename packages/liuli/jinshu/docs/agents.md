# Agents

An agent works on a document through a handle: `source.agent({ id, label })`. Its edits carry its name, its undo takes back only its
own, and what it has not read it cannot change. The [README](../README.md#an-agent) has an agent that proposes a change and waits for the
answer; this page has the rest. Every method and result is in [the source](source.md#as-an-agent).

## Tools for a model

`createJinshuTools` gives five tools with fixed names, the same in every app: `jinshu_list`, `jinshu_read`, `jinshu_edit`, `jinshu_undo` and
`jinshu_save`. The app offers them to its model and runs what the model calls:

```ts
// logic/tools.ts
import { createJinshuTools, type JinshuToolCall } from '@liulidesign/jinshu/source';
import { documents } from './documents';

const recent = [{ key: 'plan', title: 'Plan' }]; // the app's own list

export const tools = createJinshuTools({
  documents,
  list: query => recent.filter(({ title }) => title.includes(query)),
  pageOf: key => `pages/plan?key=${key}`, // where a person opens it
});

/** Runs a call and says what the model is told. The app fills in `call` from its own session, never from the arguments. */
export async function runTool(name: string, args: Record<string, unknown>, call: JinshuToolCall, confirm: (summary: string) => Promise<boolean>): Promise<string> {
  const tool = tools.find(each => each.name === name);
  if (!tool) return `There is no tool ${name}.`;
  // `write` changes something at once, so the person is asked first. A suggestion counts as `read`: they answer it in the document.
  const { effect, summary } = await tool.assess(args, call);
  if (effect === 'write' && !(await confirm(summary))) return 'The person said no.';
  const result = await tool.run(args, call);
  switch (result.status) {
    case 'ok':
      return JSON.stringify(result.data);
    case 'pending-review':
      return `${result.summary} It waits for the person${result.page ? ` on ${result.page}` : ''}. ${JSON.stringify(result.data)}`;
    case 'error':
      return `${result.code}: ${result.message}`; // says what to do instead
  }
}
```

`call` has the `caller`, the `agent`'s name, the `conversation`, the `language` of the words for the person, and the `signal` that ends the call, such as Stop in the chat. What was
read counts for one conversation. Give the tools the sources' `registry` and `filePolicy` so the model knows which custom blocks,
custom inlines and file displays it can use. Reading a Markdown document also tells the model
what such a file can hold.

## What an agent has read

`read()` gives the document as Jinshu Markup with ids. A long one comes in parts: `next` is the block to go on from. An outline counts
as reading for its headings alone, and blocks after `next` count once they are read.

An edit of a block that was not read, or that somebody changed since, is `refused` as `changed-since`; nothing of its batch goes in. Read it again and hand in the edit
anew. With a `base`, everything changed after that revision counts as changed, by this agent's own edits too.
Column indexes, `lineRange` and text offsets that this agent's own earlier edit moved are refused the same way until it reads the block again.

```ts
// logic/fix.ts
import type { JinshuOp } from '@liulidesign/jinshu/schema';
import type { AgentEditResult, JinshuAgent } from '@liulidesign/jinshu/source';

/** Reads all of the document, however long it is. */
export function readAll(agent: JinshuAgent): string {
  let [markup, next] = ['', undefined as string | undefined];
  do {
    const part = agent.read(next === undefined ? {} : { range: { from: next } });
    markup += part.markup;
    next = part.next;
  } while (next !== undefined);
  return markup;
}

/** Changes the draft at once, and tries again when somebody was there meanwhile. The result says what came of the last try. */
export async function fix(agent: JinshuAgent, think: (markup: string) => Promise<readonly JinshuOp[]>, tries = 3): Promise<AgentEditResult> {
  const result = agent.apply(await think(readAll(agent)), { mode: 'direct', note: 'Spelling' });
  const isStale = result.status === 'refused' && result.reason === 'changed-since';
  return isStale && tries > 1 ? fix(agent, think, tries - 1) : result;
}

/** `fix`, and what became of it where it had to wait for the person. */
export async function fixed(agent: JinshuAgent, think: (markup: string) => Promise<readonly JinshuOp[]>): Promise<boolean> {
  const result = await fix(agent, think);
  if (result.status !== 'suggested') return result.status !== 'refused';
  const { outcome } = await agent.waitForReview(result.suggestionId);
  // `outdated`: the person wrote on in those words meanwhile, so it is made anew for what stands there now.
  return outcome === 'outdated' ? fixed(agent, think) : outcome === 'accepted';
}
```

## Suggest or change

An agent submits a batch of [edits](format.md#edits) as a [suggestion](source.md#suggestion) unless it sets `mode: 'direct'`.
To accept one change, use `source.answerSuggestion(suggestion.id, 'accept', { only: [change.id] })`,
where `change` is an entry in `suggestion.changes`. With the outcome `accepted-in-part`, `unacceptedIds` lists
the **block ids** affected by changes that did not go in. A suggestion follows its words as they move.
If they change, its status becomes `outdated` and the person can only reject it until the words return.
A direct edit appears in the draft with the agent's name and an undo button.

A direct edit becomes a suggestion by itself where the person is writing, and where it rewrites the document or takes away more than 30% of it.
`downgraded` in the result says which. `largeAgentEdits: 'direct'` lets the large ones in.

When the person presses Stop, or the app calls `source.stopAgent(id)`, the agent's edits, `undo` and `requestSave` are refused as `stopped` until it reads again.

## A long answer, as it is written

A streaming model writes Jinshu Markup even for a Markdown file. Give it `exportAiSchema({ format: source.format }).markupGuide`.
For a Markdown file the guide has only what fits in one. One unsupported mark can cause `finish()` to refuse the whole answer. Every result includes the original answer in `text`. Show it as plain text when anything was left out so the person can copy it.
A `FORMAT` problem identifies what the file cannot hold. Use `formatProblemWords(result.problems, 'en')` from
`@liulidesign/jinshu/source` to get familiar names such as “Underline”. Give it the reader's language.

```ts
// logic/write.ts
import { exportAiSchema } from '@liulidesign/jinshu/schema';
import { documents } from './documents';

/** Your model: pieces of text as they come. */
export type Write = (request: { system: string; prompt: string }) => AsyncIterable<string>;

export async function writeSection(key: string, prompt: string, write: Write): Promise<string> {
  const source = await documents.open(key);
  if (!source) return 'There is no such document.';
  const agent = source.agent({ id: 'writer', label: 'Writer' });
  const { markupGuide } = exportAiSchema({ format: source.format });
  const stream = agent.stream({ at: { end: 'doc' } });
  let result;
  try {
    for await (const piece of write({ system: markupGuide, prompt })) {
      // After the person's Stop the model need not go on.
      if (stream.push(piece).problems.some(({ code }) => code === 'STOPPED')) break;
    }
    result = stream.finish();
  } catch {
    result = stream.abort();
  }
  const message = result.status === 'suggested' ? 'It waits for the person.'
    : result.status === 'applied' ? 'The answer is in the document.' : 'Nothing was added.';
  const partial = result.status === 'suggested' && result.reason;
  return partial || result.problems.length || result.status === 'refused' ? `${message}\n\n${result.text}` : message;
}
```

The page shows the blocks while they arrive. One stream writes in a document at a time. For a model that answers in Markdown, insert `markdownToBlocks(answer)` with `apply`
once it is whole.

## Saving

`requestSave(summary)` does what the source's `agentSave` says: `'confirm'` asks the person, `'allow'` saves, `'deny'` refuses. It is `busy` while a suggestion,
a conflict or an upload waits. What the person decided is in `reviews` of the next `read({ since })`.

## A document to fill in

A `template` is what a new document starts as, with the places an agent may fill. An agent's edit anywhere else is refused; a
person may change all of it. Each document made from it records its `id`, and the slots hold in those alone: documents that were there before
stay free to edit, and a template with another `id` lets go of the ones made from this one.

```ts
// logic/reports.ts
import { lx } from '@lingxia/logic';
import { createDocument, heading, list, listItem, paragraph } from '@liulidesign/jinshu/schema';
import { createJinshuSources, deviceSourceOptions } from '@liulidesign/jinshu/source';

export const reports = createJinshuSources(key => ({
  ...deviceSourceOptions(lx.storage, `report/${key}`),
  template: {
    id: 'weekly',
    doc: createDocument({
      blocks: [
        heading(1, 'Weekly report'),
        paragraph('The week in one sentence', { id: 'summary' }),
        list('bullet', [listItem('A risk')], { id: 'risks' }),
      ],
    }),
    slots: {
      summary: { blockId: 'summary', kind: 'inline', description: 'The week in one sentence' },
      risks: { blockId: 'risks', kind: 'blocks', maxBlocks: 5, description: 'What may delay us, one item each' },
    },
  },
}));
```

`kind` says what is open: `inline` the text of the block or its title, `blocks` what it holds, items and rows included, and `attributes` its
other fields, such as an image's `src`. The agent reads the slots with the document.

## Rules of the app

Slots bind agents only. What nobody may do is said by two hooks. `beforeApply` sees each op before it goes in, whoever made it, and lets
it in, changes it or refuses its batch; `op.id` is what the op names, not all that it changes. `validateBatch` sees the
document before and after, so it is the place to protect a field, whichever op got there. It runs again when a suggestion is accepted,
with the person as `origin` and the agent as `suggestedBy`:

```ts
// logic/contracts.ts
import { lx } from '@lingxia/logic';
import { type JinshuDocument, plainText, walkBlocks } from '@liulidesign/jinshu/schema';
import { createJinshuSources, deviceSourceOptions } from '@liulidesign/jinshu/source';

/** The words of the block `id`, wherever it stands; null when it is gone. */
function wordsOf(doc: JinshuDocument, id: string): string | null {
  let words: string | null = null;
  walkBlocks(doc.blocks, block => {
    if (block.id === id && block.type === 'paragraph') words = plainText(block.runs);
  });
  return words;
}

export const contracts = createJinshuSources(key => ({
  ...deviceSourceOptions(lx.storage, `contract/${key}`),
  // An agent may not even propose to delete.
  beforeApply: (op, { origin }) =>
    op.op === 'delete' && origin.kind === 'agent'
      ? { accept: false, message: 'An agent may not delete anything here.', notice: 'The assistant cannot delete in a contract.' }
      : { accept: true },
  // The price stays as it was agreed, for everybody.
  validateBatch: (next, previous) => {
    const agreed = wordsOf(previous, 'price');
    return agreed === null || wordsOf(next, 'price') === agreed ? [] : [{ code: 'REJECTED', severity: 'error', id: 'price', message: 'The price is agreed.', notice: 'The price can no longer be changed.' }];
  },
}));
```

`message` is for the agent and for logs; `notice` is what the person reads.
