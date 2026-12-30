import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  applyOps,
  callout,
  checkDocument,
  codeBlock,
  columns,
  createDocument,
  createRegistry,
  customBlock,
  defineBlock,
  details,
  defaultSegmenter,
  diffWords,
  fallbackSegmenter,
  diffDocuments,
  divider,
  dwellOf,
  exportAiSchema,
  extractOutline,
  fileBlock,
  heading,
  image,
  inlineMath,
  list,
  listBlocks,
  listItem,
  mathBlock,
  normalizeDocument,
  paragraph,
  markupToBlocks,
  plainText,
  playedRatio,
  quote,
  reduceObservations,
  run,
  table,
  documentToMarkup,
  video,
} from './schema/internal.ts';

import { toolsOver } from './testing/agent.mjs';
import { inlinesToShorthand, shorthandToInlines, toggleMarkAt } from './JinshuEditor/inlineMarkdown.ts';
import { internals } from './source/internal.ts';
import { agentAs, createJinshuSource, saveRequestOf, suggestionsOf } from './testing/source.mjs';

const quizBlock = defineBlock({
  type: 'x-demo-quiz',
  version: 2, upgrade: attributes => attributes,
  attributesSchema: {
    type: 'object',
    required: ['question', 'options', 'answerIndex'],
    properties: {
      question: { type: 'string', minLength: 1 },
      options: { type: 'array', items: { type: 'string' } },
      answerIndex: { type: 'integer', minimum: 0 },
    },
  },
  content: 'none',
  aiDescription: 'Single-choice comprehension quiz block.',
  fallbackText: attributes => `[Quiz] ${attributes.question}`,
});

const registry = createRegistry({ blocks: [quizBlock] });

describe('Jinshu Schema & Validation', () => {
  it('a custom block or inline with a slip is refused where it is defined, saying what it takes', () => {
    const block = { ...quizBlock };
    const { content: _content, type: _type, ...rest } = block;
    const inline = { ...rest, inline: 'x-school-due' };
    assert.equal(createRegistry({ blocks: [block], inlines: [inline] }).inlines.size, 1);
    for (const [make, says] of [
      [() => defineBlock({ ...block, type: 'quiz' }), /'x-<app>-<name>'.*it was "quiz"/],
      [() => createRegistry({ blocks: [{ ...block, type: 'x-School-quiz' }] }), /lowercase/],
      [() => createRegistry({ blocks: [block, block] }), /has "x-[a-z-]+" twice/],
      [() => createRegistry({ inlines: [inline, inline] }), /has "x-school-due" twice/],
      [() => defineBlock({ ...block, aiDescription: ' ' }), /`aiDescription`/],
      [() => defineBlock({ ...block, fallbackText: undefined }), /`fallbackText`/],
      [() => defineBlock({ ...block, content: undefined }), /`content`/],
      [() => defineBlock({ ...block, version: '1' }), /`version`/],
      [() => defineBlock({ ...block, attributesSchema: undefined }), /`attributesSchema`/],
    ]) assert.throws(make, says);
  });

  it('normalizes inline runs and CRLF, keeps what a heading does not show, and reports an unknown field', () => {
    const rawDoc = {
      version: 1,
      title: 'Norm Test',
      blocks: [
        {
          id: 'b_h1',
          type: 'heading',
          level: 2,
          runs: [
            { text: 'Hello ', bold: true, script: 'super' },
            { text: 'World', bold: true },
          ],
          futureCrop: { x: 10 },
        },
        {
          id: 'b_p1',
          type: 'paragraph',
          runs: [
            { text: 'foo', code: true, highlight: 'warning' },
            { text: '' },
            { text: 'bar', code: true },
          ],
        },
        {
          id: 'b_c1',
          type: 'code',
          language: 'ts',
          code: 'const a = 1;\r\nconst b = 2;\r',
        },
        { id: 'b_m1', type: 'math', latex: 'a\r\n+ b' },
      ],
    };

    const norm = normalizeDocument(rawDoc, { registry });
    assert.deepEqual(norm.blocks[0].runs, rawDoc.blocks[0].runs);
    assert.deepEqual(norm.blocks[1].runs, [{ text: 'foobar', code: true }]);
    assert.equal(norm.blocks[2].code, 'const a = 1;\nconst b = 2;\n');
    assert.equal(norm.blocks[3].latex, 'a\n+ b');

    const problems = checkDocument(norm, { registry });
    const errors = problems.filter(p => p.severity === 'error');
    assert.deepEqual(errors.map(p => [p.code, p.id]), [['UNKNOWN_FIELD', 'b_h1']]);
    assert.match(errors[0].message, /"futureCrop"/);
  });

  it('rejects duplicate ids, forbidden schemes, and path traversal', () => {
    const badDoc = createDocument({
      blocks: [
        paragraph([run('bad link', { link: 'javascript:alert(1)' })], { id: 'b_dup' }),
        image('../../etc/passwd', { id: 'b_dup' }),
      ],
    });
    const problems = checkDocument(badDoc, { registry });
    const errors = problems.filter(p => p.severity === 'error');
    assert.ok(errors.some(e => e.message.includes('Duplicate id')));
    assert.ok(errors.some(e => e.message.includes('javascript:')));
    assert.ok(errors.some(e => e.message.includes('escapes root')));
  });
});

