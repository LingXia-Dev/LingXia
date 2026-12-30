// What an open field shows, and what typing in it writes.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, paragraph, plainText } from '../schema/index.ts';
import { normalizeInlines } from '../schema/validate.ts';
import { fieldOf, fieldOps, fieldRuns, fieldText, shorthandOptions, untyped } from './fields.ts';
import { sourceMarks } from './inlineMarkdown.ts';
import { editAt, withEdit } from './textEdits.ts';
import { agentAs, applyBatch, createJinshuSource } from '../testing/source.mjs';

function randomOf(seed) {
  let a = Math.imul(seed, 0x9e3779b9) >>> 0;
  return below => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), a | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) % below;
  };
}

test('typed anywhere among equal words, a suggestion for one of them changes that one or none', () => {
  let taken = 0;
  for (let seed = 1; seed <= 400; seed++) {
    const below = randomOf(seed);
    const words = Array.from({ length: 2 + below(4) }, () => ['no', 'no', 'yes', '😀'][below(4)]);
    const was = words.join(' ');
    const source = createJinshuSource({ key: 'note', defaultDoc: createDocument({ blocks: [paragraph(was, { id: 'p' })] }) });
    const at = below(words.length);
    const from = words.slice(0, at).join(' ').length + (at > 0 ? 1 : 0);
    const to = from + words[at].length;
    const text = () => plainText(source.getState().doc.blocks[0].runs);
    agentAs(source, { kind: 'agent', id: 'a' }).apply([{ op: 'text', target: { blockId: 'p' }, from, to, insert: [{ text: 'MAYBE' }] }], { base: source.getState().revision, mode: 'suggest' });

    // Where each letter was, to follow the word by; the caret or selection is told as it was before each edit, or after it.
    let [now, letters, edits] = [was, Array.from({ length: was.length }, (_, i) => i), []];
    for (let n = 1 + below(3); n > 0; n--) {
      const spots = [...now.matchAll(/ |$/g)].map(found => found.index);
      const [a, b] = [spots[below(spots.length)], spots[below(spots.length)]].sort((x, y) => x - y);
      const typed = [' no', ' yes', '', ''][below(4)];
      const next = now.slice(0, a) + typed + now.slice(b);
      const held = [{ start: a, end: b }, { start: b, end: b }, { start: a + typed.length, end: a + typed.length }][a === b ? 0 : typed ? 0 : below(2)];
      edits = withEdit(edits, editAt(now, next, held));
      letters = [...letters.slice(0, a), ...Array(typed.length).fill(-1), ...letters.slice(b)];
      now = next;
    }
    const ops = fieldOps(fieldOf(source.getState().doc.blocks[0], null), now, 'json', { text: was, edits });
    if (ops.length > 0) assert.deepEqual(applyBatch(source, { batchId: 'typed', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops }).problems, []);
    const said = `seed ${seed}: "${was}" to "${now}", for the word at ${from}`;
    assert.equal(text(), now, said);
    source.answerAllSuggestions('accept');
    if (text() === now) continue;
    taken += 1;
    const found = text().indexOf('MAYBE');
    assert.equal(text(), `${now.slice(0, found)}MAYBE${now.slice(found + to - from)}`, said);
    // The word itself, or the same one typed in its place.
    const stands = letters.slice(found, found + to - from);
    assert.ok(stands.every((letter, i) => letter === from + i) || (stands.every(letter => letter === -1) && !letters.includes(from)), `${said}: another one was changed`);
  }
  assert.ok(taken > 100, `${taken} suggestions were still taken`);
});

