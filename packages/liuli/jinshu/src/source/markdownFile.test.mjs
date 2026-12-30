/**
 * A Markdown file while a person works on it: what is saved reads back as what the editor shows, and going back to
 * a state gives back its bytes, with the link definitions as they were last written.
 */
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { applyOps, markdownToDocument, normalizeDocument } from '../schema/index.ts';
import { trimLineEdges } from '../schema/inlineMarkdown.ts';
import { writeMarkdown } from '../schema/markdown.ts';
import { wait } from '../testing/clock.mjs';
import { createJinshuSources } from './index.ts';
import { applyBatch, asideOf, conflictOf, createJinshuSource, fakeChannel, loadFirst, restoredOf, serveOn, settleConflict } from '../testing/source.mjs';

const PERSON = { kind: 'person', id: 'local' };

/** One document over a Markdown file, and an editor that shows it as source. */
function opened(text, more = {}) {
  const store = { text, version: 0 };
  let batches = 0;
  const source = createJinshuSource({
    key: 'note',
    format: 'markdown',
    defaultText: text,
    defaultVersion: '0',
    load: async () => ({ text: store.text, version: String(store.version) }),
    save: async ({ text: next }) => {
      store.text = next;
      return { status: 'saved', version: String(++store.version) };
    },
    ...more,
  });
  const blocks = () => source.getState().doc.blocks;
  /** A window that shows the document as Markdown source. */
  const markdownMode = () => {
    const page = fakeChannel();
    serveOn(source, { role: 'editor', doc: 'note' }, page);
    const hear = page.emit;
    const said = () => page.sent.findLast(({ t }) => t === 'source');
    hear({ t: 'source', action: 'open' });
    const { session, sections: [first] } = said();
    let ask = 0;
    return {
      hear,
      said,
      type: text => hear({ t: 'source', action: 'write', session, sections: [{ ...first, text, glue: '' }], order: [first.id] }),
      apply: () => (hear({ t: 'source', action: 'apply', ask: ++ask }), said()),
      close: () => hear({ t: 'source', action: 'close' }),
    };
  };
  const edit = (...ops) => applyBatch(source, { batchId: `b${++batches}`, origin: PERSON, base: source.getState().revision, ops });
  /** The file after a save. */
  const save = async () => {
    const { status, error } = await source.save();
    assert.equal(status, 'saved', error);
    return store.text;
  };
  return { source, store, blocks, markdownMode, edit, save };
}

const randomOf = seed => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

/** A document as a file can say it: without ids, empty paragraphs and spaces at the ends of lines. */
function said(doc) {
  const plain = block => {
    const { id: _id, ...own } = block;
    if (own.runs) own.runs = trimLineEdges(own.runs);
    if (own.blocks) own.blocks = own.blocks.map(plain).filter(({ type, runs }) => type !== 'paragraph' || runs.length > 0);
    if (own.items) own.items = own.items.map(plain);
    // An item without text has that of its first paragraph.
    if (own.runs?.length === 0 && own.blocks?.[0]?.type === 'paragraph') own.runs = own.blocks.shift().runs;
    if (own.runs && own.blocks?.length === 0) delete own.blocks;
    if (own.rows) own.rows = own.rows.map(plain);
    if (own.cells) own.cells = own.cells.map(plain);
    if (own.alt === '') delete own.alt;
    return own;
  };
  const { blocks } = plain(normalizeDocument(doc));
  return { front: doc.meta?.frontMatter, blocks };
}

const HTML = ['<div>\nfoo **bar** &amp; <b>x</b>\n</div>', 'Text <kbd>K</kbd><br>\n<i>on</i>', '<p align="center">\n  <a href="u">*x*</a>\n</p>', '<!-- note\n[a](u) -->', '<b>bold</b>'];
const PARTS = [
  ...HTML, ...HTML,
  '**red** [a](https://e.org "title") $x$ blue', '中文__甲__ *乙*', 'https://e.org/a?x=3&y=4', '- a\n- [b](https://e.org)\n  - sub', '- [ ] a\n- [x] b', '> x\n>\n> - top\n>   - sub\n> - <u>end</u>', '> [!NOTE]\n> start\n>\n> end',
  '1. cat\n2. dog', 'a &amp; caf&#233; \\*c\\*', '_it_ __bold__', 'cat cat cat', 'hello\nworld', '## head ##', 'intro\n---', '##### Five', '[a][r] [r]', '[r]: https://e.org "name"', 'one  \ntwo', '[like]: no definition here',
  '| A | B |\n| --- | :-: |\n| val | [foo](https://e.org "cell") | over |', '```js title="x"\nf(a)\n```', '~~~\ntext\n~~~', '```math\nx\n```', '![pic](hi.png "photo")', '***', '$$\nx\n$$', '- <div>\n  in\n  </div>\n- b',
];
const TYPED = ['z', 'and', '今天', ' ', 'x', '\\', '[z]', '|', '**', '*z*', '<u>', '<div>', '## ', '<', '&amp;', '$', '[r]', '---', '3. ', '#', 'https://e.org', '!', '_', '![](/a.jpg)', '```'];
const MARKS = [{ bold: true }, { italic: true }, { strike: true }, { link: 'https://x.net' }, { code: true }];

