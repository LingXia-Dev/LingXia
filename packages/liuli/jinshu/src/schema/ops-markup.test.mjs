import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  applyOps,
  columns,
  createDocument,
  createRegistry,
  defineBlock,
  paragraph,
  markupToBlocks,
  plainText,
  table,
} from './index';

const label = defineBlock({
  type: 'x-acme-label',
  version: 1,
  attributesSchema: { type: 'object' },
  content: 'inline',
  aiDescription: 'A label.',
  fallbackText: () => '',
});
const panel = defineBlock({
  type: 'x-acme-panel',
  version: 1,
  attributesSchema: { type: 'object' },
  content: { blocks: 'block+' },
  aiDescription: 'A panel.',
  fallbackText: () => '',
});
const registry = createRegistry({ blocks: [label, panel] });
const ok = res => assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);

describe('ops reach into custom blocks', () => {
  it('edits the inline content of a custom block', () => {
    const doc = createDocument({ blocks: [{ id: 'x', type: 'x-acme-label', version: 1, attributes: {}, fallback: '', runs: [{ text: 'Old name' }] }] });
    const res = applyOps(doc, [{ op: 'edit', id: 'x', find: 'Old', replace: 'New' }], { registry });
    ok(res);
    assert.equal(plainText(res.doc.blocks[0].runs), 'New name');
  });

  it('inserts into a column inside a custom block', () => {
    const cols = columns([{ id: 'c1', blocks: [paragraph('Left.', { id: 'l' })] }, { id: 'c2', blocks: [paragraph('Right.', { id: 'r' })] }], { id: 'cols' });
    const doc = createDocument({
      blocks: [{ id: 'x', type: 'x-acme-panel', version: 1, attributes: {}, fallback: '', blocks: [cols] }],
    });
    const res = applyOps(doc, [{ op: 'insert', at: { end: 'c2' }, blocks: [paragraph('More.', { id: 'm' })] }], { registry });
    ok(res);
    assert.deepEqual(res.doc.blocks[0].blocks[0].columns[1].blocks.map(b => b.id), ['r', 'm']);
  });

  it('a new column with an alignment or width gives a table without them one per column', () => {
    const doc = createDocument({ blocks: [table(['A', 'B'], [['1', '2']], { id: 't' })] });
    const res = applyOps(doc, [{ op: 'table-column', id: 't', action: 'insert', index: 1, align: 'end', width: 2 }], { registry });
    ok(res);
    assert.deepEqual(res.doc.blocks[0].align, ['start', 'end', 'start']);
    assert.deepEqual(res.doc.blocks[0].widths, [1, 2, 1]);
  });
});

describe('block code in markup', () => {
  it('what a model writes out of habit with HTML and Markdown keeps its words, where they belong', () => {
    // A block as [type, its own text, its items, columns or blocks].
    const shape = b => [b.type, b.code ?? b.latex ?? plainText(b.runs ?? b.summary ?? b.title ?? b.caption ?? []), ...(b.items ?? []).map(i => [plainText(i.runs), ...(i.blocks ?? []).map(shape)]), ...(b.blocks ?? b.transcript ?? []).map(shape)];
    for (const [markup, ...blocks] of [
      ['<list><li>One\n<list><li>Two</li></list></li></list>', ['list', '', ['One', ['list', '', ['Two']]]]],
      ['<list><li>One <b>bold</b><quote><p>Q</p></quote>after</li></list>', ['list', '', ['One bold', ['quote', '', ['paragraph', 'Q']], ['paragraph', 'after']]]],
      ['<callout><title>T</title>Mind <b>this</b>.</callout>', ['callout', 'T', ['paragraph', 'Mind this.']]],
      ['<details><summary>S</summary>One<p>Two</p></details>', ['details', 'S', ['paragraph', 'One'], ['paragraph', 'Two']]],
      ['<quote>\n  Said.\n</quote>', ['quote', '', ['paragraph', 'Said.']]],
      ['<quote><math>x</math></quote>', ['quote', '', ['math', 'x']]],
      ['<image src="https://a.b/c.png">What it shows</image>', ['image', 'What it shows']],
      ['<audio src="https://a.b/c.mp3">Hello there.</audio>', ['audio', '', ['paragraph', 'Hello there.']]],
      ['<p>One<br>two<br></br>three</p>', ['paragraph', 'One\ntwo\nthree']],
      ['<p>if a < b & c <= d, a<1</p>', ['paragraph', 'if a < b & c <= d, a<1']],
      ['<p>it&#39;s &apos;so&apos;&#x2014;&nbsp;1 &amp;lt; 2</p>', ['paragraph', "it's 'so'\u2014\u00a01 &lt; 2"]],
      ['<code>\n```js\nlet a;\n```\n</code>', ['code', 'let a;']],
    ]) {
      const read = markupToBlocks(markup);
      assert.deepEqual([read.blocks.map(shape), read.problems], [blocks, []], markup);
    }
    // Words that have no place are never dropped in silence.
    for (const markup of ['<columns><p>One</p></columns>', '<columns>One</columns>', '<list>One</list>', '<table>One</table>', '<table><p>One</p></table>']) {
      assert.deepEqual(markupToBlocks(markup).problems.map(p => p.severity), ['error'], markup);
    }
  });

  it('an indented fence is a fence: its markers and indent are not part of the code', () => {
    const parsed = markupToBlocks('<quote>\n  <code language="js">\n    ```\n    let a = 1;\n      nested();\n    ```\n  </code>\n</quote>');
    const code = parsed.blocks[0].blocks[0];
    assert.equal(code.type, 'code');
    assert.equal(code.code, 'let a = 1;\n  nested();');
  });
});

