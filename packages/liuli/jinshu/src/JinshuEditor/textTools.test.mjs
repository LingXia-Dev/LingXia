import { test } from 'node:test';
import assert from 'node:assert/strict';
import { findMatches, findPattern, replacementFor } from './textTools.ts';

test('find patterns: a bad regular expression answers an error; empty matches are skipped; groups expand as String.replace does', () => {
  assert.equal(findPattern('(', { regex: true }).ok, false);
  assert.equal(findPattern('(').ok, true, 'plain text is never a bad pattern');
  assert.equal(findMatches('aaa', findPattern('a*', { regex: true })).length, 1);
  assert.equal(findMatches('Aa', findPattern('a', { matchCase: true })).length, 1);
  const p = findPattern('(\\w)(\\w)', { regex: true });
  const [m] = findMatches('ab', p);
  assert.equal(replacementFor('$2$1 $& $$ $12 $9 $<x>', m, p), 'ba ab $ a2 $9 $<x>');
  assert.equal(replacementFor('$1', m, findPattern('ab')), '$1', 'plain search: the replacement as typed');
});
