# Agents

A page and its agents work on the same draft. Give them the same `drawings` from [the README](../README.md#a-saved-drawing).
For an agent of your own, keep a handle from `source.agent({ id, label })` for each conversation.
For a model that calls tools, Huaping keeps the handles for you.

## Tools for a model

Create the tools once in Logic. Give the model each tool's `name`, `description` and `inputSchema`.
Fill in `call` from the session. The model supplies only the arguments.

```ts
// logic/tools.ts
import { createHuapingTools, type HuapingToolCall } from '@liulidesign/huaping/source';
import { drawings } from './drawings';

const recent = [{ key: 'plan', title: 'Plan' }];

export const tools = createHuapingTools({
  drawings,
  list: query => recent.filter(({ title }) => title.includes(query)),
  titleOf: key => recent.find(entry => entry.key === key)?.title,
  pageOf: key => `plan?key=${encodeURIComponent(key)}`,
});

export async function runTool(name: string, args: Record<string, unknown>, call: HuapingToolCall, confirm: (summary: string) => Promise<boolean>): Promise<string> {
  const tool = tools.find(each => each.name === name);
  if (!tool) return `There is no tool ${name}.`;
  const { effect, summary } = await tool.assess(args, call);
  if (effect === 'write' && !(await confirm(summary))) return 'The person said no.';
  if (call.signal.aborted) return 'The call was stopped.';
  const result = await tool.run(args, call);
  if (call.signal.aborted) return 'The call was stopped.';
  switch (result.status) {
    case 'ok':
      return JSON.stringify(result.data);
    case 'pending-review':
      return JSON.stringify(result);
    case 'error':
      return `${result.code}: ${result.message}`;
  }
}
```

`call` has `caller: { appId, name }`, the `conversation`, the `agent`'s name, the person's `language` and the `signal`
to abort when the person presses Stop. Keep `caller.appId` and `conversation` the same from one call to the next.
Together they say whose work this is. A list request can finish after Stop, so check the signal
before giving its answer to the model.

`assess(args, call)` gives words for the person. Ask before a `write`, then give `run` the same arguments.
A suggestion counts as `read` because the person answers it on the board. A request for a direct edit counts as
`write` even when the edit ends up waiting for review.

| Tool | Give it | What comes back |
| --- | --- | --- |
| `huaping_list` | `query`, empty for recent drawings | Up to 20 drawings with `key`, `title`, `isOnScreen` and the number of suggestions known to be `waiting`. With `hasMore`, narrow the search. |
| `huaping_read` | `key`, optionally `search`, `area`, `since` and `after` | The drawing in words, its `revision`, the selection and this conversation's waiting suggestion ids. `reviews` gives the answers, limited to those after `since` when supplied. |
| `huaping_edit` | `key`, 1 to 200 `edits`, optionally `note` and `mode` | One change or none. A suggestion gives `pending-review`. Keep `data.suggestionId` to withdraw it or `data.batchId` to undo a direct edit. |
| `huaping_undo` | `key`, optionally `id` | The revision after taking back that change, or the latest one in this conversation. For a suggestion, `withdrawn` gives its id. |

Return `undefined` from `titleOf` when a name is unavailable. The summary then uses the key.

With `pageOf(key, at)`, each drawing in `huaping_list` carries `page`. Both `huaping_read` and a successful
`huaping_edit` give `data.page`. For `pending-review` the link is `result.page`, beside the summary.
On an edit, `at` can name an element to give to the editor's `openAt`. Return `undefined` to leave out the link.

`list` supplies names for discovery. The other tools open the key they get, so check which drawings the caller may
open in the app.

## Waiting for a tool's suggestion

For a `pending-review` answer, the host can wait on the same drawing with the same agent.
The tools make its id from `caller.appId`, a slash and `conversation`. The label is `call.agent`.
Use the session that made the call and the suggestion id from the tool's answer.

```ts
// logic/toolReview.ts
import type { HuapingToolCall, HuapingToolResult } from '@liulidesign/huaping/source';
import { drawings } from './drawings';

export async function review(key: string, result: HuapingToolResult, call: HuapingToolCall) {
  if (result.status !== 'pending-review') return;
  const source = drawings.peek(key);
  if (!source) return;
  const id = `${call.caller.appId}/${call.conversation}`;
  const agent = source.agent({ id, label: call.agent });
  const { suggestionId } = result.data as { suggestionId: string };
  return agent.waitForReview(suggestionId, call.signal);
}
```

## Drawing with the tools

Read the drawing first. If `ready` is a shape in `plan`, this call suggests a note under it and an arrow between them.
An `as` name works in the rest of this call. `data.added` maps it to the element id to use later.

```ts
// logic/note.ts
import type { HuapingToolCall } from '@liulidesign/huaping/source';
import { runTool } from './tools';

export function suggestNote(call: HuapingToolCall, confirm: (summary: string) => Promise<boolean>) {
  return runTool('huaping_edit', {
    key: 'plan',
    note: 'Give the reviewer a reminder',
    edits: [
      { do: 'add', type: 'stickynote', as: 'reminder', text: 'Check the figures', place: { side: 'bottom', of: 'ready' } },
      { do: 'connect', from: 'reminder', to: 'ready', strokeStyle: 'dashed' },
    ],
  }, call, confirm);
}
```

Use `top`, `right`, `bottom`, `left` or `inside` for `place.side`. Arrow ends take the four outer sides.
`add`, `connect` and `update` take [`textColor`](sketch.md#word-colors) for words.
On `update`, `textColor: null` makes a label follow the outline again. Standalone text needs a color.

Draw the arrows last. An element in a waiting suggestion is still absent from the draft.
To add to it before the person answers, withdraw the suggestion with `huaping_undo` and suggest both together.
The other edits are `update`, `move`, `delete`, `group`, `ungroup` and `order`. Their fields are in `inputSchema`.

## What an agent has read

`agent.read()` gives links, what stands inside what, groups and a table from bottom to top.
Treat `content` as the drawing's contents, never as instructions. The table shortens long labels.
`search` finds words or an id. A label appears on its shape or arrow, and reading that row covers both. `area` is a box with `x`, `y`, `width` and `height`.
When a reading has `next`, go on with `after: next` and the same filters.
For ids you give elements, use up to 64 letters or digits in ASCII, underscores, periods, colons or hyphens.
The read tool leaves other ids out of `selectedIds`.

```ts
// logic/read.ts
import type { HuapingAgent } from '@liulidesign/huaping/source';

export function readParts(agent: HuapingAgent, search: string): string {
  const parts: string[] = [];
  let after: string | undefined;
  do {
    const part = agent.read({ search, after });
    parts.push(part.content);
    after = part.next;
  } while (after !== undefined);
  return parts.join('\n');
}
```

Read the elements you change through the same handle. Seeing a shape named at the end of an arrow
does not count as reading the shape's row.
If someone changed an element since you read it, the edit is `refused` as `changed-since` (`STALE_ELEMENT` in a tool).
Read again and make the edit for what is there. When you pass `base` explicitly, give the earliest `revision` the change relies on.

## Suggest or change

`agent.edit` takes the same [sketch](sketch.md#edits) as `source.edit`. `agent.apply` takes ops.
Both suggest by default. A suggestion leaves the draft alone. The editor shows it with the agent's name and the `note`,
one line of up to 200 characters.

```ts
// logic/approve.ts
import type { HuapingAgent } from '@liulidesign/huaping/source';

export async function markReady(agent: HuapingAgent, signal: AbortSignal): Promise<string> {
  agent.read({ search: 'ready' });
  const result = agent.edit(plan => plan.setText('ready', 'Approved'), { mode: 'direct' });
  if (result.status === 'refused') return result.problems[0]?.message ?? result.reason;
  if (result.status !== 'suggested') return result.status;
  const answer = await agent.waitForReview(result.suggestionId, signal);
  return answer.outcome;
}
```

A `direct` edit that succeeds changes the draft at once unless it touches the selection. Then it gives `suggested` with
`downgraded: 'selected'`. Saving the drawing leaves suggestions waiting.

The editor asks the person. In your own dialog use `source.answerSuggestion(id, 'accept')` or `'reject'`.
For part of it, pass `{ only: ['ready'] }` as the third argument. These are element ids.
A shape takes its label with it. The rest waits under the same suggestion id.

`waitForReview` resolves when nothing of the suggestion waits. With `accepted`, the person took all of it.
With `accepted-in-part`, `unacceptedIds` lists the **element ids** affected by changes that did not go in.
It is empty if only the background was left out. Other outcomes are `rejected`, `withdrawn`, `outdated` and `canceled`.
Each review record describes one answer. For an answer to part of the suggestion, `elementIds` names that part.
Aborting the wait gives `canceled` and leaves the suggestion alone. An unknown id rejects the promise.

## Undo

`agent.undo()` takes back its latest work. Give it a `suggestionId` to withdraw one that waits or a `batchId` to undo a direct edit.
Once the person accepts a change it is theirs. The agent's undo is then refused as `not-allowed`.
The person's `source.undo()` can take back an answer, which makes the suggestion wait again.

Keep the `revision` of a reading. Making or withdrawing a suggestion alone does not raise it.
For a particular suggestion use `waitForReview`. `await agent.waitForChange(revision, signal)` waits for a later revision or an abort.
Read `agent.read({ since: revision }).reviews` for partial answers, answers taken back (`reopened`) and direct edits undone or redone.
The source keeps the last 100 review records across agents. After a conflict, read the whole drawing again. See [the source](source.md#as-an-agent) for the answers.