describe('a batch in a long document', () => {
  /** `count` paragraphs with a list after every tenth, as one application leaves them. */
  const long = count => {
    const blocks = [];
    for (let i = 0; i < count; i++) {
      blocks.push({ ...paragraph(`Text ${i}`), id: `p${i}` });
      if (i % 10 === 9) blocks.push({ id: `l${i}`, type: 'list', style: 'bullet', items: [{ id: `i${i}`, runs: [{ text: `Item ${i}` }] }] });
    }
    return applyOps(createDocument({ blocks }), [{ op: 'set-meta', title: 'Long' }]).doc;
  };
  /** Runs `ops` and counts how often the id of a top-level block is read on the way. */
  const reads = (doc, ops) => {
    let count = 0;
    doc.blocks.forEach(block => {
      const { id } = block;
      Object.defineProperty(block, 'id', { enumerable: true, configurable: true, get: () => (count++, id) });
    });
    const res = applyOps(doc, ops);
    assert.deepEqual(res.problems, []);
    return count;
  };
  const batches = {
    'text in every block': (ids, i) => ({ op: 'text', target: { blockId: ids[i] }, from: 0, to: 0, insert: [{ text: 'x' }] }),
    'a new block after each': (ids, i) => ({ op: 'insert', at: { after: ids[i] }, blocks: [{ ...paragraph('New'), id: `n${i}` }] }),
    'every block deleted': (ids, i) => ({ op: 'delete', id: ids[i] }),
    'blocks replaced from the end': (ids, i) => ({ op: 'replace', id: ids[ids.length - 1 - i], blocks: [paragraph('New')] }),
    'text in list items': (_, i) => ({ op: 'text', target: { blockId: `i${i * 10 + 9}` }, from: 0, to: 0, insert: [{ text: 'x' }] }),
  };
  for (const [name, make] of Object.entries(batches)) {
    it(`does not look through the document for each op: ${name}`, () => {
      const cost = size => {
        const doc = long(size);
        const ids = doc.blocks.filter(b => b.type === 'paragraph').map(b => b.id);
        const ops = count => Array.from({ length: count }, (_, i) => make(ids, i));
        return (reads(long(size), ops(110)) - reads(long(size), ops(10))) / 100;
      };
      // What one more op reads is the same in a document three times as long.
      const [short, tall] = [cost(1200), cost(3600)];
      assert.ok(tall < 12 && tall <= short + 2, `${short.toFixed(1)} reads per op at 1,200 paragraphs, ${tall.toFixed(1)} at 3,600`);
    });
  }

  const frozen = value => {
    if (typeof value === 'object' && value !== null) Object.values(Object.freeze(value)).forEach(frozen);
    return value;
  };

  it('comes out as its ops one after another do, and leaves the document it was given as it was', () => {
    let seed = 7;
    const pick = n => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) % n;
    for (let round = 0; round < 40; round++) {
      const doc = frozen(long(30));
      let made = 0;
      let one = doc;
      const ops = [];
      while (ops.length < 25) {
        const ids = one.blocks.flatMap(b => [b.id, ...(b.type === 'list' ? b.items.map(item => item.id) : []), ...(b.blocks ?? []).map(child => child.id)]);
        const id = ids[pick(ids.length)];
        const other = ids[pick(ids.length)];
        const fresh = () => ({ ...paragraph(`New ${made}`), id: `n${round}-${made++}` });
        const op = [
          () => ({ op: 'insert', at: { after: id }, blocks: [fresh(), fresh()] }),
          () => ({ op: 'insert', at: { start: 'doc' }, blocks: [fresh()] }),
          () => ({ op: 'delete', id }),
          () => ({ op: 'move', id, to: { before: other } }),
          () => ({ op: 'replace', id, blocks: [fresh(), fresh()] }),
          () => ({ op: 'text', target: { blockId: id }, from: 0, to: 1, insert: [{ text: 'z' }] }),
          () => ({ op: 'split', id, at: 1, newId: fresh().id }),
          () => ({ op: 'merge', id }),
          () => ({ op: 'set-type', id, type: 'quote', childId: fresh().id }),
          () => ({ op: 'insert', at: { end: id }, blocks: [fresh()] }),
        ][pick(10)]();
        const next = applyOps(one, [op]);
        if (next.problems.some(p => p.severity === 'error')) continue;
        one = next.doc;
        ops.push(next.ops[0]);
      }
      const res = applyOps(doc, ops);
      assert.deepEqual(res.problems.filter(p => p.severity === 'error'), [], `round ${round}`);
      assert.deepEqual(res.doc, one, `round ${round}`);
    }
    // Moved into another block, a list is still the given document's own until it is changed there.
    const items = ['a', 'b'].map(id => ({ id, runs: [{ text: id }] }));
    const given = frozen(createDocument({ blocks: [{ id: 'l', type: 'list', style: 'bullet', items }, { id: 'q', type: 'quote', blocks: [{ ...paragraph('Quoted'), id: 'q1' }] }] }));
    const moved = applyOps(given, [{ op: 'move', id: 'l', to: { end: 'q' } }, { op: 'delete', id: 'a' }]);
    assert.deepEqual([moved.problems, moved.doc.blocks[0].blocks[1].items], [[], [items[1]]]);
  });
});

it('applyOps: blocks that are no blocks, or an op with a field of another type, are told in plain words', () => {
  const doc = createDocument({ blocks: [paragraph('a', { id: 'a' })] });
  const says = op => applyOps(doc, [op]).problems[0].message;
  assert.match(says({ op: 'insert', at: { end: 'doc' }, blocks: ['<p>New</p>'] }), /^blocks\[0\] is not a block.*`markup`/);
  assert.match(says({ op: 'insert', at: { end: 'doc' }, blocks: [{ type: 'quote', blocks: ['x'] }] }), /^The "insert" op could not be read/);
});
