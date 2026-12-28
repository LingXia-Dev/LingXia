import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  applyOps,
  audio,
  callout,
  checkDocument,
  codeBlock,
  columns,
  createDocument,
  createRegistry,
  defineBlock,
  defineInline,
  details,
  divider,
  exportAiSchema,
  fileBlock,
  heading,
  image,
  inlineKind,
  inlineMath,
  list,
  listItem,
  mathBlock,
  normalizeDocument,
  paragraph,
  markupToBlocks,
  plainText,
  quote,
  run,
  table,
  tableRow,
  documentToMarkup,
  video,
} from './schema/internal.ts';
import { toolsOver } from './testing/agent.mjs';
import { atomsIn, inlinesToShorthand, shorthandToInlines } from './JinshuEditor/inlineMarkdown.ts';
import { internals } from './source/internal.ts';
import { asideOf, createJinshuSource } from './testing/source.mjs';
import { ownBlock, ownInline } from './testing/own.mjs';

const quiz = defineBlock({
  type: 'x-demo-quiz',
  version: 2,
  upgrade: attributes => attributes,
  attributesSchema: {
    type: 'object',
    required: ['question'],
    properties: { question: { type: 'string', minLength: 1 }, answerIndex: { type: 'integer', minimum: 0 } },
    additionalProperties: false,
  },
  content: 'none',
  aiDescription: 'Quiz.',
  fallbackText: attributes => `[Quiz] ${attributes.question}`,
});
const aside = defineBlock({
  type: 'x-demo-aside',
  version: 1,
  attributesSchema: { type: 'object' },
  content: { blocks: 'paragraph+' },
  aiDescription: 'Aside.',
  fallbackText: () => '[Aside]',
});
const term = defineInline({
  inline: 'x-demo-term',
  version: 1,
  attributesSchema: { type: 'object', properties: { key: { type: 'string' } } },
  aiDescription: 'Glossary term.',
  fallbackText: attributes => String(attributes.key),
});
const registry = createRegistry({ blocks: [quiz, aside], inlines: [term] });

const errors = problems => problems.filter(p => p.severity === 'error');

/** Markup → document the way an agent's full rewrite would read it. */
function docFromMarkup(markup) {
  const parsed = markupToBlocks(markup, { registry });
  assert.deepEqual(errors(parsed.problems), [], 'markup parses cleanly');
  return normalizeDocument(
    {
      version: parsed.version ?? 1,
      ...(parsed.id !== undefined ? { id: parsed.id } : {}),
      ...(parsed.title !== undefined ? { title: parsed.title } : {}),
      ...(parsed.lang !== undefined ? { lang: parsed.lang } : {}),
      ...(parsed.meta !== undefined ? { meta: parsed.meta } : {}),
      blocks: parsed.blocks,
    },
    { registry },
  );
}