/** An edit a person can make somewhere in `doc`. */
function anEdit(doc, random, name) {
  const pick = list => list[Math.floor(random() * list.length)];
  const upTo = n => Math.floor(random() * (n + 1));
  const ops = [];
  const text = (target, runs, block) => {
    const length = runs.reduce((sum, run) => sum + (run.text?.length ?? 1), 0);
    const from = upTo(length);
    const to = from + upTo(length - from);
    ops.push({ op: 'text', target, from, to, insert: [{ text: pick(TYPED) }] }, { op: 'text', target, from, to: from, insert: [{ text: pick(TYPED) }] });
    if (to > from) ops.push({ op: 'text', target, from, to, insert: [] }, { op: 'mark', target, from, to, add: pick(MARKS) });
    if (block?.type === 'paragraph') ops.push({ op: 'text', target, from, to: from, insert: [{ break: true }, { text: pick(TYPED) }] });
  };
  const visit = block => {
    if (block.runs) text({ blockId: block.id }, block.runs, block);
    block.items?.forEach(visit);
    block.blocks?.forEach(visit);
    block.rows?.forEach(row => row.cells.forEach((cell, x) => text({ blockId: block.id, field: { cell: [row.id, x] } }, cell.runs)));
  };
  doc.blocks.forEach((block, i) => {
    visit(block);
    if (block.type === 'paragraph' || block.type === 'heading') {
      ops.push({ op: 'split', id: block.id, at: upTo(block.runs.reduce((sum, run) => sum + (run.text?.length ?? 1), 0)), newId: `${name}n` }, { op: 'set-type', id: block.id, type: pick(['heading', 'code', 'quote', 'paragraph', 'list']), level: 2, childId: `${name}c` });
      if (doc.blocks[i - 1]?.runs) ops.push({ op: 'merge', id: block.id });
    }
    if (block.type === 'code') ops.push({ op: 'update', id: block.id, attributes: { language: pick(['ts', 'math', 'text']) } });
    if (block.type === 'image') ops.push({ op: 'update', id: block.id, attributes: { alt: pick(TYPED) } });
    if (block.rows) ops.push({ op: 'table-column', id: block.id, action: 'insert', index: upTo(2) }, { op: 'table-column', id: block.id, action: 'move', index: 1, toIndex: 0 });
    if (doc.blocks.length > 1) ops.push({ op: 'move', id: block.id, to: { [pick(['start', 'end'])]: 'doc' } }, { op: 'delete', id: block.id });
  });
  ops.push({ op: 'insert', at: { end: 'doc' }, blocks: [{ id: `${name}i`, type: 'paragraph', runs: [{ text: `<div>${pick(TYPED)}` }] }] });
  return pick(ops);
}

/** Reopens a note by its key, as after the app was closed, over one device and one file. */
function shelf(text, more = {}) {
  const device = new Map();
  const storage = {
    get: async key => structuredClone(device.get(key)),
    set: async (key, value) => void device.set(key, structuredClone(value)),
    delete: async key => void device.delete(key),
  };
  const store = { text, version: 0 };
  const config = {
    storage,
    format: 'markdown',
    load: async () => ({ text: store.text, version: String(store.version) }),
    save: async ({ text: next }) => {
      store.text = next;
      return { status: 'saved', version: String(++store.version) };
    },
    ...more,
  };
  return {
    store,
    storage,
    device,
    open: async () => {
      const source = await createJinshuSources(() => config).open('note');
      await wait(0);
      return source;
    },
  };
}

const LINKED = 'Hello\n\n[doc]: https://e.org/old\n';
const define = (editor, text) => {
  editor.type(text);
  editor.apply();
};
const typed = (block, text, from = 0, to = from) => ({ op: 'text', target: { blockId: block.id }, from, to, insert: text ? [{ text }] : [] });
const marked = (block, from, to, add) => ({ op: 'mark', target: { blockId: block.id }, from, to, add });
const batch = (source, id, ...ops) => applyBatch(source, { batchId: id, origin: PERSON, base: source.getState().revision, ops });
const words = source => source.getState().doc.blocks.map(({ runs }) => runs?.map(run => run.text ?? '\n').join('') ?? '');

