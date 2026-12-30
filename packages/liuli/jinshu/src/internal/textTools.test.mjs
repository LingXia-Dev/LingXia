import { test } from 'node:test';
import assert from 'node:assert/strict';
import { breakCode, cellsFromTabs, findMatches, findPattern, indentCode, replacementFor } from './textTools.ts';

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

test('code: Tab moves the selected lines in, Shift+Tab out, in the step the code uses; Enter keeps the depth', () => {
  const put = (code, edit) => (edit ? { code: code.slice(0, edit.start) + edit.text + code.slice(edit.end), at: [edit.from, edit.to] } : null);
  const code = 'if (a) {\nb();\n\nc();\n}';
  const all = { start: 9, end: 19 };
  const inward = put(code, indentCode(code, all, 1));
  assert.deepEqual(inward, { code: 'if (a) {\n  b();\n\n  c();\n}', at: [11, 23] });
  assert.equal(put(inward.code, indentCode(inward.code, { start: 11, end: 23 }, -1)).code, code);
  assert.deepEqual(put('ab', indentCode('ab', { start: 1, end: 1 }, 1)), { code: 'a  b', at: [3, 3] });
  assert.equal(put('\ta\nb', indentCode('\ta\nb', { start: 3, end: 4 }, 1)).code, '\ta\n\tb');
  assert.equal(indentCode('ab', { start: 1, end: 1 }, -1), null);
  assert.deepEqual(put('  a', breakCode('  a', { start: 3, end: 3 })), { code: '  a\n  ', at: [6, 6] });
  assert.equal(breakCode('a', { start: 1, end: 1 }), null);
});

test('text from a sheet is rows of cells, those in quotes as a sheet writes them; what may be read in two ways is text', () => {
  const read = (text, format) => cellsFromTabs(text, format, 1)?.map(row => row.map(cell => cell.map(run => run.text ?? '\n').join(''))) ?? null;
  for (const [text, rows, inMarkdown = rows] of [
    ['a\tb\r\n1\t\r\n', [['a', 'b'], ['1', '']]],
    ['Sam\t"Bath\tUK"', [['Sam', 'Bath\tUK']]],
    ['Sam\t"1 High St\r\nBath"\r\nAnn\tYork', [['Sam', '1 High St\nBath'], ['Ann', 'York']], [['Sam', '1 High St Bath'], ['Ann', 'York']]],
    ['"6"" pipe"\t"a ""b""\tc"', [['6" pipe', 'a "b"\tc']]],
    ['"Go" by Holt\t6"\t"Dune"\t"', [['"Go" by Holt', '6"', '"Dune"', '"']]],
    ...['"Bath\tUK', 'Sam\t"Bath\tUK" and more', 'a\t"b\nc\td', 'a line', '\ta\n\tb', 'a\tb\nc', 'a\tb\n1\t2\t3'].map(other => [other, null]),
  ]) assert.deepEqual([read(text, 'json'), read(text, 'markdown')], [rows, inMarkdown], JSON.stringify(text));
  assert.equal(cellsFromTabs('a\tb'), null, 'one row is a line of text');
});