const WORDS = [
  'https://example.org/p?a=1&b=2', 'www.example.org', 'https://a.org/a_b_c', 'me@example.org', '$5 and $6', '10:30', '-5 °C', '3.14%',
  'my_file_name.txt', '__init__.py', 'src/**/*.ts', 'C:\\Users\\me', '#tag', '@name', '@types/node', 'a*b*c', 'C++', '~20', '10^2', 'x < 3 && y > 2',
  '“so”', '"so"', "it's", 'a -> b', '→', '😀', '👩‍👩‍👧', '你好，世界', 'שלום', 'مرحبا', '[1]', '(see)', '`', '{x}', 'and/or', 'the end.',
];
const OTHER = 'https://b.net/x';
const MARKS = {
  markdown: [{}, {}, { bold: true }, { italic: true }, { bold: true, italic: true }, { strike: true }, { code: true }, { link: OTHER }],
  json: [{}, {}, { bold: true }, { italic: true }, { strike: true }, { underline: true }, { highlight: 'warning' }, { script: 'super' }, { code: true }, { link: OTHER }],
};
/** Each special character, and what people type with it. */
const TYPED = ['_', '*', '**', '\\', '~', '~~', '^', '`', '$', '==', '++', '[', ']', '(', ')', '[x]', '{', '}', '<', '>', '#', '-', '!', '|', ':', '.', '@', '/', ' ', '*.txt', '$USD', '_v2', '[todo]', '-old'];
const SLASHED = ['C:\\notes', 'C:\\', 'C:\\Users\\Mary', '\\\\server\\share', 'C:\\_notes\\*.txt', 'a \\* b', '\\(x\\)', '\\frac{a}{b}', '\\', '\\\\', 'C:\\temp\\ and D:\\', '**\\n**', '\\[', 'https\\://a.org'];
const addressOf = word => (word.startsWith('https:') ? word : word.startsWith('www.') ? `http://${word}` : word.startsWith('me@') ? `mailto:${word}` : undefined);
const runsOf = (format, below) => normalizeInlines(Array.from({ length: 1 + below(4) }, () => {
  const text = WORDS[below(WORDS.length)];
  const marks = MARKS[format][below(MARKS[format].length)];
  const link = below(4) > 0 && !marks.code ? addressOf(text) : undefined;
  return [{ text, ...marks, ...(link ? { link } : {}) }, { text: [' ', ' ', '', ', ', '，'][below(5)] }];
}).flat().filter(({ text }) => text));
/** Each letter with its marks; an address's own link apart, which follows its letters. */
const lettersOf = runs => runs.flatMap(({ text, link, ...marks }) => text.split('').map(letter => ({ letter, marks: JSON.stringify(marks), link: link === undefined || link === OTHER ? link : 'own' })));
/** Where each letter is in the text of the field. */
const placesIn = (text, options) => {
  let at = 0;
  return sourceMarks(text, options.dialect, options).segments.flatMap(({ parts }) => parts.flatMap(part => {
    const from = at;
    at += part.text.length;
    return part.shorthand ? [] : part.text.split('').map((_, i) => from + i);
  }));
};