/** Every block kind, every field, every inline kind and mark. */
export function kitchenSinkDoc() {
  const term1 = ownInline('x-demo-term', { key: 'GPU' }, 'GPU', { id: 'at_1' });
  return createDocument({
    id: 'sink',
    title: 'Kitchen <sink> & "quotes"',
    lang: 'zh-CN',
    meta: { course: 42, tags: ['a', 'b'] },
    blocks: [
      heading(1, [run('Title '), run('it', { italic: true })], { id: 'h1' }),
      heading(2, 'Second', { id: 'h2' }),
      paragraph([
          run('  lead & <tag> "q"  '),
          run('b', { bold: true }),
          run('i', { italic: true }),
          run('u', { underline: true }),
          run('s', { strike: true }),
          run('c*d', { code: true }),
          run('sub', { script: 'sub' }),
          run('sup', { script: 'super' }),
          run('acc', { highlight: 'accent' }),
          run('warn', { highlight: 'warning', bold: true }),
          run('ok', { highlight: 'success' }),
          run('bad', { highlight: 'danger' }),
          run('ext', { link: 'https://example.com/a?b=1&c="2"' }),
          run('in-page', { link: '#h2', bold: true, italic: true }),
          { break: true },
          inlineMath('a < b & c'),
          term1,
          run(' tail'),
        ], { id: 'p1' }),
      quote([paragraph('quoted', { id: 'q1p' })], { id: 'q1' }),
      callout('tip', [paragraph('body', { id: 'c1p' })], { id: 'c1', title: [run('Ti'), run('tle', { underline: true })] }),
      callout('danger', [paragraph('untitled', { id: 'c2p' })], { id: 'c2' }),
      details('Summary', [paragraph('hidden', { id: 'd1p' })], { id: 'd1', defaultOpen: true }),
      details('Closed', [paragraph('hidden2', { id: 'd2p' })], { id: 'd2' }),
      list('task', [
        listItem('done', { id: 'li1', checked: true }),
        listItem('todo', { id: 'li2' }),
      ], { id: 'l1' }),
      list('ordered', [
        listItem('three', { id: 'li3', blocks: [codeBlock('x()', { language: 'ts', id: 'lc1' }), list('bullet', [listItem('deep', { id: 'li4' })], { id: 'l3' })] }),
        listItem([], { id: 'li5', blocks: [image('./a.png', { alt: '', id: 'limg' })] }),
      ], { id: 'l2', start: 3 }),
      codeBlock('def f():\n    return "```"\n', { language: 'python', id: 'code1', filename: 'f.py', highlightLines: [1, 2] }),
      codeBlock('', { language: 'text', id: 'code2' }),
      mathBlock('\\frac{a}{b} < 1 & x', { id: 'm1' }),
      table(tableRow(['H1', [run('H2', { bold: true })]], { id: 'r0' }), [tableRow(['a', 'b'], { id: 'r1' }), tableRow(['', [run('x', { code: true })]], { id: 'r2' })], {
        id: 't1',
        align: ['start', 'center'],
        widths: [2, 1],
      }),
      table(null, [tableRow(['only'], { id: 'r9' })], { id: 't2' }),
      columns([{ id: 'col1', blocks: [paragraph('L', { id: 'cp1' })] }, { id: 'col2', blocks: [paragraph('R', { id: 'cp2' })] }], { id: 'cols', widths: [1, 2] }),
      divider({ id: 'hr1' }),
      image('./img.png', { id: 'img1', alt: 'Alt "x"', width: 480, height: 270, size: 'md', caption: [run('cap '), run('b', { bold: true })] }),
      video('https://cdn.example.com/v.mp4', {
        id: 'v1',
        poster: './poster.png',
        durationMs: 125400,
        caption: 'Video caption',
        chapters: [{ atMs: 0, title: 'Intro' }, { atMs: 3200, title: '第二 <章>' }],
        subtitles: [{ src: './zh.vtt', lang: 'zh-CN', label: '中文' }, { lang: 'en', label: 'English', vtt: 'WEBVTT\n\n00:00.000 --> 00:02.500\nWhere <i>f</i> heads & stays' }],
        seek: 'played-only',
        maxRate: 1.5,
      }),
      audio('./a.mp3', {
        id: 'a1',
        title: 'Episode',
        cover: './cover.png',
        durationMs: 61001,
        chapters: [{ atMs: 500, title: 'Start' }],
        transcript: [paragraph('spoken', { id: 'tp1' })],
      }),
      fileBlock('./slides.pdf', 'slides.pdf', { id: 'f1', display: 'inline', mimeType: 'application/pdf', sizeBytes: 123456, pageCount: 12, description: 'Deck' }),
      ownBlock('x-demo-quiz', { question: '1+1?', answerIndex: 1 }, '', { id: 'x1', version: 2 }),
      ownBlock('x-demo-aside', { tone: 'calm' }, '[Aside]', { id: 'x2', blocks: [paragraph('aside body', { id: 'x2p' })] }),
      ownBlock('x-other-note', { n: [1, { k: 'v' }] }, 'Note fallback', { id: 'x3', runs: [run('note '), run('text', { bold: true })] }),
    ],
  });
}

describe('Markup is lossless', () => {
  it('normalize(parse(documentToMarkup(doc))) equals normalize(doc) for a doc with every block and inline kind', () => {
    const doc = normalizeDocument(kitchenSinkDoc(), { registry });
    assert.deepEqual(errors(checkDocument(doc, { registry })), []);
    const markup = documentToMarkup(doc, { registry });
    assert.deepEqual(docFromMarkup(markup), doc);
    // Canonical spellings: same names and units as the JSON fields.
    for (const piece of ['durationMs="125400"', 'width="480"', 'widths="2,1"', 'align="start,center"', 'highlightLines="1,2"', 'language="python"', 'defaultOpen="true"', '<chapter atMs="3200">', '<track src="./zh.vtt" lang="zh-CN" label="中文"/>', '<track lang="en" label="English">WEBVTT\n\n00:00.000 --&gt; 00:02.500\nWhere &lt;i&gt;f&lt;/i&gt; heads &amp; stays</track>', 'seek="played-only" maxRate="1.5"', '<tr id="r1">', 'headerRow="true"', '<attributes>', 'sizeBytes="123456"', 'pageCount="12"', 'fallback="Note fallback"']) {
      assert.ok(markup.includes(piece), `markup has ${piece}`);
    }
  });

  it('writes a custom block that has no attributes, which an app may have stored', () => {
    const doc = createDocument({ blocks: [{ id: 'x', type: 'x-other-line', fallback: 'A line' }] });
    assert.equal(documentToMarkup(doc), '<x-other-line id="x" fallback="A line"/>');
  });

  it('an outline sets each heading in under the one above it', () => {
    const doc = createDocument({ title: 'Plan', blocks: [heading(1, 'One', { id: 'a' }), paragraph('Text', { id: 'p' }), heading(2, 'Under it', { id: 'b' })] });
    assert.equal(documentToMarkup(doc, { outline: true }), '# Plan\n- [h1 id="a"] One\n  - [h2 id="b"] Under it');
  });

  it('reads a table as HTML has it, with its head and body', () => {
    const [read] = markupToBlocks('<table><thead><tr><th>A</th><th>B</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>').blocks;
    assert.deepEqual([read.headerRow, read.rows.map(row => row.cells.map(cell => plainText(cell.runs)))], [true, [['A', 'B'], ['1', '2']]]);
  });

  it('keeps lang without a title and a non-default version in the <doc> wrapper', () => {
    const doc = normalizeDocument(createDocument({ lang: 'en', blocks: [paragraph('x', { id: 'p' })] }));
    assert.equal(docFromMarkup(documentToMarkup(doc)).lang, 'en');
  });

  it('a long document is written whole, though an agent reads it in parts', () => {
    const doc = createDocument({ blocks: Array.from({ length: 60 }, (_, i) => paragraph('word '.repeat(200).trim(), { id: `p${i}` })) });
    assert.deepEqual(docFromMarkup(documentToMarkup(doc)).blocks.map(b => b.id), doc.blocks.map(b => b.id));
  });

  it('rewrite with an unmodified documentToMarkup changes nothing', () => {
    const doc = normalizeDocument(kitchenSinkDoc(), { registry });
    const res = applyOps(doc, [{ op: 'rewrite', markup: documentToMarkup(doc, { registry }) }], { registry });
    assert.deepEqual(errors(res.problems), []);
    assert.deepEqual(res.doc, doc);
  });
});