describe('an edit writes what it changed, and its undo gives the file back', () => {
  const GUIDE = '[guide](https://e.org "By Ann")';
  const FENCE = '```';
  const REFS = '\n[one]: https://e.org\n[two]: https://e.org\n';
  const EQUAL = `[cat][one] [cat][two]\n${REFS}`;
  const table = (...rows) => `| A | B |\n| --- | --- |\n${rows.join('\n')}\n${REFS}`;
  /** Two that a reader cannot tell apart, and the file can. */
  const LOOKALIKES = [
    ['the first of two equal links', EQUAL, b => typed(b, '', 0, 4), EQUAL.replace('[cat][one] ', '')],
    ['the last of two equal links', EQUAL, b => typed(b, '', 3, 7), EQUAL.replace(' [cat][two]', '')],
    ['words typed after the last of two equal links, and the first deleted', EQUAL, b => [typed(b, ' here', 7), typed(b, '', 0, 4)], EQUAL.replace('[cat][one] [cat][two]', '[cat][two] here')],
    ['the first of two equal links in a cell', `| A | B |\n| --- | --- |\n| x | [cat][one] [cat][two] |${EQUAL.slice(EQUAL.indexOf('\n'))}`, b => ({ ...typed(b, '', 0, 4), target: { blockId: b.id, field: { cell: [b.rows[1].id, 1] } } }), `| A | B |\n| --- | --- |\n| x | [cat][two] |${EQUAL.slice(EQUAL.indexOf('\n'))}`],
    ['the first of two equal links, and words typed after the other', EQUAL, b => [typed(b, '', 0, 4), typed(b, ' here', 3)], EQUAL.replace('[cat][one] [cat][two]', '[cat][two] here')],
    ['the first of two equal links, the other made bold', EQUAL, b => [typed(b, '', 0, 4), marked(b, 0, 3, { bold: true })], EQUAL.replace('[cat][one] [cat][two]', '[**cat**][two]')],
    ['the first of two equal rows', table('| [cat][one] | x |', '| [cat][two] | x |'), b => ({ op: 'table-row', action: 'delete', id: b.id, rowId: b.rows[1].id }), table('| [cat][two] | x |')],
    ['the first of two equal columns', `| A | A |\n| --- | --- |\n| [cat][one] | [cat][two] |\n${REFS}`, b => ({ op: 'table-column', action: 'delete', id: b.id, index: 0 }), `| A |\n| --- |\n| [cat][two] |\n${REFS}`],
    ['the first of two equal items', `- [cat][one]\n- [cat][two]\n${REFS}`, b => ({ op: 'delete', id: b.items[0].id }), `- [cat][two]\n${REFS}`],
    ['the first of two equal paragraphs in a quote', `> [cat][one]\n>\n> [cat][two]\n${REFS}`, b => ({ op: 'delete', id: b.blocks[0].id }), `> [cat][two]\n${REFS}`],
    ['the first of two equal paragraphs in an item', `- a\n\n  [cat][one]\n\n  [cat][two]\n${REFS}`, b => ({ op: 'delete', id: b.items[0].blocks[0].id }), `- a\n\n  [cat][two]\n${REFS}`],
  ];
  for (const [what, file, op, written] of [
    ['typing beside an entity', 'caf&#233;\n', b => typed(b, 'X', 3), 'cafX&#233;\n'],
    ['typing in text that only looks like a definition', '[name]: just a note\n', b => typed(b, 'X'), 'X[name]: just a note\n'],
    ['the front matter', '---\ntitle: Old\n---\n\nHello\n', () => ({ op: 'set-meta', meta: { frontMatter: 'title: New' } }), '---\ntitle: New\n---\n\nHello\n'],
    ['typing inside raw HTML', '<div>\n**keep** &amp; [here](https://e.org)\n</div>\n', b => typed(b, 'X', 8), '<div>\n**Xkeep** &amp; [here](https://e.org)\n</div>\n'],
    ['typing in front of raw HTML, which makes it text', '<div>\n**keep** &amp; [here](https://e.org)\n</div>\n', b => typed(b, 'X'), 'X\\<div>\\\n\\*\\*keep\\*\\* \\&amp; \\[here](https\\://e.org)\\\n\\</div>\n'],
    ['the words for a picture', '![red](photo.jpg "By Ann")\n', b => ({ op: 'update', id: b.id, attributes: { alt: 'pink' } }), '![pink](photo.jpg "By Ann")\n'],
    ['bold over a link', `Hello ${GUIDE} end\n`, b => marked(b, 0, 15, { bold: true }), `**Hello ${GUIDE} end**\n`],
    ['another kind of block', `Hello ${GUIDE} end\n`, b => ({ op: 'set-type', type: 'heading', level: 2, id: b.id }), `## Hello ${GUIDE} end\n`],
    ['a split', `Hello ${GUIDE} end\n`, b => ({ op: 'split', at: 5, id: b.id, newId: 'n' }), `Hello\n\n${GUIDE} end\n`],
    ['a split at the start', `Hello ${GUIDE} end\n`, b => ({ op: 'split', at: 0, id: b.id, newId: 'n' }), `Hello ${GUIDE} end\n`],
    ['a column, beside a cell past the header', `| A | B |\n| --- | --- |\n| data | ${GUIDE} | over |\n`, b => ({ op: 'table-column', action: 'insert', index: 1, id: b.id }), `| A |  | B |\n| --- | --- | --- |\n| data |  | ${GUIDE} | over |\n`],
    ['code whose language is math', 'foo\n', b => ({ op: 'insert', at: { after: b.id }, blocks: [{ id: 'z', type: 'code', code: 'x + y', language: 'math' }] }), `foo\n\n${FENCE}&#109;ath\nx + y\n${FENCE}\n`],
    ['a fence in code', `${FENCE}js title=x\none\n${FENCE}\n`, b => ({ op: 'replace', id: b.id, blocks: [{ ...b, code: `one\n${FENCE}\ntwo` }] }), `${FENCE}\`js title=x\none\n${FENCE}\ntwo\n${FENCE}\`\n`],
    ['the language of code', `${FENCE}js title=x\none\n${FENCE}\n`, b => ({ op: 'update', id: b.id, attributes: { language: 'ts' } }), `${FENCE}ts title=x\none\n${FENCE}\n`],
    ['the language of code, though words beside it are those of its first line', `title x\n\n${FENCE}text title=x\none\n${FENCE}\n`, (_, blocks) => ({ op: 'update', id: blocks[1].id, attributes: { language: 'ts' } }), `title x\n\n${FENCE}ts title=x\none\n${FENCE}\n`],
    ['a deleted list with an empty item', '- [ ] cat\n- [x] \n\nOther\n', b => ({ op: 'delete', id: b.id }), 'Other\n'],
    ['a mark over a word written in parts', 'a\\\n__bol__**d**\n', b => marked(b, 3, 4, { italic: true }), 'a\\\n__b*o*l__**d**\n'],
    ['one of two links whose names are no words here', '[a][r][r]\n\n[r]: https://e.org\n', b => typed(b, '', 0, 1), '[r]\n\n[r]: https://e.org\n'],
    ['two stars in an item that has a star before it', '* a\n* b\n', (_, [{ items: [item] }]) => typed(item, '**', 0, 1), '* \\*\\*\n* b\n'],
    ['a bar in an item under another', '- a\n  - b\n', (_, [{ items: [item] }]) => typed(item.blocks[0].items[0], '|', 0, 1), '- a\n  - \\|\n'],
    ['a deleted block', `Hello ${GUIDE} end\n\nOther\n`, b => ({ op: 'delete', id: b.id }), 'Other\n'],
    ['a deleted link', `Hello ${GUIDE} end\n`, b => typed(b, '', 5, 11), 'Hello end\n'],
    ...LOOKALIKES,
  ]) {
    it(what, async () => {
      const { source, blocks, edit, save } = opened(file);
      edit(...[op(blocks()[0], blocks())].flat());
      assert.equal(await save(), written);
      assert.deepEqual(said(markdownToDocument(written).doc), said(source.getState().doc));
      source.undo();
      assert.equal(await save(), file);
    });
  }

  for (const [what, file, op, written] of LOOKALIKES) {
    it(`${what}, with the app started again after each edit`, async () => {
      const { open, store } = shelf(file);
      let source = await open();
      const steps = [op(source.getState().doc.blocks[0], source.getState().doc.blocks)].flat();
      for (const [i, step] of steps.entries()) {
        batch(source, `s${i}`, step);
        await wait(1);
        source = await open();
        await source.answerRestoredDraft(restoredOf(source).id, 'keep');
      }
      assert.equal((await source.save()).status, 'saved');
      assert.equal(store.text, written);
    });
  }
});

it('what the document never showed and a change cannot keep is named once saved', async () => {
  const { source, blocks, edit, save } = opened('```js title=x\none\n```\n');
  edit({ op: 'set-type', id: blocks()[0].id, type: 'paragraph' });
  assert.equal(await save(), 'one\n');
  assert.deepEqual(source.getState().problems.map(({ subject }) => [subject.rule, subject.lines]), [['unseen-lost', ['title=x']]]);
});