describe('Jinshu Markup Round-Trip', () => {
  it('round-trips rich blocks, nested lists, dynamic code fences, and inline marks', () => {
    const doc = createDocument({
      title: 'Markup Demo',
      blocks: [
        heading(2, '核心概念', { id: 'b_h1' }),
        paragraph([
            run('关注 '),
            run('lx.fs.watch', { bold: true, code: true }),
            run(' 与 '),
            run('零拷贝流', { link: '#b_c1' }),
            run(' (a < b) '),
            inlineMath('E = mc^2'),
          ], { id: 'b_p1' }),
        callout('warning', [paragraph('不要在 View 中轮询。', { id: 'b_p2' })], {
          id: 'b_c1',
          title: [run('常见'), run('陷阱', { bold: true })],
        }),
        list(
          'bullet',
          [
            listItem('普通项', { id: 'b_li1' }),
            listItem('含代码块项', {
              id: 'b_li2',
              blocks: [codeBlock('const s = "```";\nif (a < b && c > d) return;', { language: 'ts', id: 'b_code1' })],
            }),
            listItem([], {
              id: 'b_li3',
              blocks: [image('./arch.png', { alt: '架构图', id: 'b_img1' })],
            }),
          ],
          { id: 'b_l1' },
        ),
        codeBlock('', { language: 'ts', id: 'b_empty_code' }),
        table(['字段', '说明'], [[[run('id', { code: true })], '稳定标识']], { id: 'b_t1' }),
        columns([[paragraph('左栏', { id: 'b_p4' })], [paragraph('右栏', { id: 'b_p5' })]], { id: 'b_cols1' }),
        mathBlock('\\int_0^\\infty e^{-x^2} dx', { id: 'b_m1' }),
        details('展开细节', [paragraph('详情内容', { id: 'b_p3' })], { id: 'b_d1' }),
        fileBlock('./slides.pdf', 'slides.pdf', { id: 'b_f1', mimeType: 'application/pdf' }),
        divider({ id: 'b_hr1' }),
      ],
    });

    const markup = documentToMarkup(doc, { registry });
    assert.ok(markup.includes('<code id="b_empty_code" language="ts"/>'));
    assert.ok(markup.includes('````')); // dynamic 4-backtick fence because code contains ```

    const parsed = markupToBlocks(markup, { registry });
    assert.equal(parsed.problems.filter(p => p.severity === 'error').length, 0);
    assert.equal(parsed.blocks.length, doc.blocks.length);
    assert.equal(parsed.blocks[3].items[1].runs[0].text, '含代码块项');
    assert.equal(parsed.blocks[3].items[2].runs.length, 0);
    assert.equal(parsed.blocks[3].items[2].blocks[0].type, 'image');
    assert.equal(parsed.blocks[4].code, '');

    assert.equal(extractOutline(doc).length, 1);
  });
});