describe('Unknown keys and versions', () => {
  const unknownKeys = problems => errors(problems).filter(p => p.code === 'UNKNOWN_FIELD').map(p => p.message.match(/"([^"]+)"/)[1]).sort();

  it('a key the format does not list is an error at every level, and normalizing does not hide it', () => {
    const raw = {
      version: 1,
      futureRoot: 'r',
      blocks: [
        { id: 'p', type: 'paragraph', runs: [{ text: 'a', futureMark: 1 }, { inline: 'x-demo-term', id: 'at', attributes: { key: 'k' }, fallback: 'k', futureAtom: 1 }], futureBlock: true },
        { id: 'l', type: 'list', style: 'bullet', items: [{ id: 'li', runs: [], futureItem: 2 }] },
        { id: 'c', type: 'columns', columns: [{ id: 'c1', blocks: [paragraph('x', { id: 'cx1' })], w: 1 }, { id: 'c2', blocks: [paragraph('y', { id: 'cx2' })] }] },
        { id: 't', type: 'table', rows: [{ id: 'r', cells: [{ runs: [] }], futureRow: 3 }] },
        { id: 'x', type: 'x-a-b', version: 1, attributes: {}, fallback: 'f', futureExt: 4 },
        { id: 'v', type: 'video', src: 'a.mp4', chapters: [{ atMs: 1, title: 't', futureChapter: 5 }] },
      ],
    };
    const expected = ['futureAtom', 'futureBlock', 'futureChapter', 'futureExt', 'futureItem', 'futureMark', 'futureRoot', 'futureRow', 'w'];
    assert.deepEqual(unknownKeys(checkDocument(raw, { registry })), expected);
    assert.deepEqual(unknownKeys(checkDocument(normalizeDocument(raw, { registry }), { registry })), expected);
    const message = errors(checkDocument(raw, { registry })).find(p => p.message.includes('"futureBlock"')).message;
    assert.match(message, /runs/, 'the message names the fields the block does have');
  });

  it('an edit that writes an unknown key is refused', () => {
    const doc = createDocument({ blocks: [paragraph('x', { id: 'p' })] });
    const res = applyOps(doc, [{ op: 'replace', id: 'p', blocks: [{ ...paragraph('y', { id: 'p' }), color: 'red' }] }]);
    assert.equal(res.doc, doc);
    assert.deepEqual(unknownKeys(res.problems), ['color']);
  });

  it('a newer document is an error: checkDocument reports VERSION and applyOps refuses every edit', () => {
    const newer = normalizeDocument({ version: 2, blocks: [paragraph('x', { id: 'p' })] });
    assert.equal(newer.version, 2, 'normalizing does not hide the version');
    assert.deepEqual(errors(checkDocument(newer)).map(p => p.code), ['VERSION']);
    const res = applyOps(newer, [{ op: 'edit', id: 'p', find: 'x', replace: 'y' }]);
    assert.equal(res.doc, newer);
    assert.ok(errors(res.problems).some(p => p.code === 'VERSION'));
  });

  it('a custom block or inline atom newer than its registered spec is an error', () => {
    const doc = createDocument({
      blocks: [
        ownBlock('x-demo-quiz', { question: 'q' }, '', { id: 'x', version: 3 }),
        { ...paragraph('', { id: 'p' }), runs: [ownInline('x-demo-term', { key: 'k' }, 'k', { id: 'at', version: 2 })] },
      ],
    });
    const found = errors(checkDocument(doc, { registry })).filter(p => p.code === 'VERSION');
    assert.deepEqual(found.map(p => p.id).sort(), ['p', 'x']);
    const edit = applyOps(doc, [{ op: 'update', id: 'x', attributes: { question: 'r' } }], { registry });
    assert.ok(errors(edit.problems).some(p => p.code === 'VERSION' && p.id === 'x'), 'an edit to the newer block is refused');
    assert.ok(checkDocument(createDocument({ blocks: [ownBlock('x-demo-quiz', { question: 'q' }, '', { id: 'x', version: 2 })] }), { registry }).every(p => p.code !== 'VERSION'));
  });

  it('has no legacy spellings: old shapes are simply invalid, and a stored draft of one is not opened', async () => {
    const old = { version: 1, blocks: [{ id: 't', type: 'table', header: [[{ text: 'A' }]], rows: [[[{ text: '1' }]]] }, { id: 'x', type: 'x-a-b', v: 2, attributes: {}, fallback: 'f' }] };
    const problems = checkDocument(normalizeDocument(old));
    assert.ok(errors(problems).some(p => p.message.includes('row')), 'old table rows are invalid');
    assert.ok(errors(problems).some(p => p.code === 'UNKNOWN_FIELD' && p.message.includes('"header"')), 'old header key is unknown');
    assert.ok(errors(problems).some(p => p.code === 'UNKNOWN_FIELD' && p.message.includes('"v"')), 'v is an unknown key, not version');
    const map = new Map([['jinshu:draft:k', { doc: old }]]);
    const storage = { get: async k => map.get(k), set: async (k, v) => map.set(k, v), delete: async k => map.delete(k) };
    const source = createJinshuSource({ key: 'k', storage, defaultDoc: createDocument({ blocks: [paragraph('x', { id: 'p' })] }) });
    assert.equal(await internals(source).restoreDraft(), false);
    assert.equal(asideOf(source).reason, 'invalid');
  });
});