describe('a link definition keeps its latest value', () => {
  const FILE = LINKED;
  for (const [what, back] of [
    ['undone', ({ source }) => source.undo(source.getState().history[0].batchId)],
    ['typed back', ({ edit, blocks }) => edit(typed(blocks()[0], '', 0, 1))],
  ]) {
    it(`when an edit before it is ${what}`, async () => {
      const note = opened(FILE);
      await loadFirst(note.source);
      note.edit(typed(note.blocks()[0], 'X'));
      const editor = note.markdownMode();
      editor.type((await note.save()).replace('old', 'new'));
      editor.apply();
      editor.close();
      assert.equal(await note.save(), 'XHello\n\n[doc]: https://e.org/new\n');
      back(note);
      assert.equal(await note.save(), 'Hello\n\n[doc]: https://e.org/new\n');
    });
  }

  it('over text of a second window that shows the old one', async () => {
    const note = opened(FILE);
    const [first, second] = [note.markdownMode(), note.markdownMode()];
    first.type(FILE.replace('old', 'new'));
    first.apply();
    await note.save();
    second.type(FILE.replace('Hello', 'Hello world'));
    second.apply();
    assert.equal(await note.save(), 'Hello world\n\n[doc]: https://e.org/new\n');
  });

  it('or the title of a link, where two windows wrote another one', async () => {
    for (const [was, one, other] of [['April', 'May', 'June'], ['May June', 'May', 'June'], ['Draft', 'Draft?', 'Draft!']]) {
      for (const FILE of [`See [plan](https://e.org "${was}") soon\n`, `See [plan][p] soon\n\n[p]: https://e.org "${was}"\n`]) {
        const note = opened(FILE);
        const [first, second] = [note.markdownMode(), note.markdownMode()];
        first.type(FILE.replace(was, one));
        first.apply();
        second.type(FILE.replace(was, other).replace('soon', 'now'));
        assert.equal(second.apply().stopped?.reason, 'stale', FILE);
        assert.equal(note.source.file(), FILE.replace(was, one), 'until the person says which');
      }
    }
  });

  it('or the title of a link, beside what another window wrote elsewhere, and never without asking where it wrote the title', async () => {
    const FILE = 'See [map](https://e.org "Map") and [list][r].\n\nMore.\n\nLast.\n\n[r]: https://e.org/base\n';
    for (const [what, first, second, isAsked, isEmptied] of [
      ['the title', ['Last', 'Final'], [['"Map"', '"Plan"']]],
      ['the title, and the address of another link', ['Last', 'Final'], [['"Map"', '"Plan"'], ['base', 'other']]],
      ['the title and an address, under an emptied paragraph the file has no line for', ['Last', 'Final'], [['"Map"', '"Plan"'], ['base', 'other']], false, true],
      ['the title and an address, in a paragraph that it moved', ['Last', 'Final'], [['See [map](https://e.org "Map") and [list][r].\n\nMore.', 'More.\n\nSee [map](https://e.org "Plan") and [list][r].'], ['base', 'other']]],
      ['the title, in a paragraph the other moved', ['See [map](https://e.org "Map") and [list][r].\n\nMore.', 'More.\n\nSee [map](https://e.org "Map") and [list][r].'], [['"Map"', '"Plan"']]],
      ['the paragraph gone, whose title the other wrote', ['"Map"', '"Plan"'], [['See [map](https://e.org "Map") and [list][r].\n\n', '']], true],
    ]) {
      const note = opened(FILE.replace('See', 'ee'));
      note.edit(typed(note.blocks()[0], 'S'));
      if (isEmptied) note.edit({ op: 'insert', at: { end: 'doc' }, blocks: [{ id: 'empty', type: 'paragraph', runs: [] }] }, { op: 'move', id: 'empty', to: { before: note.blocks()[0].id } });
      const { id } = note.blocks().find(block => block.runs[0]?.text === 'See ');
      const [one, other] = [note.markdownMode(), note.markdownMode()];
      const written = (text, changes) => changes.reduce((now, [from, to]) => now.replace(from, to), text);
      one.type(written(FILE, [first]));
      one.apply();
      other.type(written(FILE, second));
      assert.equal(other.apply().stopped?.reason, isAsked ? 'stale' : undefined, what);
      assert.equal(note.source.file(), written(FILE, isAsked ? [first] : [first, ...second]), what);
      if (isEmptied) assert.ok(note.blocks().some(block => block.id === id && block.runs[0]?.text === 'See '), `${what}: it is the paragraph it was`);
    }
  });

  it('in the copy that stands aside when another source edits the note', async () => {
    const { open, store } = shelf(FILE, { save: async () => { throw new Error('offline'); } });
    const [one, other] = [await open(), await open()];
    const page = fakeChannel();
    serveOn(one, { role: 'editor', doc: 'note' }, page);
    page.emit({ t: 'source', action: 'open' });
    const { session, sections: [section] } = page.sent.findLast(({ t }) => t === 'source');
    page.emit({ t: 'source', action: 'write', session, sections: [{ ...section, text: FILE.replace('old', 'mine'), glue: '' }], order: [section.id] });
    page.emit({ t: 'source', action: 'apply', ask: 1 });
    await wait(0);
    batch(other, 'x', typed(other.getState().doc.blocks[0], 'X'));
    await wait(0);
    const again = await open();
    const { doc } = again.getState();
    assert.match(JSON.stringify([doc, asideOf(again), again.file()]), /e\.org\/mine/);
    assert.equal(store.text, FILE);
  });
});

describe('a link to a heading', () => {
  for (const [what, change] of [
    ['whose words change', target => [typed(target, 'My ')]],
    ['whose words change in the Markdown text, where an equal one stands below it', (target, { source, markdownMode }) => {
      const editor = markdownMode();
      editor.type(source.file().replace('# Accounts', '# My accounts'));
      editor.apply();
    }],
    ['with an equal one put above it', target => [{ op: 'insert', at: { before: target.id }, blocks: [{ ...target, id: 'twin' }, { id: 'other', type: 'paragraph', runs: [{ text: 'Another' }] }] }]],
  ]) {
    it(`leads to it when the file is read again, ${what}`, async () => {
      const note = opened('# Accounts\n\nBalance\n\n# Accounts\n\nOther\n\nLink\n');
      const { source, store, blocks, edit, save } = note;
      const [target, link] = [blocks()[0], blocks().at(-1)];
      edit(marked(link, 0, 4, { link: `#${target.id}` }));
      await save();
      const ops = change(target, note);
      if (ops) edit(...ops);
      await save();
      const { doc, problems } = markdownToDocument(store.text);
      const to = doc.blocks.at(-1).runs[0].link.slice(1);
      const at = doc.blocks.findIndex(({ id }) => id === to);
      assert.equal(doc.blocks[at + 1]?.runs[0].text, 'Balance');
      assert.deepEqual([problems, source.getState().problems], [[], []]);
    });
  }
});

