// sourceSegments: the editor's shorthand split into drawn text and the shorthand that spells its
// marks, pinned to the one codec: what it draws is what shorthandToInlines reads.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';

import { atomsIn, inlinesToShorthand, markdownToDocument, shorthandToInlines, sourceMarks, sourceSegments } from './internal.ts';

const show = segments => segments.map(s => s.parts.map(p => (p.shorthand ? `[${p.text}]` : p.text)).join('')).join('|');
const marksOf = segments => segments.map(s => s.marks);

/** One entry per UTF-16 unit the inlines draw: the unit and what it is drawn as. */
function inlineUnits(inlines) {
  const units = [];
  for (const item of inlines) {
    if (item.break) units.push(['\n', '[]']);
    else if (typeof item.math === 'string') for (const u of item.math.split('')) units.push([u, 'math']);
    // An atom draws its own fallback, which the token may spell differently: one unit per atom.
    else if (typeof item.inline === 'string') units.push(['⟦', 'atom']);
    else {
      const { text, ...marks } = item;
      const key = JSON.stringify(Object.keys(marks).sort().map(k => [k, marks[k]]));
      for (const u of text.split('')) units.push([u, key]);
    }
  }
  return units;
}

/** The same for the segments, the shorthand dropped; a line break in code reads as a space, an atom as one unit. */
function segmentUnits(segments) {
  const units = [];
  for (const { marks, parts } of segments) {
    const kind = marks.math ? 'math' : marks.atom ? 'atom' : JSON.stringify(Object.keys(marks).sort().map(k => [k, marks[k]]));
    for (const part of parts) {
      if (marks.atom) {
        // Adjacent atoms' brackets join in one shorthand part; each opener is one atom.
        if (part.shorthand) for (const u of part.text) if (u === '⟦') units.push(['⟦', 'atom']);
        continue;
      }
      if (part.shorthand) continue;
      for (const u of part.text.split('')) units.push([marks.code && u === '\n' ? ' ' : u, kind]);
    }
  }
  return units;
}

function holds(source, dialect, existingAtoms = []) {
  const segments = sourceSegments(source, dialect, { existingAtoms });
  const what = `${dialect} ${JSON.stringify(source)}`;
  assert.equal(segments.map(s => s.parts.map(p => p.text).join('')).join(''), source, `spells ${what}`);
  for (const s of segments) {
    assert.ok(s.parts.length > 0 && s.parts.every(p => p.text !== ''), `no empty part in ${what}`);
  }
  for (let i = 1; i < segments.length; i++) {
    assert.notDeepEqual(segments[i].marks, segments[i - 1].marks, `neighbors differ in ${what}`);
  }
  const want = inlineUnits(shorthandToInlines(source, { dialect, existingAtoms }));
  assert.deepEqual(segmentUnits(segments), want, `reads as the codec does: ${what}`);
}

/** Each mark is one group: groups nest, each opens on shorthand but a bare address, and all shorthand lies in one. */
function groupsHold(source, dialect, existingAtoms = []) {
  const { segments, groups } = sourceMarks(source, dialect, { existingAtoms });
  const what = `${dialect} ${JSON.stringify(source)}`;
  const shorthand = [];
  for (const segment of segments) for (const part of segment.parts) for (let i = 0; i < part.text.length; i++) shorthand.push(Boolean(part.shorthand));
  for (const [i, a] of groups.entries()) {
    assert.ok(0 <= a.start && a.start < a.end && a.end <= source.length, `a group inside ${what}`);
    assert.ok(shorthand[a.start] || (a.mark === 'link' && a.inner.start === a.start && a.inner.end === a.end), `${source.slice(a.start, a.end)} opens on shorthand in ${what}`);
    for (const b of groups.slice(i + 1)) assert.ok(b.start >= a.end || b.end <= a.end, `groups nest in ${what}`);
  }
  shorthand.forEach((hidden, at) => {
    if (hidden) assert.ok(groups.some(g => g.start <= at && at < g.end), `shorthand at ${at} has a group in ${what}`);
  });
}

/** Every inline list in a document: block runs, item runs, cells, captions. */
function inlineLists(value, out = []) {
  if (Array.isArray(value)) {
    if (value.length && value.every(v => v && typeof v === 'object' && ('text' in v || 'break' in v || 'math' in v || 'inline' in v))) out.push(value);
    else for (const v of value) inlineLists(v, out);
  } else if (value && typeof value === 'object') for (const v of Object.values(value)) inlineLists(v, out);
  return out;
}

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