describe('Validation completeness', () => {
  const bad = (block, message) => {
    const problems = errors(checkDocument(createDocument({ blocks: [block] }), { registry }));
    assert.ok(problems.length > 0, `${message}: expected an error`);
  };

  it('checks enums and types from the field table', () => {
    bad({ ...image('a.png', { alt: '' }), id: 'i', size: 'huge' }, 'size');
    bad({ ...fileBlock('a.pdf', 'a'), id: 'f', display: 'popup' }, 'display');
    bad(paragraph([{ text: 'x', highlight: 'neon' }], { id: 'p' }), 'highlight');
    bad(paragraph([{ text: 'x', script: 'mid' }], { id: 'p' }), 'script');
    bad(paragraph([{ text: 'x', bold: 'yes' }], { id: 'p' }), 'bold');
    bad({ ...heading(1, 'x', { id: 'h' }), level: 9 }, 'level');
    bad({ ...image('a.png', { alt: '' }), id: 'i', width: -3 }, 'width');
  });

  it('checks every URL-like field', () => {
    bad(audio('a.mp3', { id: 'a', cover: 'javascript:alert(1)' }), 'audio.cover');
    bad(video('a.mp4', { id: 'v', poster: 'data:text/html,x' }), 'poster');
    bad(video('a.mp4', { id: 'v', subtitles: [{ src: '../../etc/x.vtt', lang: 'en', label: 'EN' }] }), 'subtitle src');
    bad(fileBlock('vbscript:x', 'a', { id: 'f' }), 'file src');
  });

  it('checks a video\'s rules and that each subtitle has its file or its WebVTT text', () => {
    bad(video('a.mp4', { id: 'v', seek: 'skip' }), 'seek');
    bad(video('a.mp4', { id: 'v', maxRate: 0 }), 'maxRate');
    bad(video('a.mp4', { id: 'v', subtitles: [{ lang: 'en', label: 'EN' }] }), 'subtitle without src or vtt');
    bad(video('a.mp4', { id: 'v', subtitles: [{ lang: 'en', label: 'EN', vtt: '1\n00:00.000 --> 00:01.000\nHi' }] }), 'vtt without its header');
    const ok = createDocument({ blocks: [video('a.mp4', { id: 'v', seek: 'none', maxRate: 1, subtitles: [{ lang: 'en', label: 'EN', vtt: 'WEBVTT\n\n00:00.000 --> 00:01.000\nHi' }] })] });
    assert.deepEqual(errors(checkDocument(ok, { registry })), []);
  });

  it('enforces the content model of a custom block', () => {
    bad(ownBlock('x-demo-quiz', { question: 'q' }, '', { id: 'x', version: 2, runs: [run('no')] }), 'content none');
    bad(ownBlock('x-demo-aside', {}, '', { id: 'x', runs: [run('no')] }), 'block content with runs');
  });

  it('reports conflicting inline keys as an error and dangling #links as warnings', () => {
    bad(paragraph([{ text: 'x', math: 'y' }], { id: 'p' }), 'conflict');
    assert.equal(inlineKind({ text: 'x', math: 'y' }), undefined);
    const problems = checkDocument(createDocument({ blocks: [paragraph([run('go', { link: '#nowhere' })], { id: 'p' })] }));
    assert.ok(problems.some(p => p.severity === 'warning' && p.message.includes('#nowhere')));
    assert.deepEqual(errors(problems), []);
  });
});