it('a change of the file alone is a step: undo takes back that, not an older edit', async () => {
  const FILE = 'See [plan](https://e.org/old "April")\n\n[doc]: https://e.org/old\n';
  const note = opened(FILE);
  const { source, store } = note;
  note.edit(typed(note.blocks()[0], 'X'));
  const first = await note.save();
  const mine = first.replace('April', 'May').replace('[doc]: https://e.org/old', '[doc]: https://e.org/mine');
  define(note.markdownMode(), mine);
  store.text = first.replace('April', 'June').replace('[doc]: https://e.org/old', '[doc]: https://e.org/theirs');
  await source.refresh({ discardEdits: true });
  assert.equal(source.file(), store.text);
  for (const [text, what] of [[mine, 'the version loaded'], [first, 'what was typed as Markdown'], [FILE, 'the words']]) {
    source.undo();
    assert.equal(source.file(), text, what);
  }
});

it('the bytes of a block stay as long as the step that changed them can be undone', async () => {
  const FILE = 'See [plan](https://e.org "April")\n';
  const { source, blocks, edit, save } = opened(FILE);
  edit(typed(blocks()[0], 'dates', 4, 8));
  await save();
  for (let i = 0; i < 90; i++) {
    await wait(900);
    edit(typed(blocks()[0], `${i} `));
    await save();
  }
  while (source.undo().status === 'applied');
  assert.equal(await save(), FILE);
});

describe('a copy under another name', () => {
  it('has Markdown not applied yet', async () => {
    const copies = [];
    const { source, markdownMode } = opened('Note\n', { saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }) });
    markdownMode().type('New *text*\n');
    await source.saveAs();
    assert.deepEqual(copies, ['New *text*\n']);
  });

  it('is not made while two windows type over the same words: both say so, and neither text goes', async () => {
    const copies = [];
    const { source, blocks } = opened('Note\n', { saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }) });
    const windows = ['One', 'Two'].map(word => {
      const { sent, ...page } = fakeChannel();
      serveOn(source, { role: 'editor', doc: 'note' }, page);
      page.emit({ t: 'typing', typed: { base: source.getState().revision, ops: [typed(blocks()[0], word, 0, 4)] } });
      return sent;
    });
    assert.deepEqual(await source.saveAs(), { status: 'refused', reason: 'unfinished-text' });
    assert.deepEqual(copies, []);
    for (const sent of windows) assert.equal(sent.findLast(({ t }) => t === 'refused')?.action, 'save-as');
  });

  it('that takes its time leaves a definition changed meanwhile unsaved in the note', async () => {
    const written = Promise.withResolvers();
    const { source, blocks, edit, markdownMode } = opened(LINKED, {
      save: async () => ({ status: 'conflict', remoteText: LINKED.replace('old', 'theirs'), remoteVersion: '9' }),
      saveAs: async () => (await written.promise, { status: 'saved' }),
    });
    edit(typed(blocks()[0], 'X'));
    await source.save();
    const copied = settleConflict(source, 'copy');
    await wait(0);
    define(markdownMode(), `X${LINKED.replace('old', 'mine')}`);
    written.resolve();
    await copied;
    assert.match(source.file(), /e\.org\/mine/);
  });
});

describe('unsaved work', () => {
  it('written after the answer to discard it stays', async () => {
    const read = Promise.withResolvers();
    const { source, blocks, edit, markdownMode } = opened(LINKED, { load: async () => (await read.promise, { text: LINKED, version: '0' }) });
    edit(typed(blocks()[0], 'X'));
    const reloaded = source.refresh({ discardEdits: true });
    define(markdownMode(), `X${LINKED.replace('old', 'mine')}`);
    read.resolve();
    await reloaded;
    assert.equal(source.file(), `X${LINKED.replace('old', 'mine')}`);
  });

  it('undone while its save is under way does not come back after a restart', async () => {
    const answered = Promise.withResolvers();
    const { open, store, device } = shelf('approved\n', {
      saveMode: 'auto',
      save: async ({ text }) => {
        store.text = text;
        store.version += 1;
        await answered.promise;
        return { status: 'saved', version: String(store.version) };
      },
    });
    const source = await open();
    batch(source, 'x', typed(source.getState().doc.blocks[0], 'not '));
    await wait(1600);
    assert.equal(store.text, 'not approved\n');
    source.undo();
    await wait(4000);
    assert.deepEqual([source.getState().unsaved, device.size > 0], ['on-device', true]);
    assert.deepEqual(words(await open()), ['approved']);
  });
});

describe('after a restart', () => {
  /** An editor on `source`; `said` finds the last message of a kind. */
  const windowOn = source => {
    const page = fakeChannel();
    serveOn(source, { role: 'editor', doc: 'note' }, page);
    const { sent, emit } = page;
    return { hear: emit, sent, said: t => sent.findLast(msg => msg.t === t) };
  };

  it('a file that has what a save cut off had sent is no conflict', async () => {
    const { open, store } = shelf(LINKED, {
      save: async ({ text }) => {
        store.text = text;
        store.version += 1;
        return new Promise(() => {});
      },
    });
    const source = await open();
    batch(source, 'x', typed(source.getState().doc.blocks[0], 'X'));
    void source.save();
    await wait(10);
    batch(source, 'y', typed(source.getState().doc.blocks[0], 'Y'));
    await wait(1_000);
    assert.equal(store.text, `X${LINKED}`);
    const next = await open();
    await wait(1_000);
    assert.deepEqual([words(next), conflictOf(next)], [['YXHello'], undefined]);
  });

  it('a file still on its way is known as cut off: it is chosen again or left out, and a save meanwhile says what it lacks', async () => {
    const file = (path, name) => ({ path, name, size: 10, type: 'image/png' });
    for (const [answer, text] of [['retry', 'Hello\n\n![](new.png)\n'], ['leave-out', 'Hello\n']]) {
      const { open, store } = shelf('Hello\n', {
        media: { pick: async () => ({ file: file('lx://temp/new', 'new.png') }), upload: async ({ path }) => (path === 'lx://temp/new' ? { src: 'new.png' } : new Promise(() => {})) },
      });
      windowOn(await open()).hear({ t: 'media', action: 'files', files: [file('lx://temp/old', 'old.png')], at: { end: 'doc' } });
      await wait(1_000);
      const source = await open();
      const editor = windowOn(source);
      await source.answerRestoredDraft(restoredOf(source).id, 'keep');
      const picture = source.getState().doc.blocks[1];
      assert.equal(editor.said('upload-progress')?.cutOff, true);
      await source.save();
      assert.match(source.getState().problems.map(({ message }) => message).join(), /upload/);
      editor.hear({ t: 'answer', kind: 'failed-upload', id: picture.id, answer });
      await wait(10);
      assert.equal((await source.save()).status, 'saved');
      assert.equal(store.text, text);
    }
  });

  it('Markdown left unfinished does not put back an address changed since', async () => {
    const { open } = shelf(LINKED);
    const source = await open();
    const [left, other] = [windowOn(source), windowOn(source)];
    for (const [editor, text] of [[left, LINKED.replace('Hello', 'Hello world')], [other, LINKED.replace('old', 'new')]]) {
      editor.hear({ t: 'source', action: 'open' });
      const { session, sections: [section] } = editor.said('source');
      editor.hear({ t: 'source', action: 'write', session, sections: [{ ...section, text, glue: '' }], order: [section.id] });
    }
    other.hear({ t: 'source', action: 'apply', ask: 1 });
    await wait(1_000);
    const next = await open();
    const editor = windowOn(next);
    assert.equal(editor.said('source')?.unfinished, true);
    editor.hear({ t: 'source', action: 'apply', ask: 1 });
    assert.equal(next.file(), 'Hello world\n\n[doc]: https://e.org/new\n');
  });

  it('an undone draft is not back, once it was said that nothing is left to keep', async () => {
    const { open, storage } = shelf('approved\n');
    const source = await open();
    batch(source, 'x', typed(source.getState().doc.blocks[0], 'not '));
    await wait(1_000);
    const gone = Promise.withResolvers();
    const { delete: remove } = storage;
    storage.delete = async key => (await gone.promise, remove(key));
    source.undo();
    await wait(1_000);
    assert.equal(source.getState().unsaved, 'in-memory');
    gone.resolve();
    await wait(10);
    assert.equal(source.getState().unsaved, 'none');
    assert.deepEqual(words(await open()), ['approved']);
  });
});

