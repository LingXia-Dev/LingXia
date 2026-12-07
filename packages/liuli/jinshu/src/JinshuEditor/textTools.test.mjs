import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cjkSpaceInserts, findMatches, findPattern, replacementFor, spaceCjkShorthand } from './textTools.ts';

test('spaceCjkShorthand: spaces go outside marks and link brackets, never into code, math or a link target, and once', () => {
  const cases = {
    '中文English混排123数字': '中文 English 混排 123 数字',
    '中文**bold**和`code`': '中文 **bold** 和`code`',
    '**bold**中文': '**bold** 中文',
    'x[看](https://a.b/中c)': 'x [看](https://a.b/中c)',
    '[看](u)x': '[看](u) x',
    '算$x^2$的值a': '算$x^2$的值 a',
    '中文 English': '中文 English',
    '𠀀a': '𠀀 a',
  };
  for (const [text, want] of Object.entries(cases)) assert.equal(spaceCjkShorthand(text).text, want, text);
  assert.deepEqual(spaceCjkShorthand('中文abc中文abc', 3, 9), { text: '中文abc 中文 abc', start: 3, end: 11, count: 2 });
});

test('cjkSpaceInserts: a space takes only the marks both sides share; inline code is left alone', () => {
  const runs = [{ text: '中文' }, { text: 'bold', bold: true }, { text: '和', bold: true }, { text: 'code', code: true }, { text: '看', link: 'u' }, { text: 'x', link: 'u' }];
  assert.deepEqual(cjkSpaceInserts(runs), [{ at: 2, marks: {} }, { at: 6, marks: { bold: true } }, { at: 12, marks: { link: 'u' } }]);
});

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
