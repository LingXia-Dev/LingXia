# Tests

`@liulidesign/jinshu/schema` and `/source` run in Node, without a device: a test makes its own sources with a store in memory. Node does not read the
TypeScript of an installed package by itself, so tell it how, from Node 22.18 on:

```sh
node --import @liulidesign/jinshu/node --test tests/*.test.ts
```

```ts
// tests/review.test.ts
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createDocument, paragraph, plainText } from '@liulidesign/jinshu/schema';
import { createJinshuSources } from '@liulidesign/jinshu/source';

test('what an agent suggests waits, and undo gives the old words back', async () => {
  let stored = { doc: createDocument({ blocks: [paragraph('It were late.', { id: 'intro' })] }), version: '1' };
  const documents = createJinshuSources(() => ({
    load: async () => stored,
    async save({ doc }) {
      stored = { doc, version: `${Number(stored.version) + 1}` };
      return { status: 'saved', version: stored.version };
    },
  }));
  const source = await documents.open('plan');
  assert.ok(source);
  const words = () => source.getState().doc.blocks.map(block => ('runs' in block ? plainText(block.runs) : block.type));

  const agent = source.agent({ id: 'ada', label: 'Ada' });
  agent.read(); // it changes only what it has read
  const result = agent.apply([{ op: 'edit', id: 'intro', find: 'were', replace: 'was' }], { note: 'Grammar' });
  assert.equal(result.status, 'suggested');
  assert.deepEqual(words(), ['It were late.']);

  const answer = agent.waitForReview(result.status === 'suggested' ? result.suggestionId : '');
  source.answerAllSuggestions('accept');
  assert.equal((await answer).outcome, 'accepted');
  assert.deepEqual(words(), ['It was late.']);

  assert.equal((await source.save()).status, 'saved');
  assert.equal(source.getState().unsaved, 'none');
  source.undo();
  assert.deepEqual(words(), ['It were late.']);
});
```

Your own store is worth a test of three things: a save over a version that is not the stored one answers `conflict`; a save that got no answer is `failed` and never
`saved`; and `load` gives null only for a document that does not exist. A failed look that answers null reads as "deleted".

What a page does is tested on a page, with `@lingxia/test`: give the editor a `data-testid`, and its parts have it too.