describe('applyOps & Diff & Observations', () => {
  it('applies atomic ops, edit with single-match & lineRange, table-row/table-column, and rolls back on failure', () => {
    const doc = createDocument({
      blocks: [
        heading(1, 'Intro', { id: 'b_h1' }),
        paragraph('Hello streaming world', { id: 'b_p1' }),
        codeBlock('const x = 1;\nconst y = 1;\nconst z = 3;', { language: 'ts', id: 'b_c1' }),
        table(['Col A', 'Col B'], [['1', '2']], { id: 'b_t1' }),
      ],
    });

    // Ambiguous match without lineRange should fail atomically
    const failRes = applyOps(doc, [
      { op: 'edit', id: 'b_c1', field: 'code', find: '= 1', replace: '= 2' },
    ]);
    assert.equal(failRes.doc, doc);
    assert.equal(failRes.problems[0].code, 'AMBIGUOUS_MATCH');
    assert.ok(failRes.problems[0].current?.includes('L1:'));

    // With lineRange + inline edit + table-row + table-column
    const okRes = applyOps(doc, [
      { op: 'edit', id: 'b_p1', find: 'streaming', replace: '<b>streaming</b>' },
      { op: 'edit', id: 'b_c1', field: 'code', lineRange: [2, 2], find: '= 1', replace: '= 42' },
      { op: 'table-row', id: 'b_t1', action: 'insert', rowId: 'b_r3', cells: [{ runs: [{ text: '3' }] }, { runs: [{ text: '4' }] }] },
      { op: 'table-column', id: 'b_t1', action: 'insert', index: 2, header: [{ text: 'Col C' }] },
    ]);
    assert.equal(okRes.problems.filter(p => p.severity === 'error').length, 0);
    assert.equal(okRes.doc.blocks[1].runs[1].bold, true);
    assert.equal(okRes.doc.blocks[2].code, 'const x = 1;\nconst y = 42;\nconst z = 3;');
    assert.equal(okRes.doc.blocks[3].rows[0].cells.length, 3);
    assert.equal(okRes.doc.blocks[3].rows.length, 3);
    assert.equal(okRes.doc.blocks[3].rows[2].id, 'b_r3');

    // Diff
    const diff = diffDocuments(doc, okRes.doc);
    assert.equal(diff.stats.modified, 3);
    assert.equal(diff.stats.unchanged, 1);
  });

  it('reduces objective observations idempotently and respects media src change', () => {
    const events = [
      { seq: 1, sessionId: 's1', kind: 'dwell', blockId: 'b_p1', dwellMs: 3000, seenRatio: 0.8, idleMs: 0 },
      { seq: 2, sessionId: 's1', kind: 'played', blockId: 'b_v1', src: './v1.mp4', range: [0, 30000], durationMs: 100000, rate: 1 },
      { seq: 3, sessionId: 's1', kind: 'played', blockId: 'b_v1', src: './v1.mp4', range: [20000, 60000], durationMs: 100000, rate: 1 },
    ];
    const p1 = reduceObservations(undefined, events);
    // Replay same events -> idempotent
    const p2 = reduceObservations(p1, events);
    assert.equal(dwellOf(p2, 'b_p1'), 3000);
    assert.equal(playedRatio(p2, 'b_v1', './v1.mp4'), 0.6);
    // Different src does not inherit old playback progress
    assert.equal(playedRatio(p2, 'b_v1', './v2.mp4'), 0);
  });
});

