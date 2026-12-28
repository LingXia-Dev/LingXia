import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  applyOps,
  callout,
  createDocument,
  createRegistry,
  heading,
  normalizeInlines,
  paragraph,
  markupToBlocks,
  plainText,
  run,
  table,
} from './schema/internal';
import { MarkupReader } from './schema/markup';
import {
  inlinesToShorthand,
  linkAddress,
  linkAt,
  linkTargetAt,
  marksAt,
  offsetPast,
  pasteLinkAt,
  shorthandToInlines,
  splitAt,
  toggleMarkAt,
  unlinkAt,
} from './JinshuEditor/inlineMarkdown';
import { tokenizeCodeLine } from './internal/codeTokens';
import { internals } from './source/internal.ts';
import { agentAs, applyBatch, createJinshuSource, suggestionsOf } from './testing/source.mjs';

const registry = createRegistry([]);
const person = { kind: 'person', id: 'author', label: '作者' };
const agent = { kind: 'agent', id: 'assistant', label: 'AI 助手' };

/** Deterministic PRNG so fuzz failures reproduce. */
function rng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 0x100000000;
  };
}

function fakeChannel() {
  const sent = [];
  const handlers = { data: [] };
  return {
    sent,
    channel: {
      send: msg => sent.push(msg),
      onData(fn) {
        handlers.data.push(fn);
        return () => {};
      },
      closed: new Promise(() => {}),
    },
    deliver: msg => handlers.data.forEach(fn => fn(msg)),
  };
}

function memoryStorage() {
  const map = new Map();
  return {
    map,
    async get(k) { return map.get(k); },
    async set(k, v) { map.set(k, JSON.parse(JSON.stringify(v))); },
    async delete(k) { map.delete(k); },
  };
}

const tick = () => new Promise(r => setTimeout(r, 0));

describe('UTF-16 surrogate safety', () => {
  const doc = createDocument({ blocks: [paragraph('笑😀脸', { id: 'p1' })] });

  it('rejects text, mark and split offsets inside an emoji', () => {
    // '笑' = 1 unit, '😀' = 2 units: offset 2 is inside the pair.
    for (const op of [
      { op: 'text', target: { blockId: 'p1' }, from: 2, to: 2, insert: [{ text: 'x' }] },
      { op: 'mark', target: { blockId: 'p1' }, from: 0, to: 2, add: { bold: true } },
      { op: 'split', id: 'p1', at: 2, newId: 'p2' },
    ]) {
      const res = applyOps(doc, [op], { registry });
      assert.equal(res.doc, doc, `${op.op} must leave the document untouched`);
      assert.ok(res.problems.some(p => p.code === 'INVALID' && /surrogate/.test(p.message)), `${op.op} reports the split pair`);
    }
  });

  it('accepts offsets on pair boundaries', () => {
    const res = applyOps(doc, [{ op: 'split', id: 'p1', at: 3, newId: 'p2' }], { registry });
    assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
    assert.equal(plainText(res.doc.blocks[0].runs), '笑😀');
    assert.equal(plainText(res.doc.blocks[1].runs), '脸');
  });

  it('rejects negative and inverted ranges', () => {
    const res = applyOps(doc, [{ op: 'text', target: { blockId: 'p1' }, from: 3, to: 1, insert: [] }], { registry });
    assert.ok(res.problems.some(p => p.code === 'INVALID'));
  });
});

