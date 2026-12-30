// What is typed or pasted into a field comes back whole: what shorthand cannot keep stays the letters it is.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, documentToMarkdown, markdownToDocument, normalizeDocument, paragraph, plainText } from '../schema/index.ts';
import { fieldOf, fieldRuns, untyped } from './fields.ts';
import { inlinesToShorthand, shorthandToInlines } from './inlineMarkdown.ts';
import { withEdit } from './textEdits.ts';

test('letters that would go stay in the text, and brackets that were there stay as the words in them change', () => {
  for (const format of ['json', 'markdown']) for (const [was, start, end, typed, words] of [
    ['See: ', 5, 5, '[map](https://a.org "West entrance")', 'See: [map](https://a.org "West entrance")'],
    ['See: ', 5, 5, '[](https://a.org)', 'See: [](https://a.org)'],
    ['See: ', 5, 5, '[$x$](https://a.org) now', 'See: [](https://a.org) now'],
    ['See: ', 5, 5, '[map](https://a.org)', 'See: map'],
    ['Contacts <helen>', 15, 15, '@work.org', 'Contacts <helen@work.org>'],
    ['Address <person@example.org >', 27, 28, '', 'Address <person@example.org>'],
  ]) {
    const field = fieldOf(paragraph(was, { id: 'p' }), null);
    const open = untyped(field, format);
    assert.equal(open.text, was);
    let [text, edits] = [was, []];
    for (const [at, letter] of typed ? [...typed].entries() : [[0, '']]) {
      edits = withEdit(edits, { start: start + at, end: typed ? start + at : end, text: letter });
      text = text.slice(0, start + at) + letter + text.slice(typed ? start + at : end);
    }
    const runs = fieldRuns(field, text, format, { ...open, edits });
    assert.equal(plainText(runs.filter(run => !run.math)), words, `${format}: ${text}`);
    if (format === 'markdown') assert.equal(plainText(markdownToDocument(documentToMarkdown(createDocument({ blocks: [paragraph(runs)] })).text).doc.blocks[0].runs.filter(run => !run.math)), words, `the file: ${text}`);
  }
});

test('no word goes from what is typed, whatever marks stand around it, nor when the field opens again', () => {
  let state = 5;
  const below = n => ((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % n;
  const one = of => of[below(of.length)];
  for (let i = 0; i < 6000; i++) {
    let made = 0;
    const word = () => `w${made++}q`;
    const near = () => one(['', '', '', '', ' ', '\\', '&nbsp;', '\n']);
    const say = depth => {
      const kind = depth <= 0 ? 0 : below(12);
      const within = () => say(depth - 1);
      if (kind < 2) return word();
      if (kind < 5) {
        const mark = one(['**', '*', '_', '__', '++', '~~', '==', '^', '~', '`', '``', '$', '$$', '***']);
        return `${mark}${near()}${within()}${near()}${below(6) ? mark : ''}`;
      }
      if (kind === 5) return `[${below(5) ? within() : near()}](${near()}${one(['https://a.org/', '/p', '#h', 'javascript:x', 'mailto:'])}${word()}${one([() => '', () => ` "${word()}"`, () => ` '${word()}'`, () => ` (${word()})`, () => ` ${word()}`])()}${near()})`;
      if (kind === 6) return `![${within()}](https://a.org/${word()}.png${below(2) ? ` "${word()}"` : ''})`;
      if (kind === 7) return `[${within()}][${below(2) ? word() : ''}]`;
      if (kind === 8) return `<${one(['https://a.org/', 'mailto:', 'x@', '', 'u>', 'b>'])}${word()}${one(['', '.org', ' ', '</u'])}>`;
      if (kind === 9) return `{**${within()}**}${below(2) ? `{${word()}}` : ''}`;
      if (kind === 10) return `${one(['https://a.org/', 'www.a.org/', 'x@y.org?'])}${within()}`;
      return `${within()}${near()}${within()}`;
    };
    const text = say(4);
    for (const dialect of ['jinshu', 'markdown']) {
      const lost = runs => Array.from({ length: made }, (_, n) => `w${n}q`).filter(name => !JSON.stringify(runs).includes(name));
      const runs = shorthandToInlines(text, { dialect });
      assert.deepEqual(lost(runs), [], `${dialect}: ${JSON.stringify(text)}`);
      assert.deepEqual(lost(shorthandToInlines(inlinesToShorthand(runs, { dialect }), { dialect })), [], `${dialect}, opened again: ${JSON.stringify(text)}`);
    }
  }
});

test('words typed behind marks and links leave what stands before them as it was', () => {
  let state = 77;
  const one = of => of[((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % of.length];
  const texts = ['A', '七', '😀', ' yes', 'with ', '$10', ' * ', 'x+y', '[test]', '_', '..', '20%', ' ', '=', '1', 'A.B', '--', '**', '!', '@me', '<b', '\\'];
  const link = { link: 'https://example.org/p?a=1&b=2' };
  const runsOf = runs => normalizeDocument(createDocument({ blocks: [paragraph(runs)] })).blocks[0].runs;
  for (const format of ['json', 'markdown']) {
    const marks = [{}, {}, { bold: true }, { italic: true }, { strike: true }, { code: true }, link, ...(format === 'json' ? [{ script: 'super' }, { script: 'sub' }, { highlight: 'accent' }, { underline: true }] : [])];
    for (let i = 0; i < 3000; i++) {
      const runs = runsOf(Array.from({ length: 3 }, () => ({ text: one(texts), ...one(marks) })));
      const field = fieldOf(paragraph(runs), null);
      const open = untyped(field, format);
      const edits = withEdit([], { start: open.text.length, end: open.text.length, text: ' next' });
      assert.deepEqual(fieldRuns(field, `${open.text} next`, format, { ...open, edits }), runsOf([...runs, { text: ' next' }]), `${format}: ${open.text}`);
    }
  }
});