describe('a file on its way', () => {
  const MEDIA = 'photo.png';
  /** Two uploads that end when told, and an editor to send files from. */
  function uploading() {
    const ends = { a: Promise.withResolvers(), b: Promise.withResolvers() };
    const note = opened('Hello\n\n![old](old.png)\n', { media: { pick: async () => null, upload: async ({ path }) => ends[path].promise } });
    const { hear } = note.markdownMode();
    hear({ t: 'source', action: 'close' });
    const send = (path, replacingId) => hear({ t: 'media', action: 'files', files: [{ name: MEDIA, size: 10, type: 'image/png', path }], at: { end: 'doc' }, ...(replacingId ? { replacingId } : {}) });
    const pictures = () => note.blocks().filter(({ type }) => type === 'image').map(({ src }) => src);
    return { ...note, ends, send, pictures };
  }

  it('does not replace a newer one when it ends later', async () => {
    const { ends, send, pictures, blocks } = uploading();
    const { id } = blocks()[1];
    send('a', id);
    await wait(0);
    send('b', id);
    ends.b.resolve({ src: 'newer.png' });
    await wait(0);
    ends.a.resolve({ src: 'older.png' });
    await wait(0);
    assert.deepEqual(pictures(), ['newer.png']);
  });

  it('is what a copy under another name has where it is to replace one', async () => {
    const [copies, end] = [[], Promise.withResolvers()];
    const { source, markdownMode, blocks } = opened('![old](old.png)\n', { media: { pick: async () => null, upload: () => end.promise }, saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }) });
    markdownMode().hear({ t: 'media', action: 'files', files: [{ name: MEDIA, size: 10, type: 'image/png', path: 'a' }], replacingId: blocks()[0].id });
    await wait(0);
    const copied = source.saveAs();
    await wait(400);
    end.resolve({ src: 'new.png' });
    await copied;
    assert.deepEqual(copies, ['![old](new.png)\n']);
  });

  it('is asked for again after a restart when only a copy of its picture is left', async () => {
    const { open } = shelf('Hello\n', { media: { pick: async () => null, upload: () => new Promise(() => {}) } });
    const source = await open();
    const page = fakeChannel();
    serveOn(source, { role: 'editor', doc: 'note' }, page);
    page.emit({ t: 'media', action: 'files', files: [{ name: MEDIA, size: 10, type: 'image/png', path: 'lx://temp/a' }], at: { end: 'doc' } });
    await wait(0);
    const picture = source.getState().doc.blocks.at(-1);
    batch(source, 'copy', { op: 'insert', at: { end: 'doc' }, blocks: [{ ...picture, id: 'copy' }] });
    batch(source, 'cut', { op: 'delete', id: picture.id });
    await wait(1);
    const next = await open();
    assert.deepEqual(next.getState().waiting.filter(({ kind }) => kind === 'failed-upload').map(({ id }) => id), ['copy']);
  });

  it('is asked for again once a device that could not be read at first can be', async () => {
    const { open, storage } = shelf('Hello\n', { media: { pick: async () => null, upload: async () => { throw new Error('offline'); } } });
    const source = await open();
    const page = fakeChannel();
    serveOn(source, { role: 'editor', doc: 'note' }, page);
    page.emit({ t: 'media', action: 'files', files: [{ name: MEDIA, size: 10, type: 'image/png', path: 'lx://temp/a' }], at: { end: 'doc' } });
    await wait(0);
    assert.equal((await source.save()).status, 'saved');
    await wait(10);
    const { get } = storage;
    storage.get = async () => { throw new Error('locked'); };
    const next = await open();
    storage.get = get;
    await wait(60_000);
    assert.deepEqual(next.getState().waiting.map(({ kind }) => kind), ['failed-upload']);
  });

  it('reaches the copies made of it, and a save waits for it', async () => {
    const { ends, send, pictures, blocks, edit, source, store } = uploading();
    send('a');
    await wait(0);
    edit({ op: 'insert', at: { end: 'doc' }, blocks: [{ ...blocks().at(-1), id: 'copy' }] });
    const saved = source.save();
    await wait(0);
    assert.deepEqual([source.getState().saveStatus, store.version], ['saving', 0]);
    ends.a.resolve({ src: 'sent.png' });
    assert.equal((await saved).status, 'saved');
    assert.deepEqual([pictures(), store.text.match(/\(.*?\)/g)], [['old.png', 'sent.png', 'sent.png'], ['(old.png)', '(sent.png)', '(sent.png)']]);
  });
});