describe('applyOps is constrained and never throws', () => {
  const base = () =>
    createDocument({
      blocks: [
        heading(1, 'T', { id: 'h' }),
        paragraph([run('Hello '), run('bold world', { bold: true }), run(' end')], { id: 'p' }),
        image('a.png', { id: 'img', alt: '' }),
        table(tableRow(['A', 'B'], { id: 'r0' }), [tableRow(['1', '2'], { id: 'r1' }), tableRow(['3', '4'], { id: 'r2' })], { id: 't' }),
        list('task', [listItem('a', { id: 'la' }), listItem('b', { id: 'lb' })], { id: 'l' }),
        ownBlock('x-demo-quiz', { question: 'q' }, '', { id: 'x', version: 2 }),
      ],
    });

  it('validates update values before normalizing', () => {
    const doc = base();
    const r1 = applyOps(doc, [{ op: 'update', id: 'h', attributes: { level: 9 } }], { registry });
    assert.equal(r1.doc, doc);
    assert.equal(r1.problems[0].code, 'INVALID');
    const r2 = applyOps(doc, [{ op: 'update', id: 'img', attributes: { caption: 'text' } }], { registry });
    assert.equal(r2.problems[0].code, 'INVALID');
    const r3 = applyOps(doc, [{ op: 'update', id: 'img', attributes: { color: 'red' } }], { registry });
    assert.equal(r3.problems[0].code, 'UNKNOWN_FIELD');
    for (const key of ['runs', 'type', 'id', 'rows']) {
      const r = applyOps(doc, [{ op: 'update', id: key === 'rows' ? 't' : 'p', attributes: { [key]: [] } }], { registry });
      assert.equal(r.problems[0].code, 'UNKNOWN_FIELD', key);
    }
    const r4 = applyOps(doc, [{ op: 'update', id: 'x', attributes: { bogus: 1 } }], { registry });
    assert.equal(r4.problems[0].code, 'UNKNOWN_FIELD');
    const ok = applyOps(doc, [{ op: 'update', id: 'img', attributes: { size: 'sm', caption: [run('c')] } }, { op: 'update', id: 'la', attributes: { checked: true } }], { registry });
    assert.deepEqual(errors(ok.problems), []);
    assert.equal(ok.doc.blocks[2].size, 'sm');
    assert.equal(ok.doc.blocks[4].items[0].checked, true);
    assert.equal('checked' in ok.doc.blocks[4].items[1], false, 'checked:false is omitted');
  });

  it('survives malformed ops without throwing', () => {
    const doc = base();
    const junk = [null, 1, 'x', {}, { op: 'nope' }, { op: 'insert' }, { op: 'insert', at: 5, markup: '<p>x</p>' }, { op: 'insert', at: { end: 'doc' }, blocks: [null] },
      { op: 'insert', at: { end: 'doc' }, blocks: [{ type: 'table', rows: 'x' }] }, { op: 'replace', id: 'p', markup: 42 }, { op: 'edit', id: 'p' },
      { op: 'edit', id: 'p', find: 'Hello', replace: null }, { op: 'update', id: 'p' }, { op: 'update', id: 'img', attributes: { caption: 'text' } },
      { op: 'update', id: 'img', attributes: { caption: [null, 5] } }, { op: 'table-row', id: 't', action: 'insert', cells: 'x' }, { op: 'table-row', id: 't', action: 'warp' },
      { op: 'table-column', id: 't', action: 'insert', index: 'a' }, { op: 'move', id: 'p' }, { op: 'set-meta', title: 5 }, { op: 'rewrite' },
      { op: 'text', target: null }, { op: 'text', target: { blockId: 'p' }, from: 0, to: 1, insert: 'x' }, { op: 'mark', target: { blockId: 'p' }, from: 0, to: 2, add: { bold: 'yes' } },
      { op: 'split', id: 'p', at: 'x' }, { op: 'set-type', id: 'p', type: 'weird' }, { op: 'update', id: 'h', attributes: { level: '2' } }];
    for (const op of junk) {
      let res;
      assert.doesNotThrow(() => { res = applyOps(doc, [op], { registry }); }, JSON.stringify(op));
      assert.equal(res.doc, doc, `rejected: ${JSON.stringify(op)}`);
      assert.ok(errors(res.problems).length > 0, `reported: ${JSON.stringify(op)}`);
    }
    assert.doesNotThrow(() => applyOps(doc, 'not an array', { registry }));
    assert.doesNotThrow(() => checkDocument({ version: 1, blocks: [null, 5, { type: 'list', items: [null] }, { id: 't', type: 'table', rows: [null, { id: 'r', cells: [null] }] }] }));
  });

  it('beside a list item goes what can be an item, before or after it; anything else is refused', () => {
    const doc = base();
    const beside = (at, blocks) => {
      const res = applyOps(doc, [{ op: 'insert', at, blocks }], { registry });
      const [problem] = errors(res.problems);
      if (problem) assert.equal(res.doc, doc);
      return problem ? problem.message : res.doc.blocks[4].items.map(item => `${item.id} ${plainText(item.runs)}`);
    };
    const line = paragraph('new', { id: 'n' });
    const two = list('bullet', [listItem('x', { id: 'x1' }), listItem('y', { id: 'y1' })]);
    assert.deepEqual(beside({ before: 'lb' }, [line]), ['la a', 'n new', 'lb b']);
    assert.deepEqual(beside({ after: 'lb' }, [line, two]), ['la a', 'lb b', 'n new', 'x1 x', 'y1 y']);
    assert.deepEqual(beside({ before: 'la' }, [two]), ['x1 x', 'y1 y', 'la a', 'lb b']);
    for (const [block, name] of [[heading(2, 'No', { id: 'n' }), 'heading'], [image('b.png', { id: 'n', alt: '' }), 'image']]) assert.match(beside({ after: 'la' }, [line, block]), new RegExp(`"${name}"`));
  });

  it('splits a heading in two, and at its end starts plain text', () => {
    const doc = base();
    const at = (id, place) => applyOps(doc, [{ op: 'split', id, at: place, newId: 'n' }]).doc.blocks.slice(id === 'h' ? 0 : 1, id === 'h' ? 2 : 3).map(b => `${b.type} ${b.id} ${plainText(b.runs)}`);
    assert.deepEqual([at('h', 0), at('h', 1), at('p', 5)], [['heading h ', 'heading n T'], ['heading h T', 'paragraph n '], ['paragraph p Hello', 'paragraph n  bold world end']]);
  });

  it('merges text into the paragraph or heading above it, and nothing else', () => {
    const blocks = [
      heading(2, 'Title', { id: 'h' }), paragraph([run(' and '), run('more', { italic: true })], { id: 'a' }), heading(3, '!', { id: 'h3' }), paragraph('?', { id: 'b' }),
      image('a.png', { id: 'img', alt: '' }), paragraph('after a picture', { id: 'c' }), quote([paragraph('q', { id: 'q1' })], { id: 'q' }),
    ];
    const doc = createDocument({ blocks });
    const joined = applyOps(doc, [{ op: 'merge', id: 'b' }, { op: 'merge', id: 'a' }, { op: 'merge', id: 'h3' }]);
    assert.deepEqual(errors(joined.problems), []);
    assert.deepEqual(joined.doc.blocks.slice(0, 2), [{ ...blocks[0], runs: [{ text: 'Title and ' }, { text: 'more', italic: true }, { text: '!?' }] }, blocks[4]]);
    for (const id of ['h', 'img', 'c', 'q', 'q1']) {
      const refused = applyOps(doc, [{ op: 'merge', id }]);
      assert.equal(refused.doc, doc, id);
      assert.match(refused.problems[0].message, /no previous sibling to merge with|Only paragraph\/heading blocks/, id);
    }
  });

  it('addresses table rows by id', () => {
    const doc = base();
    const ins = applyOps(doc, [{ op: 'table-row', id: 't', action: 'insert', rowId: 'rn', after: 'r1', cells: [{ runs: [run('n')] }] }], { registry });
    assert.deepEqual(errors(ins.problems), []);
    assert.deepEqual(ins.doc.blocks[3].rows.map(r => r.id), ['r0', 'r1', 'rn', 'r2']);
    const mv = applyOps(ins.doc, [{ op: 'table-row', id: 't', action: 'move', rowId: 'r2', before: 'r1' }], { registry });
    assert.deepEqual(mv.doc.blocks[3].rows.map(r => r.id), ['r0', 'r2', 'r1', 'rn']);
    const del = applyOps(mv.doc, [{ op: 'table-row', id: 't', action: 'delete', rowId: 'r1' }], { registry });
    assert.deepEqual(del.doc.blocks[3].rows.map(r => r.id), ['r0', 'r2', 'rn']);
    assert.equal(applyOps(doc, [{ op: 'table-row', id: 't', action: 'delete', rowId: 'zz' }], { registry }).problems[0].code, 'NOT_FOUND');
    const cell = applyOps(doc, [{ op: 'edit', id: 't', field: { cell: ['r2', 1] }, find: '4', replace: '44' }], { registry });
    assert.equal(plainText(cell.doc.blocks[3].rows[2].cells[1].runs), '44');
  });

  it('edit matches plain text across marks and keeps the marks at the match', () => {
    const doc = base();
    const across = applyOps(doc, [{ op: 'edit', id: 'p', find: 'Hello bold', replace: 'Hi' }], { registry });
    assert.deepEqual(errors(across.problems), []);
    assert.deepEqual(across.doc.blocks[1].runs, [{ text: 'Hi' }, { text: ' world', bold: true }, { text: ' end' }]);
    const inherit = applyOps(doc, [{ op: 'edit', id: 'p', find: 'world', replace: 'planet' }], { registry });
    assert.deepEqual(inherit.doc.blocks[1].runs, [{ text: 'Hello ' }, { text: 'bold planet', bold: true }, { text: ' end' }]);
    const marked = applyOps(doc, [{ op: 'edit', id: 'p', find: 'end', replace: '<i>fin</i>' }], { registry });
    assert.deepEqual(marked.doc.blocks[1].runs.at(-1), { text: 'fin', italic: true });
    assert.equal(applyOps(doc, [{ op: 'edit', id: 'p', find: '<b>bold', replace: 'x' }], { registry }).problems[0].code, 'NO_MATCH');
  });

  it('set-type only converts without loss', () => {
    const doc = createDocument({
      blocks: [
        list('bullet', [listItem('a', { id: 'a' }), listItem('b', { id: 'b' })], { id: 'l2' }),
        list('bullet', [listItem([run('one', { bold: true })], { id: 'c' })], { id: 'l1' }),
        codeBlock('a\nb', { language: 'ts', id: 'cm' }),
        codeBlock('ab', { language: 'ts', id: 'cs' }),
        image('a.png', { id: 'img', alt: '' }),
        paragraph([run('x', { bold: true })], { id: 'pb' }),
        paragraph('plain', { id: 'pp' }),
      ],
    });
    const lost = (op, word) => {
      const res = applyOps(doc, [op]);
      assert.equal(res.doc, doc);
      assert.equal(res.problems[0].code, 'INVALID');
      assert.match(res.problems[0].message, word);
    };
    lost({ op: 'set-type', id: 'l2', type: 'paragraph' }, /list item/);
    lost({ op: 'set-type', id: 'cm', type: 'paragraph' }, /line breaks/);
    lost({ op: 'set-type', id: 'img', type: 'paragraph' }, /image/);
    lost({ op: 'set-type', id: 'pb', type: 'heading', level: 2 }, /bold/);
    lost({ op: 'set-type', id: 'pb', type: 'code' }, /formatting/);
    const ok = applyOps(doc, [
      { op: 'set-type', id: 'l1', type: 'paragraph' },
      { op: 'set-type', id: 'cs', type: 'paragraph' },
      { op: 'set-type', id: 'pp', type: 'heading', level: 3 },
      { op: 'set-type', id: 'l2', type: 'list', style: 'ordered' },
    ]);
    assert.deepEqual(errors(ok.problems), []);
    assert.deepEqual(ok.doc.blocks[1], { id: 'l1', type: 'paragraph', runs: [{ text: 'one', bold: true }] });
    assert.deepEqual(ok.doc.blocks[3].runs, [{ text: 'ab' }]);
    assert.equal(ok.doc.blocks[6].level, 3);
    assert.equal(ok.doc.blocks[0].style, 'ordered');
  });
});

