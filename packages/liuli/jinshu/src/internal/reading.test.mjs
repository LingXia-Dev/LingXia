import { test } from 'node:test';
import assert from 'node:assert/strict';
import { newReadingState, readVisibility } from './reading.ts';
import { revealTargetId } from '../nav.ts';
import { createDocument, heading, list, listItem, paragraph, run, table } from '../schema/index.ts';
import { ownInline } from '../testing/own.mjs';

const doc = createDocument({ blocks: [heading(2, 'A', { id: 'h1' }), paragraph('One.', { id: 'p1' }), heading(2, 'B', { id: 'h2' }), paragraph('Two.', { id: 'p2' })] });

test('readVisibility: dwell when a block leaves or has gathered a second, with the longest still stretch', () => {
  const state = newReadingState();
  let out = readVisibility(state, doc, 0, [{ id: 'h1', ratio: 1, top: 0 }, { id: 'p1', ratio: 0.5, top: 300 }]);
  assert.deepEqual(out.facts, [{ kind: 'position', blockId: 'h1', offset: 0 }]);
  assert.equal(out.headingId, 'h1');
  // A quick scroll: nothing has a second yet.
  out = readVisibility(state, doc, 400, [{ id: 'h1', ratio: 1, top: 0 }, { id: 'p1', ratio: 1, top: 200 }]);
  assert.deepEqual(out.facts, []);
  // Read for five seconds, then scroll h1 away.
  out = readVisibility(state, doc, 5400, [{ id: 'p1', ratio: 1, top: -10 }, { id: 'h2', ratio: 1, top: 200 }]);
  assert.deepEqual(out.left, ['h1']);
  assert.deepEqual(out.facts.filter(f => f.kind === 'dwell'), [
    { kind: 'dwell', blockId: 'h1', dwellMs: 5400, seenRatio: 1, idleMs: 5000 },
    { kind: 'dwell', blockId: 'p1', dwellMs: 5400, seenRatio: 1, idleMs: 5000 },
  ]);
  assert.deepEqual(out.facts.find(f => f.kind === 'position'), { kind: 'position', blockId: 'p1', offset: 10 });
  assert.equal(out.headingId, 'h1', 'the heading above the block being read');
  // p1 reported its time and keeps counting from here.
  out = readVisibility(state, doc, 5600, [{ id: 'h2', ratio: 1, top: 0 }]);
  assert.deepEqual(out.facts.filter(f => f.kind === 'dwell'), [{ kind: 'dwell', blockId: 'p1', dwellMs: 200, seenRatio: 1, idleMs: 200 }]);
  assert.equal(out.headingId, 'h2');
});

test('readVisibility: a block counts while at least half of it shows; below that it reports and stops, still on screen', () => {
  const state = newReadingState();
  readVisibility(state, doc, 0, [{ id: 'h1', ratio: 1, top: 0 }, { id: 'p1', ratio: 0.3, top: 700 }]);
  let out = readVisibility(state, doc, 3000, [{ id: 'h1', ratio: 0.4, top: -60 }, { id: 'p1', ratio: 0.6, top: 600 }]);
  assert.deepEqual(out.facts.filter(f => f.kind === 'dwell').map(f => [f.blockId, f.dwellMs]), [['h1', 3000]], 'p1 at a third did not count');
  assert.deepEqual(out.left, [], 'h1 is under half, not gone');
  out = readVisibility(state, doc, 5000, [{ id: 'p1', ratio: 1, top: 0 }]);
  assert.deepEqual(out.facts.filter(f => f.kind === 'dwell').map(f => [f.blockId, f.dwellMs]), [['p1', 2000]], 'p1 from when it reached half');
  assert.deepEqual(out.left, ['h1']);
});

test('readVisibility: a block taller than the screen counts while it fills half of it', () => {
  const state = newReadingState();
  const clock = { viewportHeight: 800 };
  // A fifth of p1 shows, but it covers 600 of 800 points; h2 below shows a sliver of its own.
  readVisibility(state, doc, 0, [{ id: 'p1', ratio: 0.2, top: -100 }, { id: 'h2', ratio: 0.1, top: 600 }], clock);
  const out = readVisibility(state, doc, 2000, [{ id: 'p1', ratio: 0.2, top: -900 }, { id: 'h2', ratio: 1, top: -100 }, { id: 'p2', ratio: 0.2, top: 0 }], clock);
  assert.deepEqual(out.facts.filter(f => f.kind === 'dwell').map(f => [f.blockId, f.dwellMs]), [['p1', 2000]]);
  // Alone on screen with no viewport known, it fills it.
  const bare = newReadingState();
  readVisibility(bare, doc, 0, [{ id: 'p1', ratio: 0.1, top: -500 }]);
  assert.deepEqual(readVisibility(bare, doc, 1500, []).facts.filter(f => f.kind === 'dwell').map(f => f.dwellMs), [1500]);
});

test('readVisibility: time the page spent hidden does not count; the shown ticks cap the dwell', () => {
  const state = newReadingState();
  readVisibility(state, doc, 0, [{ id: 'h1', ratio: 1, top: 0 }], { shownTicks: 0 });
  // Two seconds shown, a minute hidden, then a scroll: two ticks, so at most three seconds.
  const out = readVisibility(state, doc, 62_000, [{ id: 'p1', ratio: 1, top: 0 }], { shownTicks: 2 });
  assert.deepEqual(out.facts.filter(f => f.kind === 'dwell').map(f => [f.blockId, f.dwellMs]), [['h1', 3000]]);
});

test('revealTargetId: items, rows and blocks are their own target; an atom resolves to what holds it', () => {
  const linked = createDocument({
    blocks: [
      list('bullet', [listItem('Item', { id: 'i1' })], { id: 'l1' }),
      table(['A'], [['1']], { id: 't1' }),
      paragraph([run('See '), ownInline('x-app-ref', { to: 1 }, 'ref', { id: 'a1' })], { id: 'p1' }),
    ],
  });
  assert.equal(revealTargetId(linked, 'i1'), 'i1');
  assert.equal(revealTargetId(linked, linked.blocks[1].rows[0].id), linked.blocks[1].rows[0].id);
  assert.equal(revealTargetId(linked, 'a1'), 'p1');
  assert.equal(revealTargetId(linked, 'nope'), undefined);
});