describe('a picture on its way', () => {
  it('is asked for after a restart by whoever opens the note, also when another window had it and wrote its draft first', async () => {
    const { open } = shelf('![Shore](old.png)\n', { media: { pick: async () => null, upload: async ({ path }) => (path.endsWith('a') ? landing.promise : new Promise(() => {})) } });
    const landing = Promise.withResolvers();
    const choose = (source, name) => {
      const page = fakeChannel();
      serveOn(source, { role: 'editor', doc: 'note' }, page);
      const { id } = source.getState().doc.blocks[0];
      page.emit({ t: 'media', action: 'files', files: [{ name: `${name}.png`, size: 10, type: 'image/png', path: `lx://temp/${name}` }], at: { after: id }, replacingId: id });
      return wait(10);
    };
    const one = await open();
    batch(one, 'edit', { op: 'insert', at: { end: 'doc' }, blocks: [{ type: 'paragraph', runs: [{ text: 'Mine' }] }] });
    await choose(one, 'a');
    // It takes over that the first picture is on its way, and then has one of its own.
    await choose(await open(), 'b');
    landing.resolve({ src: 'sent.png' });
    await wait(10);
    assert.match(one.file(), /sent\.png/);
    assert.deepEqual((await open()).getState().waiting.map(({ kind }) => kind), ['restored-draft', 'failed-upload']);
  });

  const TEMP = 'lx://temp/';
  /** A note whose uploads end when `ends` says so, and a page to send pictures from. */
  const started = async (more = {}) => {
    const ends = { a: Promise.withResolvers(), b: Promise.withResolvers() };
    const copies = [];
    const at = shelf('Hello\n', {
      media: { pick: async () => null, upload: async ({ path }) => ends[path.slice(TEMP.length)].promise },
      saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }),
      ...more,
    });
    const source = await at.open();
    const page = fakeChannel();
    serveOn(source, { role: 'editor', doc: 'note' }, page);
    const send = async (name, replacingId) => {
      page.emit({ t: 'media', action: 'files', files: [{ name: `${name}.png`, size: 10, type: 'image/png', path: TEMP + name }], at: { end: 'doc' }, ...(replacingId ? { replacingId } : {}) });
      await wait(10);
    };
    await send('a');
    return { ...at, ends, copies, source, page, send, id: source.getState().doc.blocks[1].id };
  };
  const missingIn = source => source.getState().waiting.filter(({ kind }) => kind === 'failed-upload').map(({ id }) => id);

  it('that failed is left out alone: a copy of it stays, with a question of its own', async () => {
    const { source, ends, id } = await started();
    batch(source, 'copy', { op: 'insert', at: { end: 'doc' }, blocks: [{ ...source.getState().doc.blocks[1], id: 'copy', alt: 'Mine' }] });
    ends.a.reject(new Error('offline'));
    await wait(10);
    assert.deepEqual(missingIn(source), [id, 'copy']);
    assert.equal((await source.answerFailedUpload(id, 'leave-out')).status, 'settled');
    assert.deepEqual([source.getState().doc.blocks.map(block => block.id).slice(1), missingIn(source)], [['copy'], ['copy']]);
  });

  it('and replaced before it is there: a save and a copy wait for the new one, and the next run asks for it', async () => {
    for (const [how, inFile] of [['save', at => at.store.text], ['saveAs', at => at.copies[0]]]) {
      const at = await started();
      await at.send('b', at.id);
      const written = at.source[how]();
      at.ends.a.resolve({ src: 'old.png' });
      await wait(1_000);
      assert.deepEqual(missingIn(await at.open()), [at.id], `${how}: the new one is known as cut off`);
      at.ends.b.resolve({ src: 'new.png' });
      assert.equal((await written).status, 'saved');
      assert.match(inFile(at), /\(new\.png\)/, how);
    }
  });

  it('chosen for a block that was deleted as it arrived is asked about once undo brings the block back', async () => {
    const { source, ends, send, id } = await started();
    ends.a.resolve({ src: 'old.png' });
    await wait(10);
    await send('b', id);
    batch(source, 'gone', { op: 'delete', id });
    ends.b.resolve({ src: 'new.png' });
    await wait(10);
    assert.deepEqual(missingIn(source), []);
    source.undo();
    assert.deepEqual(missingIn(source), [id]);
  });

  it('that a save did not wait for is asked about once the person goes back to what was saved, also in the next run', async () => {
    const { source, ends, store, open } = await started();
    const saved = source.save();
    await wait(60_000);
    assert.equal((await saved).status, 'saved');
    assert.match(store.text, /lx:/);
    ends.a.resolve({ src: 'new.png' });
    await wait(10);
    const next = await open();
    assert.deepEqual([next.file().includes('new.png'), missingIn(next)], [true, []]);
    await next.answerRestoredDraft(restoredOf(next).id, 'discard');
    assert.deepEqual(missingIn(next), [next.getState().doc.blocks[1].id]);
  });

  it('is in unfinished Markdown by its new address once the next run shows it', async () => {
    const { source, page, ends, open } = await started();
    page.emit({ t: 'source', action: 'open' });
    const { session, sections } = page.sent.findLast(({ t }) => t === 'source');
    page.emit({ t: 'source', action: 'write', session, sections: sections.map(section => ({ ...section, text: section.text.replace('Hello', 'Hello half') })) });
    ends.a.resolve({ src: 'new.png' });
    await wait(1_000);
    const next = fakeChannel();
    serveOn(await open(), { role: 'editor', doc: 'note' }, next);
    const shown = next.sent.findLast(({ t }) => t === 'source').sections.map(({ text }) => text).join('\n');
    assert.match(shown, /Hello half[^]*\(new\.png\)/);
  });
});

describe('of two links that look alike', () => {
  const ALIKE = '[Report][draft] [Report][final]\n\n[draft]: https://a.org/plan\n[final]: https://a.org/plan\n';
  const removeFirst = source => batch(source, 'gone', typed(source.getState().doc.blocks[0], '', 0, 7));
  const oneLeft = /^ ?\[Report\]\[final\]\n/;

  it('the one deleted is the one that goes, also from a draft an earlier run left', async () => {
    const { open, store } = shelf(ALIKE);
    batch(await open(), 'more', { op: 'insert', at: { end: 'doc' }, blocks: [{ id: 'n', type: 'paragraph', runs: [{ text: 'More' }] }] });
    await wait(100);
    const next = await open();
    await next.answerRestoredDraft(restoredOf(next).id, 'keep');
    removeFirst(next);
    await next.save();
    assert.match(store.text, oneLeft);
  });

  it('and after the Markdown changed what no block shows', async () => {
    const { source, markdownMode, save } = opened(ALIKE);
    define(markdownMode(), ALIKE.replace('[final]: https://a.org/plan', '[final]: https://a.org/plan "Signed"').replace('[draft]: https://a.org/plan', '[draft]: https://a.org/plan "Signed"'));
    removeFirst(source);
    assert.match(await save(), oneLeft);
  });
});

