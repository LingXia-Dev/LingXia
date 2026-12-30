import { test } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps, codeBlock, columns, createDocument, createRegistry, defineBlock, heading, mathBlock, paragraph, plainText, quote, spaceCjkOps, table } from './index.ts';
import { isShown, textFields } from './textFields.ts';

const spaced = (doc, options) => {
  const ops = spaceCjkOps(doc, options);
  return { count: ops.length, doc: ops.length ? applyOps(doc, ops).doc : doc };
};
const texts = doc => doc.blocks.map(b => plainText(b.runs ?? []));

test('spaceCjkOps: a space between CJK and Latin text either way, one op per place, nested fields included', () => {
  const doc = createDocument({
    blocks: [
      paragraph('中文English混排123数字', { id: 'p' }),
      heading(2, '第2章', { id: 'h' }),
      table(['名称Name'], [['值1']], { id: 't' }),
      columns([{ id: 'c1', blocks: [paragraph('用React', { id: 'cp' })] }, { id: 'c2', blocks: [paragraph('Hangul한국어', { id: 'cq' })] }], { id: 'cols' }),
    ],
  });
  const { count, doc: out } = spaced(doc);
  assert.equal(count, 10);
  assert.deepEqual(texts(out).slice(0, 2), ['中文 English 混排 123 数字', '第 2 章']);
  assert.deepEqual(out.blocks[2].rows.map(row => plainText(row.cells[0].runs)), ['名称 Name', '值 1']);
  assert.deepEqual(out.blocks[3].columns.map(c => plainText(c.blocks[0].runs)), ['用 React', 'Hangul 한국어']);
});

test('spaceCjkOps: already spaced text, and a document in English only, give no ops', () => {
  assert.deepEqual(spaceCjkOps(createDocument({ blocks: [paragraph('中文 English 混排', { id: 'p' })] })), []);
  assert.deepEqual(spaceCjkOps(createDocument({ blocks: [paragraph('Plain English, 3 words.', { id: 'p' })] })), []);
});

test('spaceCjkOps: inline code, math and link targets are left alone; a space takes only the marks both sides share', () => {
  const doc = createDocument({
    blocks: [
      { ...paragraph('', { id: 'p' }), runs: [{ text: '中文' }, { text: 'bold', bold: true }, { text: '和', bold: true }, { text: 'code', code: true }, { text: '算' }, { math: 'x^2' }, { text: '看', link: 'https://a.b/中c' }, { text: 'x', link: 'https://a.b/中c' }] },
    ],
  });
  const { count, doc: out } = spaced(doc);
  assert.equal(count, 3);
  assert.deepEqual(out.blocks[0].runs, [
    { text: '中文 ' }, { text: 'bold 和', bold: true }, { text: 'code', code: true }, { text: '算' }, { math: 'x^2' }, { text: '看 x', link: 'https://a.b/中c' },
  ]);
});

test('spaceCjkOps: blockIds keeps to the named blocks', () => {
  const doc = createDocument({ blocks: [paragraph('中文abc', { id: 'a' }), paragraph('其他text', { id: 'b' })] });
  const { count, doc: out } = spaced(doc, { blockIds: ['b'] });
  assert.equal(count, 1);
  assert.deepEqual(texts(out), ['中文abc', '其他 text']);
});

test('spaceCjkOps: the words of a custom block get spaces only where its registry reads it, and what follows it always does', () => {
  const holder = defineBlock({ type: 'x-t-holder', version: 1, aiDescription: 'Holds blocks.', attributesSchema: { type: 'object' }, content: { blocks: 'paragraph+' }, fallbackText: () => 'holder' });
  const inner = [paragraph('内层text', { id: 'in' })];
  const doc = createDocument({ blocks: [quote([{ id: 'x', type: 'x-t-holder', attributes: {}, version: 1, fallback: 'holder', blocks: inner }, paragraph('之后text', { id: 'after' })], { id: 'q' })] });
  const places = registry => spaceCjkOps(doc, { registry }).map(op => op.target.blockId);
  assert.deepEqual([places(undefined), places(createRegistry()), places(createRegistry({ blocks: [holder] }))], [['after'], ['after'], ['in', 'after']]);
});

test('textFields: code and math in a custom block say which block they stand in; those after it do not', () => {
  const block = { id: 'x', type: 'x-t-holder', attributes: {}, version: 1, fallback: '', blocks: [codeBlock('a = 1', { id: 'c1' }), mathBlock('x^2', { id: 'm1' })] };
  const fields = textFields(quote([block, codeBlock('b = 2', { id: 'c2' }), mathBlock('y', { id: 'm2' })], { id: 'q' }));
  assert.deepEqual(fields.map(field => [field.target.blockId, isShown(field, ['x']), isShown(field, [])]), [['c1', false, true], ['m1', false, true], ['c2', true, true], ['m2', true, true]]);
});