describe('JinshuSource & JinshuTools & Streaming', () => {
  it('supports focus downgrade to suggest, review accept, undo, and tools', async () => {
    const initial = createDocument({
      title: 'Lesson 1',
      blocks: [
        heading(1, 'Lesson 1', { id: 'b_h1' }),
        paragraph('Original intro text.', { id: 'b_p1' }),
        paragraph('Second paragraph.', { id: 'b_p2' }),
      ],
    });
    const source = createJinshuSource({ key: 'lesson-1', defaultDoc: initial, registry, agentSave: 'confirm', save: async () => ({ status: 'saved', version: 'v2' }) });
    const tools = toolsOver({ 'lesson-1': source });
    const agent = { kind: 'agent', id: 'assistant', label: 'Codex' };

    // 1. Agent reads doc
    const read1 = (await tools.call('jinshu_read', { key: 'lesson-1' })).data;
    assert.ok(read1.markup.includes('jinshu-document-data'));

    // 2. The person focuses b_p1 -> Agent direct edit on b_p1 downgrades to suggest
    internals(source).setFocus(['b_p1']);
    const editRes = await tools.call(
      'jinshu_edit',
      {
        key: 'lesson-1',
        mode: 'direct',
        note: 'Polish opening',
        ops: [{ op: 'edit', id: 'b_p1', find: 'Original', replace: 'Updated' }],
      },
    );
    assert.equal(editRes.status, 'pending-review');
    assert.equal(editRes.data.downgraded, 'focus');
    editRes.suggestionId = editRes.data.suggestionId;
    assert.equal(suggestionsOf(source).length, 1);
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Original intro text.');

    // 3. The person accepts suggestion -> updates doc & records review
    source.answerSuggestion(editRes.suggestionId, 'accept');
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Updated intro text.');
    const read2 = (await tools.call('jinshu_read', { key: 'lesson-1', since: read1.revision })).data;
    assert.equal(read2.reviews.length, 1);
    assert.equal(read2.reviews[0].outcome, 'accepted');

    // 4. Agent save requires confirmation under agentSave: 'confirm'
    const saveReq = await tools.call('jinshu_save', { key: 'lesson-1', summary: 'Save polished intro' });
    assert.equal(saveReq.status, 'pending-review');
    assert.equal(saveRequestOf(source)?.summary, 'Save polished intro');

    // 5. Stream API
    const writer = agentAs(source, agent);
    writer.read();
    const stream = writer.stream({ at: { end: 'doc' }, mode: 'direct' });
    stream.push('<p id="b_stream1">Streamed ');
    stream.push('paragraph.</p>');
    const fin = stream.finish();
    assert.equal(fin.problems.length, 0);
    assert.equal(source.getState().doc.blocks.length, 4);

    // 6. exportAiSchema includes custom block
    const schema = exportAiSchema({ registry });
    const lineOf = (guide, tag) => guide.split('\n').find(line => line.trim().startsWith(`<${tag} `));
    const closed = exportAiSchema({ filePolicy: { inline: 'never' }, registry }).markupGuide;
    assert.equal(lineOf(closed, 'image'), lineOf(schema.markupGuide, 'image'));
    assert.deepEqual([lineOf(schema.markupGuide, 'file'), lineOf(closed, 'file')].map(line => [/display=/.test(line), /sizeBytes/.test(line)]), [[true, true], [false, true]]);
    // A model that reads an id as asked for makes them up, and repeats them.
    assert.deepEqual(schema.markupGuide.match(/<[^>[]* id\b[^>]*>/g), null);
    assert.equal(schema.customBlocks.length, 1);
    assert.equal(schema.customBlocks[0].type, 'x-demo-quiz');
  });

  it('round-trips inline shorthand without losing bold/italic/code/highlight/link/math', () => {
    const runs = [
      run('Use '),
      run('GPU Channel', { bold: true }),
      run(' with '),
      run('syncDoc', { code: true }),
      run(' and '),
      run('docs', { link: 'https://example.com' }),
      run(' '),
      inlineMath('E=mc^2'),
    ];
    const short = inlinesToShorthand(runs);
    assert.equal(short, 'Use **GPU Channel** with `syncDoc` and [docs](https://example.com) $E=mc^2$');
    const back = shorthandToInlines(short);
    assert.deepEqual(back, runs);
    assert.equal(toggleMarkAt('hello', { start: 0, end: 5 }, '**', 'x').text, '**hello**');
    assert.equal(toggleMarkAt('**hello**', { start: 2, end: 7 }, '**', 'x').text, 'hello');
  });
});

describe('word diff segmenting', () => {
  /** Runs `fn` with `Intl.Segmenter` replaced by `value`. */
  const withSegmenter = (value, fn) => {
    const saved = Object.getOwnPropertyDescriptor(Intl, 'Segmenter');
    Object.defineProperty(Intl, 'Segmenter', { value, writable: true, configurable: true });
    try {
      fn();
    } finally {
      if (saved) Object.defineProperty(Intl, 'Segmenter', saved);
      else delete Intl.Segmenter;
    }
  };

  it('splits words with Intl.Segmenter: Chinese and Japanese into dictionary words', () => {
    assert.equal(typeof Intl.Segmenter, 'function');
    assert.deepEqual(defaultSegmenter('abc中文 café, мир'), ['abc', '中文', ' ', 'café', ',', ' ', 'мир']);
    assert.deepEqual(defaultSegmenter('我们今天去北京'), ['我们', '今天', '去', '北京']);
    assert.deepEqual(defaultSegmenter('東京は日本の首都です'), ['東京', 'は', '日本', 'の', '首都', 'です']);
    assert.deepEqual(defaultSegmenter(''), []);
    assert.deepEqual(diffWords('我们今天去北京', '我们明天去北京'), [
      { kind: 'equal', text: '我们' },
      { kind: 'delete', text: '今天' },
      { kind: 'insert', text: '明天' },
      { kind: 'equal', text: '去北京' },
    ]);
  });

  it('without Intl.Segmenter, Han and kana split alone and letters run in any script', () => {
    withSegmenter(undefined, () => {
      assert.deepEqual(defaultSegmenter('abc中文 café, мир'), ['abc', '中', '文', ' ', 'café', ',', ' ', 'мир']);
      assert.deepEqual(defaultSegmenter('こんにちは'), ['こ', 'ん', 'に', 'ち', 'は']);
      assert.deepEqual(diffWords('我们今天去北京', '我们明天去北京'), [
        { kind: 'equal', text: '我们' },
        { kind: 'delete', text: '今' },
        { kind: 'insert', text: '明' },
        { kind: 'equal', text: '天去北京' },
      ]);
    });
    assert.deepEqual(fallbackSegmenter('abc中文'), ['abc', '中', '文']);
  });

  it('falls back when Intl.Segmenter will not construct, and follows a replaced one', () => {
    withSegmenter(function Broken() { throw new RangeError('no data'); }, () => {
      assert.deepEqual(defaultSegmenter('中文 ok'), ['中', '文', ' ', 'ok']);
    });
    assert.deepEqual(defaultSegmenter('中文 ok'), ['中文', ' ', 'ok']);
  });
});