describe('Format buttons act where the person is', () => {
  const at = (text, start, end = start) => ({ start, end });
  const show = r => `${r.text.slice(0, r.start)}[${r.text.slice(r.start, r.end)}]${r.text.slice(r.end)}`;

  it('wraps the selection, and the selection stays on the same words', () => {
    assert.equal(show(toggleMarkAt('Jinshu stores documents as JSON', at(0, 14, 23), '**', 'text')), 'Jinshu stores **[documents]** as JSON');
  });

  it('a selection ending in a space marks the word, not the space', () => {
    assert.equal(toggleMarkAt('read this now', at(0, 5, 10), '*', 'text').text, 'read *this* now');
  });

  it('inside a marked span, or selecting it with its marks, takes the mark off', () => {
    assert.equal(show(toggleMarkAt('先读题目，**再看解析**', at(0, 9), '**', '文本')), '先读题目，再看[]解析');
    assert.equal(toggleMarkAt('a **bold** b', at(0, 2, 10), '**', 'x').text, 'a bold b');
    assert.equal(toggleMarkAt('a **bold** b', at(0, 4, 8), '**', 'x').text, 'a bold b');
  });

  it('a caret in a word marks that word and stays put in it', () => {
    assert.equal(show(toggleMarkAt('stores documents as', at(0, 10), '`', 'code')), 'stores `doc[]uments` as');
  });

  it('a word is one in every script written with spaces', () => {
    for (const [text, caret, marked] of [
      ['هذا نص عربي', 6, 'هذا **نص** عربي'],
      ['שלום עולם', 0, '**שלום** עולם'],
      ['한국어 단어', 3, '**한국어** 단어'],
      ['हिन्दी शब्द', 3, '**हिन्दी** शब्द'],
      ['ภาษาไทย 2024 ปี', 10, 'ภาษาไทย **2024** ปี'],
      ['中文한국어', 5, '中文**한국어**'],
    ]) assert.equal(toggleMarkAt(text, at(0, caret), '**', 'text').text, marked);
    assert.match(toggleMarkAt('ภาษาไทย', at(0, 3), '**', 'text').text, /\*\*text\*\*/);
  });

  it('a caret between words, or in CJK text, puts in a selected placeholder to type over', () => {
    assert.equal(show(toggleMarkAt('结论如下：', at(0, 5), '`', '文本')), '结论如下：`[文本]`');
    assert.equal(show(toggleMarkAt('先读题目再看', at(0, 2), '==', '文本')), '先读==[文本]==题目再看');
  });

  it('italic is not taken for half of bold, nor subscript for half of strike', () => {
    assert.deepEqual(marksAt('a **b** c', at(0, 4)), ['**']);
    assert.deepEqual(marksAt('~~gone~~ H~2~O', at(0, 4)), ['~~']);
    assert.deepEqual(marksAt('~~gone~~ H~2~O', at(0, 12)), ['~']);
  });

  it('bold and italic on the same words: each turns on and off by itself', () => {
    const both = toggleMarkAt('a **word** b', at(0, 4, 8), '*', 'x');
    assert.equal(both.text, 'a ***word*** b');
    assert.deepEqual(marksAt(both.text, both), ['**', '*'], 'both show as on');
    assert.equal(toggleMarkAt(both.text, both, '*', 'x').text, 'a **word** b');
    assert.equal(toggleMarkAt(both.text, both, '**', 'x').text, 'a *word* b');
  });

  it('a selection that is only partly bold becomes bold throughout, and then plain again', () => {
    const all = toggleMarkAt('a **b** c', at(0, 0, 9), '**', 'x');
    assert.equal(all.text, '**a b c**');
    assert.equal(toggleMarkAt(all.text, all, '**', 'x').text, 'a b c');
    assert.deepEqual(marksAt('a **b** c', at(0, 0, 9)), []);
  });

  it('marks part of a word, where the bare delimiters would be text', () => {
    const part = toggleMarkAt('unbelievable', at(0, 2, 7), '**', 'x');
    assert.deepEqual(shorthandToInlines(part.text), [run('un'), run('belie', { bold: true }), run('vable')]);
    assert.equal(part.text.slice(part.start, part.end), 'belie');
    assert.equal(toggleMarkAt(part.text, part, '**', 'x').text, 'unbelievable');
  });

  it('a link keeps the words and their marks, and takes a label only when one is typed', () => {
    const url = 'https://x.dev';
    assert.equal(show(linkAt('see the docs here', at(0, 8, 12), url, '')), 'see the [[docs]](https://x.dev) here');
    assert.equal(show(linkAt('see the docs here', at(0, 8, 12), url, 'manual')), 'see the [[manual]](https://x.dev) here');
    assert.equal(show(linkAt('see ', at(0, 4), url, '')), 'see [https://x.dev](https://x.dev)[]', 'typing goes on after a link put in at the caret');
    assert.deepEqual(shorthandToInlines(linkAt('a **b** c', at(0, 0, 9), url, 'a b c').text), [
      run('a ', { link: url }),
      run('b', { link: url, bold: true }),
      run(' c', { link: url }),
    ]);
    assert.deepEqual(shorthandToInlines(linkAt('x', at(0, 1), url, '[1] *not* italic').text), [run('x'), run('[1] *not* italic', { link: url })]);
  });

  it('a link under the caret is found, changed in place and taken off', () => {
    const text = 'see [the **docs**](https://old.dev) here';
    for (const caret of [5, 12, text.indexOf(' here')]) {
      assert.deepEqual(linkTargetAt(text, at(0, caret)), { label: 'the docs', href: 'https://old.dev' });
    }
    assert.equal(linkAt(text, at(0, 12), 'https://new.dev', 'the docs').text, text.replace('old', 'new'));
    assert.equal(unlinkAt(text, at(0, 12)).text, 'see the **docs** here');
    assert.deepEqual(linkTargetAt(text, at(0, 2)), { label: '' });
  });

  it('completes what a person types as an address, and says why anything else is none', () => {
    for (const [typed, href] of [
      ['example.com', 'https://example.com'], ['www.example.com/a?b#c', 'https://www.example.com/a?b#c'], ['例子.中国/路径', 'https://例子.中国/路径'],
      ['localhost:3000/x', 'http://localhost:3000/x'], ['example.com:8080', 'https://example.com:8080'], ['a.b@mail.example', 'mailto:a.b@mail.example'],
      [' https://x.dev/a b ', 'https://x.dev/a%20b'], ['http://x', 'http://x'], ['tel:+861380000', 'tel:+861380000'], ['mailto:a@b.co', 'mailto:a@b.co'],
    ]) assert.deepEqual(linkAddress(typed), { href }, typed);
    for (const [typed, problem] of [['hello', 'address'], ['https://', 'address'], ['mailto:', 'address'], ['two words', 'address'], ['javascript:alert(1)', 'scheme'], ['file:///etc', 'scheme'], ['lx://other/page', 'app']]) {
      assert.equal(linkAddress(typed).problem, problem, typed);
    }
    assert.deepEqual(linkAddress('lx://other/page', { allowedLxApps: ['other'] }), { href: 'lx://other/page' });
    const hasTarget = id => id === 'intro';
    assert.deepEqual([linkAddress('#intro', { hasTarget }), linkAddress('#gone', { hasTarget })], [{ href: '#intro' }, { problem: 'section' }]);
  });

  it('a pasted address links itself or the selected words; other text, code and a link’s own words take it as text', () => {
    const url = 'https://x.dev/a_b';
    const paste = (text, start, end = start, pasted = url) => pasteLinkAt(text, { start, end }, pasted);
    assert.deepEqual(shorthandToInlines(paste('see ', 4).text), [run('see '), run(url, { link: url })]);
    assert.deepEqual(shorthandToInlines(paste('see docs now', 4, 8).text), [run('see '), run('docs', { link: url }), run(' now')]);
    assert.deepEqual(shorthandToInlines(paste('', 0, 0, 'www.x.dev').text), [run('www.x.dev', { link: 'https://www.x.dev' })]);
    for (const args of [['', 0, 0, 'see https://x.dev'], ['', 0, 0, 'x.dev'], ['`code`', 3], ['[la](https://y.dev)', 2]]) assert.equal(paste(...args), null);
  });

  it('keeps a link to another app as a link while its words are edited', () => {
    const linked = [run('open '), run('it', { link: 'lx://other/page' })];
    assert.deepEqual(shorthandToInlines(inlinesToShorthand(linked)), linked);
  });

  const halves = (text, start, end = start) => splitAt(text, { start, end }).map(runs => inlinesToShorthand(runs));

  it('Enter in the middle of a mark keeps both halves formatted', () => {
    assert.deepEqual(halves('Hello **world** now', 11), ['Hello **wor**', '**ld** now']);
    assert.deepEqual(halves('a ***both*** b', 7), ['a ***bo***', '***th*** b']);
    assert.deepEqual(halves('x **bold** y', 4), ['x ', '**bold** y'], 'at the mark’s start the mark moves whole');
    assert.deepEqual(halves('x **bold** y', 8), ['x **bold**', ' y'], 'at its end it stays whole');
    assert.deepEqual(halves('plain text', 5), ['plain', ' text']);
    assert.deepEqual(halves('**ab** **cd**', 3, 10), ['**a**', '**d**'], 'the selection goes');
  });

  it('Enter inside a link leaves a link on both sides, inside its address or a formula it moves nothing apart', () => {
    assert.deepEqual(halves('[label](https://x.dev) z', 3), ['[la](https://x.dev)', '[bel](https://x.dev) z']);
    assert.deepEqual(halves('[label](https://x.dev) z', 15), ['[label](https://x.dev)', ' z']);
    assert.deepEqual(halves('so $x^2+y$ holds', 6), ['so $x^2+y$', ' holds']);
    assert.deepEqual(halves('a $x+y$ b $c+d$ e', 4, 12), ['a $x+y$', '$c+d$ e'], 'a formula the selection only touches stays');
  });

  it('joining what Enter broke gives the text back, with the caret at the join', () => {
    let seed = 11;
    const rand = n => Math.floor(((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 0x100000000) * n);
    const parts = ['word', 'b c', '中文', ' ', '**', '*', '~~', '~', '++', '==', '^', '`', '$x$', '[l](https://x.dev)', '[', '](https://x.dev)', '\\', '{', '}', '$', '5', '\n'];
    for (let n = 0; n < 1500; n++) {
      const text = Array.from({ length: 1 + rand(12) }, () => parts[rand(parts.length)]).join('');
      const runs = shorthandToInlines(text);
      const [before, after] = splitAt(text, at(0, rand(text.length + 1)));
      const read = half => shorthandToInlines(inlinesToShorthand(half));
      assert.deepEqual([read(before), read(after)], [before, after], JSON.stringify(text));
      assert.deepEqual(normalizeInlines([...before, ...after]), runs, JSON.stringify(text));
      const joined = inlinesToShorthand(runs);
      const caret = offsetPast(before, joined);
      assert.deepEqual(splitAt(joined, at(0, caret))[0], before, JSON.stringify(joined));
    }
  });

  it('round-trips underline, superscript and subscript', () => {
    const src = '水是 H~2~O，面积 m^2^，++重点++';
    const runs = shorthandToInlines(src);
    assert.ok(runs.some(r => r.script === 'sub' && r.text === '2'));
    assert.ok(runs.some(r => r.script === 'super' && r.text === '2'));
    assert.ok(runs.some(r => r.underline && r.text === '重点'));
    assert.equal(inlinesToShorthand(runs), src);
  });
});

describe('Fuzz: parsers never throw on malformed input', () => {
  const alphabet = ['<p>', '</p>', '<b>', '</b>', '<callout tone="x">', '</callout>', '<code', '"', "'", '`', '```', '$', '**', '*', '~~', '==', '[', '](', ')', 'javascript:alert(1)', '../', '\n', 'A', '中', '😀', '<', '>', '&', '&amp;', '<table>', '<tr>', '<td>', '<li>', '<ul>'];

  it('markupToBlocks and shorthandToInlines survive 1500 random strings', () => {
    const rand = rng(20261124);
    for (let i = 0; i < 1500; i++) {
      const len = 1 + Math.floor(rand() * 24);
      let s = '';
      for (let k = 0; k < len; k++) s += alphabet[Math.floor(rand() * alphabet.length)];
      assert.doesNotThrow(() => markupToBlocks(s, { registry }), `markup #${i}: ${JSON.stringify(s)}`);
      assert.doesNotThrow(() => shorthandToInlines(s), `shorthand #${i}: ${JSON.stringify(s)}`);
    }
  });

  it('never lets an unsafe link scheme through the markup parser', () => {
    for (const href of ['javascript:alert(1)', 'JavaScript:alert(1)', ' javascript:x', 'data:text/html,x', 'vbscript:x']) {
      const res = markupToBlocks(`<p><a href="${href}">x</a></p>`, { registry });
      const runs = res.blocks[0]?.runs ?? [];
      assert.ok(!runs.some(r => r.link), `blocked ${href}`);
      assert.equal(plainText(runs), 'x', 'link text is kept');
    }
  });

  it('keeps the text of an unsafe shorthand link so the edit still saves', () => {
    const runs = shorthandToInlines('see [docs](javascript:alert(1)) and [site](https://example.com)');
    assert.ok(!runs.some(r => r.link && /javascript/i.test(r.link)));
    assert.ok(runs.some(r => r.link === 'https://example.com'));
    const doc = createDocument({ blocks: [paragraph(runs, { id: 'p' })] });
    assert.deepEqual(applyOps(doc, [{ op: 'replace', id: 'p', blocks: [paragraph(runs, { id: 'p' })] }], { registry }).problems.filter(p => p.severity === 'error'), []);
  });
});

describe('Concurrent person + agent edits', () => {
  it('rebases agent edits on untouched blocks and refuses stale ones', () => {
    const source = createJinshuSource({
      key: 'c1',
      registry,
      defaultDoc: createDocument({ blocks: [paragraph('Alpha', { id: 'a' }), paragraph('Beta', { id: 'b' })] }),
    });
    const base = source.getState().revision;
    // The person edits block a first.
    const h = applyBatch(source, { batchId: 'h1', origin: person, base, ops: [{ op: 'edit', id: 'a', find: 'Alpha', replace: 'Alpha!' }] });
    assert.deepEqual(h.problems, []);
    // Agent still on the old base: block b is untouched, so it applies.
    const ok = applyBatch(source, { batchId: 'g1', origin: agent, base, ops: [{ op: 'edit', id: 'b', find: 'Beta', replace: 'Beta?' }] });
    assert.deepEqual(ok.problems.filter(p => p.severity === 'error'), []);
    // Agent on the old base touching block a: stale.
    const stale = applyBatch(source, { batchId: 'g2', origin: agent, base, ops: [{ op: 'edit', id: 'a', find: 'Alpha', replace: 'A' }] });
    assert.equal(stale.problems[0].code, 'CHANGED_SINCE');
    const d = source.getState().doc;
    assert.equal(plainText(d.blocks[0].runs), 'Alpha!');
    assert.equal(plainText(d.blocks[1].runs), 'Beta?');
  });

  it('refuses to undo a person batch that the agent later overlapped', () => {
    const source = createJinshuSource({ key: 'c2', registry, defaultDoc: createDocument({ blocks: [paragraph('One', { id: 'a' })] }) });
    const h = applyBatch(source, { batchId: 'h1', origin: person, base: source.getState().revision, ops: [{ op: 'edit', id: 'a', find: 'One', replace: 'Two' }] });
    applyBatch(source, { batchId: 'g1', origin: agent, base: h.revision, ops: [{ op: 'edit', id: 'a', find: 'Two', replace: 'Three' }] });
    const res = source.undo('h1');
    assert.deepEqual([res.status, res.reason, res.changedBy], ['refused', 'changed-since', [agent]]);
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Three');
  });

  it('a pending agent suggestion is outdated once the person edits its block', () => {
    const source = createJinshuSource({ key: 'c3', registry, defaultDoc: createDocument({ blocks: [paragraph('Draft', { id: 'a' })] }) });
    const r0 = source.getState().revision;
    const s = applyBatch(source, { batchId: 'g1', origin: agent, base: r0, mode: 'suggest', ops: [{ op: 'replace', id: 'a', blocks: [paragraph('AI version', { id: 'a' })] }] });
    assert.ok(s.suggestionId);
    applyBatch(source, { batchId: 'h1', origin: person, base: source.getState().revision, ops: [{ op: 'edit', id: 'a', find: 'Draft', replace: 'Mine' }] });
    const sug = suggestionsOf(source).find(x => x.id === s.suggestionId);
    assert.equal(sug?.status, 'outdated');
    assert.equal(source.answerSuggestion(s.suggestionId, 'accept').problems[0].code, 'CHANGED_SINCE');
  });
});

describe('Streaming', () => {
  it('previews the open trailing paragraph as it streams', () => {
    const source = createJinshuSource({ key: 's1', registry, defaultDoc: createDocument({ blocks: [paragraph('x', { id: 'p0' })] }) });
    const st = agentAs(source, agent).stream({ at: { end: 'doc' }, mode: 'direct' });
    const first = st.push('<p id="s1">hel');
    assert.equal(first.blocks.length, 1, 'half-written paragraph is already visible');
    assert.equal(plainText(first.blocks[0].runs), 'hel');
    const second = st.push('lo</p><p>wor');
    assert.equal(second.blocks.length, 2);
    st.push('ld</p>');
    const fin = st.finish();
    assert.deepEqual(fin.problems, []);
    assert.deepEqual(source.getState().doc.blocks.slice(1).map(b => plainText(b.runs)), ['hello', 'world']);
  });

  it('reads markup cut anywhere as it reads the whole, and a finished block once', () => {
    const markup = '<doc title="T" lang="en">\r\n<meta>{"a":1}</meta><h2 id="h">Head</h2>\r\n<!-- note --><p>One <b>two</b><br/> 1 &lt; 2</p>words<divider/>' +
      '<list style="ordered"><li>a</li><li><p>b</p><quote><p>c</p></quote></li></list><code id="c" language="xml">\n```\n<a></code>\n```\n</code>' +
      '<image src="https://x.dev/a.png" alt="a > b"/><p>End</p></doc>';
    const words = blocks => JSON.stringify(blocks, (key, value) => (key === 'id' ? undefined : value));
    const whole = markupToBlocks(markup);
    assert.deepEqual(whole.problems.map(p => [p.severity, p.message.includes('"words"')]), [['warning', true]]);
    for (const size of [1, 2, 3, 7, 50, markup.length]) {
      const reader = new MarkupReader(registry);
      const kept = [];
      for (let at = 0; at < markup.length; at += size) {
        assert.deepEqual(reader.push(markup.slice(at, at + size)), []);
        kept.forEach((block, i) => assert.equal(reader.done[i], block));
        kept.push(...reader.done.slice(kept.length));
        assert.ok(reader.open.length <= 1, 'only the block being written is read again');
      }
      assert.deepEqual(reader.finish(), whole.problems);
      assert.equal(words(reader.done), words(whole.blocks), `in pieces of ${size}`);
    }
  });

  it('a list keeps its items as it grows, and what never closes is a problem at the end', () => {
    const reader = new MarkupReader(registry);
    reader.push('<list><li>a</li>');
    const [first] = reader.open;
    reader.push('<li>b</li></list>');
    assert.deepEqual([reader.done[0].id, reader.done[0].items[0].id], [first.id, first.items[0].id]);
    reader.push('<p>cut <b>off');
    assert.match(reader.finish()[0].message, /Unclosed/);
    assert.match(new MarkupReader(registry).push('</p><p>x</p>')[0].message, /Unexpected closing tag/);
  });
});

describe('Crash-recovery draft', () => {
  it('persists unsaved edits and restores them into a fresh source', async () => {
    const storage = memoryStorage();
    const defaultDoc = createDocument({ blocks: [paragraph('Saved text', { id: 'a' })] });
    const s1 = createJinshuSource({ key: 'd1', registry, defaultDoc, storage });
    applyBatch(s1, { batchId: 'h1', origin: person, base: s1.getState().revision, ops: [{ op: 'edit', id: 'a', find: 'Saved', replace: 'Unsaved' }] });
    await tick();
    assert.ok(storage.map.has('jinshu:draft:d1'), 'draft written to storage');

    const s2 = createJinshuSource({ key: 'd1', registry, defaultDoc, storage, save: async () => ({ status: 'saved', version: 'v2' }) });
    assert.equal(await internals(s2).restoreDraft(), true);
    assert.equal(plainText(s2.getState().doc.blocks[0].runs), 'Unsaved text');

    await s2.save();
    await tick();
    assert.equal(storage.map.has('jinshu:draft:d1'), false, 'draft cleared once saved');
  });
});

describe('Code highlighting tokenizer', () => {
  it('colors keywords, strings, comments, numbers and types', () => {
    const kinds = tokenizeCodeLine('const n: Number = 42; // "x"', 'ts').map(t => t.kind);
    assert.ok(kinds.includes('keyword'));
    assert.ok(kinds.includes('type'));
    assert.ok(kinds.includes('number'));
    assert.equal(kinds[kinds.length - 1], 'comment');
    assert.ok(tokenizeCodeLine("print('hi')  # note", 'python').some(t => t.kind === 'string'));
    assert.ok(tokenizeCodeLine("print('hi')  # note", 'python').some(t => t.kind === 'comment'));
  });

  it('keeps plain text plain and caps the run count', () => {
    assert.deepEqual(tokenizeCodeLine('just words', 'text'), [{ kind: 'plain', text: 'just words' }]);
    const long = Array.from({ length: 200 }, (_, i) => `a${i} = 1;`).join(' ');
    const toks = tokenizeCodeLine(long, 'js', 56);
    assert.ok(toks.length <= 57, `tokens ${toks.length}`);
    assert.equal(toks.map(t => t.text).join(''), long, 'no text lost');
  });
});

describe('Ops for table and container editing', () => {
  it('moves table columns with alignment and rejects deleting the last one', () => {
    const doc = createDocument({ blocks: [table(['A', 'B'], [['1', '2']], { id: 't', align: ['start', 'end'] })] });
    const moved = applyOps(doc, [{ op: 'table-column', id: 't', action: 'move', index: 0, toIndex: 1 }], { registry });
    assert.deepEqual(moved.doc.blocks[0].rows[0].cells.map(c => plainText(c.runs)), ['B', 'A']);
    assert.deepEqual(moved.doc.blocks[0].align, ['end', 'start']);
    const one = applyOps(doc, [{ op: 'table-column', id: 't', action: 'delete', index: 0 }], { registry }).doc;
    const last = applyOps(one, [{ op: 'table-column', id: 't', action: 'delete', index: 0 }], { registry });
    assert.ok(last.problems.some(p => p.code === 'INVALID'));
  });

  it('replaces a multi-paragraph callout body', () => {
    const doc = createDocument({ blocks: [callout('info', [paragraph('one', { id: 'c1' }), paragraph('two', { id: 'c2' })], { id: 'c' })] });
    const res = applyOps(doc, [{ op: 'replace', id: 'c', blocks: [{ ...doc.blocks[0], blocks: [paragraph('one!', { id: 'c1' }), paragraph('two', { id: 'c2' }), paragraph('three', { id: 'c3' })] }] }], { registry });
    assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
    assert.deepEqual(res.doc.blocks[0].blocks.map(b => plainText(b.runs)), ['one!', 'two', 'three']);
  });
});