describe('sourceSegments', () => {
  it('splits shorthand into marks and the text they mark', () => {
    const segments = sourceSegments('a **bold** and [docs](https://x.y) end');
    assert.equal(show(segments), 'a |[**]bold[**]| and |[[]docs[](https://x.y)]| end');
    assert.deepEqual(marksOf(segments), [{}, { bold: true }, {}, { link: 'https://x.y' }, {}]);
    assert.deepEqual(sourceSegments(''), []);
  });

  it('marks nested delimiters with every mark their run made', () => {
    assert.equal(show(sourceSegments('***a***')), '[***]a[***]');
    assert.deepEqual(marksOf(sourceSegments('***a***')), [{ bold: true, italic: true }]);
    assert.equal(show(sourceSegments('**a *b* c**')), '[**]a |[*]b[*]| c[**]');
  });

  it('keeps unmatched delimiters, escapes and half-typed links as text', () => {
    assert.equal(show(sourceSegments('a ** b')), 'a ** b');
    assert.equal(show(sourceSegments('2\\*3')), '2[\\]*3');
    assert.equal(show(sourceSegments('[docs](')), '[docs](');
  });

  it('spells code, math, highlights, atoms and line breaks', () => {
    assert.equal(show(sourceSegments('x `` a` `` y')), 'x |[`` ]a`[ ``]| y');
    assert.equal(show(sourceSegments('m $x^2$ n')), 'm |[$]x^2[$]| n');
    assert.equal(show(sourceSegments('=={warning}hot==')), '[=={warning}]hot[==]');
    assert.deepEqual(marksOf(sourceSegments('=={warning}hot==')), [{ highlight: 'warning' }]);
    const atom = { id: 'at1', inline: 'x-demo-term', version: 1, attributes: {}, fallback: 'GPU' };
    assert.equal(show(sourceSegments('see ⟦GPU#at1⟧', 'jinshu', { existingAtoms: [atom] })), 'see |[⟦]GPU[#at1⟧]');
    assert.equal(show(sourceSegments('a\nb')), 'a\nb');
    assert.equal(show(sourceSegments('<https://x.y>', 'markdown')), '[<]https://x.y[>]');
  });

  it('reads every inline list of the corpus as the codec does, in both dialects', () => {
    const corpus = new URL('../testing/corpus/', import.meta.url);
    const lists = [];
    for (const f of readdirSync(new URL('valid/', corpus)).filter(f => f.endsWith('.json'))) {
      inlineLists(JSON.parse(readFileSync(new URL(`valid/${f}`, corpus), 'utf8')).blocks, lists);
    }
    for (const f of readdirSync(new URL('markdown/', corpus)).filter(f => f.endsWith('.md'))) {
      inlineLists(markdownToDocument(readFileSync(new URL(`markdown/${f}`, corpus), 'utf8')).doc?.blocks ?? [], lists);
    }
    assert.ok(lists.length > 20, `found ${lists.length} inline lists`);
    for (const runs of lists) {
      for (const dialect of ['jinshu', 'markdown']) {
        holds(inlinesToShorthand(runs, { dialect }), dialect, atomsIn(runs));
        groupsHold(inlinesToShorthand(runs, { dialect }), dialect, atomsIn(runs));
      }
    }
  });

  it('reads 4000 random strings as the codec does', () => {
    const atom = { id: 'id', inline: 'x-demo-term', version: 1, attributes: {}, fallback: 'x' };
    const alphabet = ['**', '*', '_', '__', '~', '~~', '++', '==', '=={tone}', '=={danger}', '^', '`', '``', '$', '$$', '\\', '\\*', '[', ']', '](', '](https://x.y)', '(', ')', '![', '<', '>', '<https://a.b>', '⟦x#id⟧', '⟦', '⟧', '#', '\n', ' ', ' ', 'a', 'b', 'word', '中', '文', '😀', '.', '{', '}', 'www.x.com'];
    const rand = rng(20261206);
    for (let i = 0; i < 4000; i++) {
      const len = 1 + Math.floor(rand() * 16);
      let s = '';
      for (let k = 0; k < len; k++) s += alphabet[Math.floor(rand() * alphabet.length)];
      holds(s, i % 2 ? 'markdown' : 'jinshu', [atom]);
      groupsHold(s, i % 2 ? 'markdown' : 'jinshu', [atom]);
    }
  });
});

describe('sourceMarks', () => {
  const groups = (source, dialect = 'jinshu', existingAtoms = []) =>
    sourceMarks(source, dialect, { existingAtoms }).groups.map(g => source.slice(g.start, g.end));

  it('makes one group of each mark: both delimiters, a whole link, an escape with its character', () => {
    assert.deepEqual(groups('a **b *i* c** d'), ['**b *i* c**', '*i*']);
    assert.deepEqual(groups('***bi***'), ['***bi***', '**bi**']);
    assert.deepEqual(groups('see [docs](https://x.y) end'), ['[docs](https://x.y)']);
    assert.deepEqual(groups('x \\* y \\\\*'), ['\\*', '\\\\']);
    assert.deepEqual(groups('`c` $x^2$ =={warning}hot== ~~s~~'), ['`c`', '$x^2$', '=={warning}hot==', '~~s~~']);
    const atom = { id: 'at1', inline: 'x-demo-term', version: 1, attributes: {}, fallback: 'GPU' };
    assert.deepEqual(groups('see ⟦GPU#at1⟧⟦GPU#at1⟧', 'jinshu', [atom]), ['⟦GPU#at1⟧', '⟦GPU#at1⟧']);
    assert.deepEqual(groups('<https://x.y>', 'markdown'), ['<https://x.y>']);
    assert.deepEqual(groups('a ** b [x]('), []);
  });

  it('gives two marks that meet one shared edge, so a caret there touches both', () => {
    const { groups: [bold, code] } = sourceMarks('**a**`b`');
    assert.equal(bold.end, 5);
    assert.equal(code.start, 5);
  });
});

it('amounts and faces in prose are text, and stay so when written back', () => {
  for (const text of ['5$和6$', '价5$到6$', '^_^ ^_^', '(*^_^*)', '(^_^) (^_^)']) {
    assert.deepEqual(shorthandToInlines(text), [{ text }]);
    assert.equal(inlinesToShorthand([{ text }]), text);
  }
  assert.deepEqual(shorthandToInlines('2$x$和$速度$'), [{ text: '2' }, { math: 'x' }, { text: '和' }, { math: '速度' }]);
  for (const runs of [[{ text: '——', italic: true }], [{ text: '5' }, { math: '和' }]]) assert.deepEqual(shorthandToInlines(inlinesToShorthand(runs)), runs);
});

it('a source the scanner cannot spell back is one plain segment', () => {
  const source = 'a **b**\r\nc';
  const spelled = sourceSegments(source).flatMap(segment => segment.parts.map(part => part.text)).join('');
  assert.equal(spelled, source);
});