describe('Inline atoms have identity', () => {
  it('gives atoms unique ids and keeps attributes when markup echoes one by id', () => {
    const atom = ownInline('x-demo-term', { key: 'GPU' }, 'GPU', { id: 'at_g' });
    const doc = normalizeDocument(createDocument({ blocks: [paragraph([run('see '), atom], { id: 'p' }), paragraph([{ ...atom }], { id: 'q' })] }), { registry });
    assert.equal(doc.blocks[0].runs[1].id, 'at_g');
    assert.notEqual(doc.blocks[1].runs[0].id, 'at_g', 'a repeated atom id is replaced');
    const res = applyOps(doc, [{ op: 'replace', id: 'p', markup: '<p>now <x-demo-term id="at_g"/></p>' }], { registry });
    assert.deepEqual(errors(res.problems), []);
    assert.deepEqual(res.doc.blocks[0].runs[1], { id: 'at_g', inline: 'x-demo-term', version: 1, attributes: { key: 'GPU' }, fallback: 'GPU' });
  });
});

describe('Editor shorthand round-trips exactly', () => {
  const roundTrip = (runs, options) => {
    const short = inlinesToShorthand(runs);
    assert.deepEqual(shorthandToInlines(short, { existingAtoms: atomsIn(runs), ...options }), runs, `via ${JSON.stringify(short)}`);
    return short;
  };

  it('keeps literal delimiters literal', () => {
    assert.equal(roundTrip([run('2*3*4')]), '2*3*4');
    assert.equal(roundTrip([run('*not italic*')]), '\\*not italic\\*');
    roundTrip([run('a_b ~c~ ==d== ++e++ ^f^ `g` [h](i) $j$ \\k ⟦l⟧ {m}')]);
    roundTrip([run('{x}', { highlight: 'accent' })]);
  });

  it('leaves prose that uses the delimiters as it was typed', () => {
    for (const text of [
      'Tickets are $20 for adults and $10 for kids', '$20-$30', '花了$20，赚了$', '$PATH:$HOME', '$A/${B}/$_c',
      'A++和B++很好', 'C++ is C++', '++i和i++的区别', '++i or i++',
      '温度~20到~30', '~/a and ~/b', '10^2到10^3', '2^n-2^k', '2^8^2',
      '5*3*2', '长*宽*高', '2**3**4', '*.js,*.ts', 'src/**/*.ts和test/**/*.ts', '用*args和**kwargs',
      'a==b和c==d', '1+1==2和2+2==4', '__init__ and snake_case_name', '哈哈^_^', '(*) and (*)', '====',
      '\\\\server\\share', 'C:\\new\\(x)',
    ]) {
      assert.deepEqual(shorthandToInlines(text), [run(text)], text);
      assert.equal(roundTrip([run(text)]), text);
    }
  });

  it('still reads what plainly marks something, next to letters of either script', () => {
    const only = text => shorthandToInlines(text).filter(r => Object.keys(r).length > 1 || r.math);
    assert.deepEqual(only('这是**重点**内容'), [run('重点', { bold: true })]);
    assert.deepEqual(only('使用React**组件**开发'), [run('组件', { bold: true })]);
    assert.deepEqual(only('H~2~O and x^2^+y'), [run('2', { script: 'sub' }), run('2', { script: 'super' })]);
    assert.deepEqual(only('the 1^st^ of $n$th, ++here++'), [run('st', { script: 'super' }), inlineMath('n'), run('here', { underline: true })]);
    assert.deepEqual(only('price ==low==, ~~high~~'), [run('low', { highlight: 'accent' }), run('high', { strike: true })]);
  });

  it('braces mark what bare delimiters cannot, and are text anywhere else', () => {
    assert.equal(roundTrip([run('un'), run('believ', { bold: true }), run('able')]), 'un{**believ**}able');
    assert.equal(roundTrip([run('5'), run('3', { italic: true }), run('2')]), '5{*3*}2');
    assert.equal(roundTrip([run('10'), run('2', { script: 'super' }), run('3')]), '10{^2^}3');
    for (const text of ['{* c *}', '{x}', '{**open', 'a {} b']) assert.deepEqual(shorthandToInlines(text), [run(text)], text);
  });

  it('keeps atoms, highlight tones and stacked marks', () => {
    roundTrip([
      run('a '),
      ownInline('x-demo-term', { key: 'k' }, 'Te#rm⟧', { id: 'at_1' }),
      run(' w', { highlight: 'warning' }),
      run('s', { highlight: 'success', bold: true }),
      run('bi', { bold: true, italic: true }),
      run('b', { bold: true }),
      run('st', { strike: true, script: 'sub' }),
      run('code`tick', { code: true, bold: true }),
      run('lnk', { link: 'https://e.com/(x)', underline: true }),
      { break: true },
      inlineMath('x^2_{i}'),
    ]);
  });

  it('round-trips random mark combinations', () => {
    let seed = 7;
    const rand = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 0x100000000);
    const pick = arr => arr[Math.floor(rand() * arr.length)];
    const words = ['a', 'b c', '*', '中文', '2*3', '~', '=', '[x]', '$'];
    for (let n = 0; n < 300; n++) {
      const runs = [];
      for (let k = 0; k < 1 + Math.floor(rand() * 5); k++) {
        const marks = {};
        if (rand() < 0.3) marks.bold = true;
        if (rand() < 0.3) marks.italic = true;
        if (rand() < 0.2) marks.underline = true;
        if (rand() < 0.2) marks.strike = true;
        if (rand() < 0.15) marks.code = true;
        else {
          if (rand() < 0.15) marks.script = pick(['sub', 'super']);
          if (rand() < 0.2) marks.highlight = pick(['accent', 'warning', 'success', 'danger']);
        }
        if (rand() < 0.15) marks.link = 'https://x.y/z';
        runs.push(run(pick(words), Object.keys(marks).length ? marks : undefined));
      }
      const doc = normalizeDocument(createDocument({ blocks: [paragraph(runs, { id: 'p' })] }));
      roundTrip(doc.blocks[0].runs);
    }
  });
});

describe('Agent tools', () => {
  it('operationsSchema is a per-op oneOf', () => {
    const schema = exportAiSchema({ registry }).operationsSchema;
    assert.ok(Array.isArray(schema.items.oneOf));
    assert.ok(schema.items.oneOf.length >= 10);
  });
});