for (const format of ['json', 'markdown']) {
  test(`a field shows real words as they are, and typing or deleting in it changes only that (${format})`, () => {
    for (let seed = 1; seed <= 1500; seed++) {
      const below = randomOf(seed);
      const field = fieldOf({ id: 'p', type: 'paragraph', runs: runsOf(format, below) }, null);
      const opened = untyped(field, format);
      const { text } = opened;
      const said = `seed ${seed}: ${JSON.stringify(text)}`;
      assert.deepEqual(fieldRuns(field, text, format, opened), field.runs, `${said} opens as something else`);
      assert.doesNotMatch(text, /\w\\[@.:]/, `${said} escapes an address`);
      field.runs.forEach(({ text: own, link }, i) => {
        const [before, after] = [field.runs[i - 1]?.text ?? ' ', field.runs[i + 1]?.text ?? ' '];
        const isAlone = link && link === addressOf(own) && /[\s，]$/.test(before) && /^[\s,，]/.test(after);
        if (isAlone && field.runs.filter(run => run.text.includes(own)).length === 1) assert.ok(!text.includes(`](${link})`), `${said} spells out ${own}`);
      });

      const was = lettersOf(field.runs);
      const places = placesIn(text, shorthandOptions(field, format, opened));
      for (const how of ['end', 'start', 'before', 'after', 'before', 'after', 'gone', 'gone']) {
        const i = how === 'end' ? was.length - 1 : how === 'start' ? 0 : below(was.length);
        // No half of an emoji, and no letter that only a backslash keeps one.
        if (/[\ud800-\udfff\u200d]/.test(was.slice(Math.max(0, i - 1), i + 2).map(({ letter }) => letter).join('')) || text[places[i] - 1] === '\\') continue;
        const insert = how === 'gone' ? '' : how === 'end' ? ' next' : ['Q', ' and ', '，'][below(3)];
        const at = places[i] + (how === 'after' || how === 'end' ? 1 : 0);
        const next = text.slice(0, at) + insert + text.slice(at + (how === 'gone' ? 1 : 0));
        const read = lettersOf(fieldRuns(field, next, format, { ...opened, edits: [{ from: at, to: at + (how === 'gone' ? 1 : 0), text: insert }] }));
        const start = how === 'after' || how === 'end' ? i + 1 : i;
        const kept = was.filter((_, k) => how !== 'gone' || k !== i);
        const isOwn = ({ link }) => link === 'own';
        const spelled = `${said} with ${JSON.stringify(insert)} at ${at} reads ${JSON.stringify(read.map(({ letter }) => letter).join(''))}`;
        assert.equal(read.map(({ letter }) => letter).join(''), kept.slice(0, start).map(({ letter }) => letter).join('') + insert + kept.slice(start).map(({ letter }) => letter).join(''), spelled);
        read.splice(start, insert.length);
        // An edited address links to what it now says, or is none.
        const isEdited = k => isOwn(kept[k]) && [start - 1, start].some(near => kept[near] && isOwn(kept[near]) && kept.slice(Math.min(near, k), Math.max(near, k)).every(isOwn));
        kept.forEach((letter, k) => assert.deepEqual(isEdited(k) ? { ...read[k], link: 'own' } : read[k], letter, `${spelled}, but not letter ${k}`));
      }
    }
  });
}

for (const format of ['json', 'markdown']) {
  test(`a backslash in the text stays a letter, whatever is typed at any place of it (${format})`, () => {
    let typed = 0;
    for (const word of SLASHED) {
      for (const runs of [[{ text: word }], [{ text: 'in ' }, { text: word, bold: true }, { text: ' or so' }], [{ text: word }, { text: ' see', link: OTHER }]]) {
        const field = fieldOf({ id: 'p', type: 'paragraph', runs: normalizeInlines(runs) }, null);
        const opened = untyped(field, format);
        const was = field.runs.map(({ text }) => text).join('');
        const places = placesIn(opened.text, shorthandOptions(field, format, opened));
        assert.equal(places.length, was.length, `${was} opens as ${opened.text}`);
        for (let i = 0; i <= was.length; i++) {
          for (const insert of TYPED) {
            const at = i < was.length ? places[i] : places[i - 1] + 1;
            const next = opened.text.slice(0, at) + insert + opened.text.slice(at);
            const held = { ...opened, edits: [{ from: at, to: at, text: insert }] };
            const [ops, read] = [fieldOps(field, next, format, held), plainText(fieldRuns(field, next, format, held))];
            const said = `${JSON.stringify(insert)} typed at ${at} of ${JSON.stringify(opened.text)}`;
            assert.equal(read, was.slice(0, i) + insert + was.slice(i), said);
            assert.ok(ops.length > 0, said);
            typed += 1;
          }
        }
      }
    }
    assert.ok(typed > 5000, String(typed));
  });

  test(`a backslash typed before a character typed after it makes that one a letter (${format})`, () => {
    const field = fieldOf({ id: 'p', type: 'paragraph', runs: [{ text: 'C:\\' }] }, null);
    const opened = untyped(field, format);
    for (const insert of ['\\*a*', '\\_', '\\`x`', '\\[a](https://b.net)']) {
      const typed = { ...opened, edits: [{ from: 3, to: 3, text: insert }] };
      assert.equal(plainText(fieldRuns(field, `C:\\${insert}`, format, typed)), `C:\\${insert.slice(1)}`);
    }
  });
}