it('a save after a word costs far less than opening the file', async () => {
  const cpu = async work => {
    const start = process.cpuUsage();
    await work();
    const { user, system } = process.cpuUsage(start);
    return user + system;
  };
  const text = Array.from({ length: 900 }, (_, i) => `## Part ${i}\n\nSome *words* about [this](https://e.org/${i} "title") and that, ${'and so on '.repeat(12)}\n\n| a | b |\n| --- | --- |\n| ${i} | **x** |\n`).join('\n');
  const { source, blocks, edit, save } = opened(text);
  const opening = await cpu(() => opened(text));
  const saves = [];
  for (let i = 0; i < 5; i++) {
    edit(typed(blocks()[1], 'word '));
    saves.push(await cpu(save));
  }
  assert.ok(Math.min(...saves) < opening / 2, `${saves} against ${opening}`);
});

describe('any file, over many edits, saves, undos and redos', () => {
  const RUNS = Number(process.env.JINSHU_FILE_RUNS ?? 150);
  it('says what the editor shows, and has the bytes of the state it is back at', async () => {
    for (let seed = Number(process.env.SEED ?? 1), end = seed + RUNS; seed < end; seed++) {
      const random = randomOf(seed);
      const pick = list => list[Math.floor(random() * list.length)];
      const UNUSED = n => `[unused]: https://e.org/${n}`;
      let unused = 0;
      const start = `${[...Array.from({ length: 1 + Math.floor(random() * 4) }, () => pick(PARTS)), UNUSED(0)].sort(() => random() - 0.5).join(pick(['\n\n', '\n\n\n']))}${pick(['\n', '', '\n\n'])}`.replaceAll('\n', pick(['\n', '\n', '\r\n']));
      const { source, blocks, markdownMode, edit, save } = opened(start);
      const log = [start];
      const about = () => `seed ${seed}\n${log.map(step => (typeof step === 'string' ? JSON.stringify(step) : JSON.stringify(step))).join('\n')}\n`;
      // The bytes of each state that was saved; the definition no block uses is as it was last written.
      const bytes = new Map([[JSON.stringify(blocks()), start]]);
      let isBack = true;
      for (let step = 0; step < 14; step++) {
        const at = random();
        const { doc } = source.getState();
        if (at < 0.45) {
          const op = anEdit(doc, random, `s${step}`);
          if (applyOps(doc, [op], { format: 'markdown' }).problems.some(({ severity }) => severity === 'error')) continue;
          log.push(op);
          edit(op);
          isBack = false;
        } else if (at < 0.65) log.push('undo'), source.undo(), (isBack = true);
        else if (at < 0.75) log.push('redo'), source.redo(), (isBack = true);
        else if (at < 0.85) {
          const editor = markdownMode();
          const text = editor.said().sections.map(({ text, glue }) => text + glue).join('');
          const changesUnused = random() < 0.5;
          const next = changesUnused ? text.replace(UNUSED(unused), UNUSED(++unused)) : text.replace(/cat|foo|head/, 'other');
          const steps = source.getState().history.length;
          editor.type(next);
          log.push(['typed', next], editor.apply());
          editor.close();
          isBack = false;
          // With a change of the blocks it is a step, which an undo takes back whole: nothing to compare with from here on.
          if (changesUnused && source.getState().history.length !== steps) break;
          assert.match(log.at(-1).answer, /^(?:applied|unchanged)$/, about());
        }
        if (random() < 0.3) continue;
        const saved = await save().catch(err => assert.fail(`${about()}${err.message}`));
        log.push(['saved', saved]);
        const now = source.getState().doc;
        assert.deepEqual(said(markdownToDocument(saved).doc), said(now), about());
        const key = JSON.stringify(now.blocks);
        const known = bytes.get(key)?.replace(/^\[unused\]: \S+/m, UNUSED(unused));
        if (known !== undefined && isBack) assert.equal(saved, known, about());
        bytes.set(key, saved);
        isBack = true;
      }
    }
  });

  it('what a save knows of the file it wrote is what a whole new reading of that file says', () => {
    let [written, unknown] = [0, 0];
    for (let seed = Number(process.env.SEED ?? 1), end = seed + RUNS; seed < end; seed++) {
      const random = randomOf(seed);
      const pick = list => list[Math.floor(random() * list.length)];
      const start = Array.from({ length: 2 + Math.floor(random() * 5) }, () => pick(PARTS)).join('\n\n').replaceAll('\n', pick(['\n', '\r\n']));
      let { doc, original } = markdownToDocument(start);
      const log = [start];
      for (let step = 0; step < 10; step++) {
        const op = anEdit(doc, random, `s${step}`);
        const { doc: next, problems } = applyOps(doc, [op], { format: 'markdown' });
        if (problems.some(({ severity }) => severity === 'error')) continue;
        doc = next;
        log.push(op);
        const about = () => `seed ${seed}\n${log.map(each => JSON.stringify(each)).join('\n')}\n`;
        const out = writeMarkdown(doc, { original });
        const read = markdownToDocument(out.text, { previous: doc });
        written += 1;
        if (!out.original) unknown += 1;
        else {
          assert.deepEqual([out.original.text, out.original.segments], [read.original.text, read.original.segments], about());
          // The next edit goes over either the same.
          const last = doc.blocks.at(-1);
          const after = applyOps(doc, [{ op: 'move', id: last.id, to: { start: 'doc' } }, { op: 'insert', at: { end: 'doc' }, blocks: [{ id: 'end', type: 'paragraph', runs: [{ text: 'End' }] }] }], { format: 'markdown' }).doc;
          assert.equal(writeMarkdown(after, { original: out.original }).text, writeMarkdown(after, { original: read.original }).text, about());
        }
        original = out.original ?? read.original;
      }
    }
    assert.ok(unknown < written / 100, `${unknown} of ${written} read twice`);
  });
});
