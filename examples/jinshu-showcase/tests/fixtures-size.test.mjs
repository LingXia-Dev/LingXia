import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkDocument } from '@liulidesign/jinshu/schema';
import { demoRegistry, longDoc, meetingDoc } from '../logic/fixtures.ts';

test('the long document has 800 top-level blocks and no errors; the meeting notes are valid', () => {
  const long = longDoc();
  assert.equal(long.blocks.length, 800);
  for (const doc of [long, meetingDoc]) assert.deepEqual(checkDocument(doc, { registry: demoRegistry }).filter(p => p.severity === 'error'), []);
});

test('every start builds the same documents, so a draft kept by the run before goes on in its own', async () => {
  const { draftDoc, lessonDoc } = await import('../logic/fixtures.ts');
  const again = await import('../logic/fixtures.ts?again');
  assert.notEqual(again.draftDoc, draftDoc);
  assert.deepEqual([again.draftDoc, again.lessonDoc, again.meetingDoc, again.longDoc()], [draftDoc, lessonDoc, meetingDoc, longDoc()]);
});
