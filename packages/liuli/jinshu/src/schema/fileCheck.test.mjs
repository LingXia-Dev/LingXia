import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileLosses } from './fileCheck.ts';

test('a line that was edited is written as it was on both sides of the edit, or the check says so', () => {
  const link = { text: 'me@a.example', link: 'mailto:me@a.example' };
  const [was, now] = [[{ text: 'Write to ' }, link, { text: ' by *noon* or 5' }], [{ text: 'Write to ' }, link, { text: ' by *noon* or 5 pm' }]];
  const line = 'Write to me@a.example by \\*noon\\* or 5';
  const bold = [{ text: 'Write', bold: true }, { text: ' to ' }, link, was[2]];
  for (const [runs, written, isSaid] of [
    [now, `${line} pm`, false],
    [now, 'Write to me\\@a.example by \\*noon\\* or 5 pm', true],
    [now, 'Write to me@a.example by *noon* or 5 pm', true],
    [bold, `**Write**${line.slice(5)}`, false],
    [bold, `**Write**${line.slice(5).replace('@', '\\@')}`, true],
    [[...was.slice(0, 2), { text: ' or 5' }], 'Write to me@a.example or 5', false],
  ]) {
    const state = (text, own) => ({ text: `${text}\n`, blocks: [{ id: 'p', type: 'paragraph', runs: own }], parts: [{ first: 0, last: 0, count: 1 }] });
    assert.deepEqual(fileLosses(state(line, was), state(written, runs)), { lost: [], rewritten: isSaid ? [line] : [] }, written);
  }
});
