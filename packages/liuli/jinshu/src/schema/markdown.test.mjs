import { fullBlocks } from '../testing/fullBlocks.mjs';
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  applyOps,
  callout,
  checkDocument,
  codeBlock,
  createDocument,
  details,
  divider,
  documentToMarkdown,
  formatAllows,
  heading,
  image,
  inlineMath,
  inlinesToShorthand,
  list,
  listItem,
  markdownToBlocks,
  markdownToDocument,
  mathBlock,
  normalizeDocument,
  normalizeInlines,
  paragraph,
  quote,
  run,
  shorthandToInlines,
  table,
  tableRow,
  video,
  plainText,
} from './internal.ts';
import { trimLineEdges } from './inlineMarkdown.ts';

const formatErrors = problems => problems.filter(p => p.severity === 'error' && p.code === 'FORMAT');
const read = (text, previous) => markdownToDocument(text, previous ? { previous } : undefined);
const write = doc => documentToMarkdown(doc).text;
const md = lines => `${lines.join('\n')}\n`;

const isEmptyParagraph = b => b.type === 'paragraph' && b.runs.length === 0;

/** What Markdown can say of a document: no empty paragraphs, no spaces at line edges, an empty alt as none. */
function markdownForm(doc) {
  const runs = r => trimLineEdges(r);
  const blocks = (list, keepOne) => {
    const mapped = list.map(block);
    const out = mapped.filter(b => !isEmptyParagraph(b));
    return out.length || !keepOne ? out : [mapped.find(isEmptyParagraph) ?? { id: 'p-tmp', type: 'paragraph', runs: [] }];
  };
  const item = it => {
    let next = { ...it, runs: runs(it.runs) };
    const children = it.blocks ? blocks(it.blocks, false) : [];
    // An empty item's first paragraph is read as the item's text.
    if (next.runs.length === 0 && next.checked === undefined && children[0]?.type === 'paragraph') next.runs = children.shift().runs;
    delete next.blocks;
    if (children.length) next = { ...next, blocks: children };
    return next;
  };
  const block = b => {
    switch (b.type) {
      case 'paragraph':
      case 'heading':
        return { ...b, runs: runs(b.runs) };
      case 'quote':
      case 'callout':
        return { ...b, blocks: blocks(b.blocks, true) };
      case 'list':
        return { ...b, items: b.items.map(item) };
      case 'table':
        return { ...b, rows: b.rows.map(r => ({ ...r, cells: r.cells.map(c => ({ ...c, runs: runs(c.runs) })) })) };
      case 'image': {
        if (b.alt !== '') return b;
        const { alt: _alt, ...rest } = b;
        return rest;
      }
      default:
        return b;
    }
  };
  const d = normalizeDocument(doc);
  // Markdown has no title: it is written as a leading heading and read back as one.
  const title = d.title?.replace(/\s+/g, ' ').trim();
  const { title: _t, ...rest } = d;
  return normalizeDocument({ ...rest, blocks: blocks([...(title ? [heading(1, title, { id: 'h-title' })] : []), ...d.blocks], true) });
}

/** doc → text → doc keeps the document as Markdown can say it, ids included, and the text is stable. */
function roundTrip(doc) {
  const want = markdownForm(doc);
  assert.deepEqual(formatErrors(checkDocument(want, { format: 'markdown' })), [], 'the document is in the Markdown profile');
  const out = documentToMarkdown(want);
  assert.deepEqual(out.problems, [], `writes exactly: ${JSON.stringify(out.text)}`);
  const back = read(out.text, want);
  assert.deepEqual(back.doc, want, `via ${JSON.stringify(out.text)}`);
  assert.equal(write(back.doc), out.text, 'text → doc → text is byte-identical');
  return out.text;
}

describe('Markdown blocks, both directions', () => {
  it('writes every allowed block in its plain syntax and reads it back', () => {
    const doc = createDocument({
      title: 'Week 3',
      blocks: [
        heading(2, 'Limits', { id: 'h1' }),
        paragraph([run('A '), run('limit', { bold: true }), run(' is '), run('where', { italic: true }), run(' '), inlineMath('f(x)'), run(' goes.')], { id: 'p1' }),
        quote([paragraph('Quoted', { id: 'p2' })], { id: 'q1' }),
        callout('warning', [paragraph('Careful', { id: 'p3' })], { id: 'c1' }),
        list('bullet', [listItem('one', { id: 'i1', blocks: [list('bullet', [listItem('deep', { id: 'i2' })], { id: 'l2' })] }), listItem('two', { id: 'i3' })], { id: 'l1' }),
        list('ordered', [listItem('first', { id: 'i4' }), listItem('second', { id: 'i5' })], { start: 3, id: 'l3' }),
        list('task', [listItem('todo', { id: 'i6', checked: false }), listItem('done', { id: 'i7', checked: true })], { id: 'l4' }),
        codeBlock('let a = 1;\n', { language: 'js', id: 'k1' }),
        mathBlock('\\int_0^1 x\\,dx', { id: 'm1' }),
        table(tableRow(['x', 'f(x)'], { id: 'r1' }), [tableRow(['1', '2'], { id: 'r2' })], { id: 't1', align: ['start', 'end'] }),
        divider({ id: 'd1' }),
        image('img/graph.png', { alt: 'A graph', id: 'g1' }),
      ],
    });
    const text = roundTrip(doc);
    assert.equal(
      text,
      md([
        '# Week 3',
        '',
        '## Limits',
        '',
        'A **limit** is *where* $f(x)$ goes.',
        '',
        '> Quoted',
        '',
        '> [!WARNING]',
        '> Careful',
        '',
        '- one',
        '  - deep',
        '- two',
        '',
        '3. first',
        '4. second',
        '',
        '- [ ] todo',
        '- [x] done',
        '',
        '```js',
        'let a = 1;',
        '',
        '```',
        '',
        '$$',
        '\\int_0^1 x\\,dx',
        '$$',
        '',
        '| x | f(x) |',
        '| :-- | --: |',
        '| 1 | 2 |',
        '',
        '---',
        '',
        '![A graph](img/graph.png)',
      ]),
    );
  });

  it('reads setext headings, nested quotes, ~~~ and indented code, ```math, autolinks and references', () => {
    const { doc, problems } = read(
      md([
        'Title',
        '=====',
        '',
        'Sub',
        '---',
        '',
        '> outer',
        '> > inner',
        '',
        '~~~py',
        'x = 1',
        '   ~~~',
        '',
        '    indented',
        '',
        '  ```js',
        '    in',
        ' out',
        '  ```',
        '',
        '[pad]( https://p.example\t"P" )',
        '',
        '```math',
        'a^2',
        '```',
        '',
        'See <https://a.example>, www.b.example and [ref][r].',
        '',
        '[r]: https://r.example "Ref"  ',
        '',
        'A&#66;C&#0;D',
      ]),
    );
    assert.equal(doc.title, undefined);
    assert.deepEqual([doc.blocks[0].type, doc.blocks[0].level, doc.blocks[0].runs], ['heading', 1, [{ text: 'Title' }]]);
    doc.blocks.shift();
    assert.equal(doc.blocks[0].type, 'heading');
    assert.equal(doc.blocks[0].level, 2);
    assert.equal(doc.blocks[1].blocks[1].type, 'quote');
    assert.deepEqual([doc.blocks[2].language, doc.blocks[2].code], ['py', 'x = 1']);
    assert.deepEqual([doc.blocks[3].language, doc.blocks[3].code], ['text', 'indented']);
    assert.equal(doc.blocks[4].code, '  in\nout', 'a fence set in takes its own indent off each line');
    assert.deepEqual(doc.blocks[5].runs, [{ text: 'pad', link: 'https://p.example' }]);
    assert.deepEqual([doc.blocks[6].type, doc.blocks[6].latex], ['math', 'a^2']);
    const links = doc.blocks[7].runs.filter(r => r.link).map(r => [r.text, r.link]);
    assert.deepEqual(links, [['https://a.example', 'https://a.example'], ['www.b.example', 'http://www.b.example'], ['ref', 'https://r.example']]);
    assert.ok(problems.some(p => p.severity === 'warning' && /title "Ref" is dropped/.test(p.message)));
    assert.equal(doc.blocks.at(-1).runs[0].text, 'ABC\ufffdD', 'a character no text may hold');
  });

  it('keeps lists apart, numbers from start, and keeps empty items', () => {
    roundTrip(createDocument({
      blocks: [
        list('bullet', [listItem('a', { id: 'a' })], { id: 'l1' }),
        list('bullet', [listItem('b', { id: 'b' })], { id: 'l2' }),
        list('ordered', [listItem('c', { id: 'c' })], { start: 0, id: 'l3' }),
        list('ordered', [listItem('d', { id: 'd' })], { start: 7, id: 'l4' }),
        paragraph([], { id: 'e' }),
        list('task', [listItem([], { id: 'f', checked: false }), listItem([], { id: 'g', blocks: [paragraph('x', { id: 'h' })] , checked: true})], { id: 'l5' }),
        paragraph([run('line'), { break: true }, { break: true }, run('after')], { id: 'i' }),
      ],
    }));
    assert.deepEqual(read('-   \n  under a bare mark\n').doc.blocks.map(b => b.items.map(item => item.runs)), [[[{ text: 'under a bare mark' }]]]);
  });

  it('writes an empty document as an empty file and reads one back', () => {
    const empty = createDocument({ blocks: [paragraph([], { id: 'only' })] });
    assert.equal(write(empty), '');
    assert.deepEqual(read('', empty).doc, normalizeDocument(empty));
  });
});

describe('Markdown marks, both directions', () => {
  it('writes bold, italic, strike, code, links, math and breaks', () => {
    const runs = [
      run('b', { bold: true }), run(' '), run('i', { italic: true }), run(' '), run('s', { strike: true }), run(' '),
      run('c', { code: true }), run(' '), run('l', { link: 'https://x.example' }), run(' '), inlineMath('x'),
      { break: true }, run('bi', { bold: true, italic: true }), run('b', { bold: true }),
    ];
    const text = roundTrip(createDocument({ blocks: [paragraph(runs, { id: 'p' })] }));
    assert.equal(text, md(['**b** *i* ~~s~~ `c` [l](https://x.example) $x$\\', '***bi*b**']));
  });

  it('writes a plain URL bare and reads bare URLs as links', () => {
    const text = roundTrip(createDocument({ blocks: [paragraph([run('see '), run('https://x.example/a', { link: 'https://x.example/a' }), run(' now')], { id: 'p' })] }));
    assert.equal(text, md(['see https://x.example/a now']));
    // An address that reads like an entity, or holds an odd parenthesis, is escaped and comes back the same.
    for (const [path, written] of [['?a=1&copy;=2', '?a=1\\&copy;=2'], ['a)b', 'a\\)b'], ['a_(b)', 'a_(b)'], ['a\\b', 'a\\\\b']]) {
      const runs = [run('there', { link: `https://x.example/${path}` })];
      assert.equal(roundTrip(createDocument({ blocks: [paragraph(runs, { id: 'p' })] })), md([`[there](https://x.example/${written})`]));
    }
  });

  it('keeps Chinese text with marks, quotes beside a mark included', () => {
    assert.equal(roundTrip(createDocument({ blocks: [paragraph([run('加粗', { bold: true }), run('文字')], { id: 'p' })] })), md(['**加粗**文字']));
    assert.deepEqual(read('**加粗**文字\n').doc.blocks[0].runs, [{ text: '加粗', bold: true }, { text: '文字' }]);
  });

  // The text is written as it is; only a mark that could not close beside Latin text takes one entity.
  const plainly = (runs, want) => assert.equal(roundTrip(createDocument({ blocks: [paragraph(runs, { id: 'p' })] })), md([want]));
  it('writes CJK text beside a mark that starts or ends with punctuation plainly', () => {
    plainly([run('这是'), run('“引号”', { bold: true }), run('测试')], '这是**“引号”**测试');
    plainly([run('“加粗”', { bold: true }), run('文字')], '**“加粗”**文字');
    plainly([run('他说'), run('「好」', { italic: true }), run('。')], '他说*「好」*。');
    plainly([run('看'), run('(注)', { bold: true }), run('吧')], '看**(注)**吧');
    plainly([run('こんにちは'), run('“世界”', { strike: true }), run('です')], 'こんにちは~~“世界”~~です');
    plainly([run('한국어'), run('"따옴표"', { bold: true }), run('입니다')], '한국어**"따옴표"**입니다');
  });

  it('reads emphasis between CJK text and punctuation as the CJK-friendly amendment does', () => {
    assert.deepEqual(read('这是**“引号”**测试\n').doc.blocks[0].runs, [{ text: '这是' }, { text: '“引号”', bold: true }, { text: '测试' }]);
    assert.deepEqual(read('这是*“引号”*测试\n').doc.blocks[0].runs, [{ text: '这是' }, { text: '“引号”', italic: true }, { text: '测试' }]);
    // Underscores inside a word stay text, CJK or not.
    assert.deepEqual(read('这是__“引号”__测试\n').doc.blocks[0].runs, [{ text: '这是__“引号”__测试' }]);
    // Latin letters keep CommonMark's rule: the run cannot open here.
    assert.deepEqual(read('a**"q"**b\n').doc.blocks[0].runs, [{ text: 'a**"q"**b' }]);
  });

  it('keeps an entity only where Latin text leaves a mark nothing readable', () => {
    plainly([run('word'), run('"q"', { bold: true }), run('word')], 'wor&#100;**"q"**&#119;ord');
    // Mixed: the CJK side is plain, the Latin side takes the one entity.
    plainly([run('这是'), run('“quote”', { bold: true }), run('word')], '这是**“quote”**&#119;ord');
    plainly([run('word'), run('“引号”', { bold: true }), run('测试')], 'wor&#100;**“引号”**测试');
    // Asterisks that are text stay text beside CJK punctuation.
    plainly([run('这是**“引号”**测试')], '这是\\*\\*“引号”\\*\\*测试');
  });
});

describe('Markdown escaping is minimal and exact', () => {
  it('reads amounts in a file as text and formulas as math, and writes both back the same', () => {
    for (const [text, kinds] of [
      ['Tickets are $20 for adults and $10 for kids', ['text']],
      ['From $20-$30', ['text']],
      ['Let $x$ be $n$th', ['text', 'math', 'text', 'math', 'text']],
    ]) {
      const { doc } = markdownToDocument(text);
      const kindsOf = d => d.blocks[0].runs.map(r => ('math' in r ? 'math' : 'text'));
      assert.deepEqual(kindsOf(doc), kinds, text);
      assert.deepEqual(markdownToDocument(documentToMarkdown(doc).text).doc.blocks[0].runs, doc.blocks[0].runs);
    }
  });

  const textOf = s => write(createDocument({ blocks: [paragraph(s, { id: 'p' })] }));
  const cases = [
    ['3*4*5', '3\\*4\\*5'],
    ['a_b_c', 'a_b_c'],
    ['#hashtag', '#hashtag'],
    ['# not a heading', '\\# not a heading'],
    ['1. not a list', '1\\. not a list'],
    ['- not a list', '\\- not a list'],
    ['> not a quote', '\\> not a quote'],
    ['costs $5', 'costs $5'],
    ['$5 and $6', '\\$5 and \\$6'],
    ['a `tick`', 'a \\`tick\\`'],
    ['[2](附录)', '\\[2](附录)'],
    ['C++ and a+b=c', 'C++ and a+b=c'],
    ['www.example.com', 'www\\.example.com'],
    ['<b>', '\\<b>'],
    ['&amp;', '\\&amp;'],
    [' padded ', 'padded'],
    ['[x] box', '\\[x] box'],
    ['---', '\\---'],
    ['50% done.', '50% done.'],
  ];
  for (const [text, want] of cases) {
    it(`${JSON.stringify(text)} → ${JSON.stringify(want)}`, () => {
      assert.equal(textOf(text), `${want}\n`);
      roundTrip(createDocument({ blocks: [paragraph(text, { id: 'p' })] }));
    });
  }

  it('escapes pipes in table cells, code spans included, and keeps CJK cells with marks', () => {
    const doc = createDocument({
      blocks: [
        table(
          tableRow([[run('名称')], [run('值', { bold: true })]], { id: 'r1' }),
          [tableRow([[run('a|b')], [run('x|y', { code: true })]], { id: 'r2' }), tableRow([[run('中文', { italic: true }), run('说明')], []], { id: 'r3' })],
          { id: 't' },
        ),
      ],
    });
    const text = roundTrip(doc);
    assert.equal(text, md(['| 名称 | **值** |', '| --- | --- |', '| a\\|b | `x\\|y` |', '| *中文*说明 |  |']));
  });

  it('chooses a code span fence longer than the backticks inside', () => {
    const text = roundTrip(createDocument({ blocks: [paragraph([run('a ` b', { code: true }), run(' and '), run('`x`', { code: true })], { id: 'p' })] }));
    assert.equal(text, md(['``a ` b`` and `` `x` ``']));
  });

  it('chooses a fence longer than the backticks in a code block', () => {
    const text = roundTrip(createDocument({ blocks: [codeBlock('```js\nx\n```', { language: 'md', id: 'k' })] }));
    assert.equal(text, md(['````md', '```js', 'x', '```', '````']));
  });

  it('reads CRLF line endings', () => {
    const { doc } = read('# T\r\n\r\nline one\\\r\nline two\r\n\r\n- a\r\n- b\r\n');
    assert.deepEqual(doc.blocks[0].runs, [{ text: 'T' }]);
    assert.deepEqual(doc.blocks[1].runs, [{ text: 'line one' }, { break: true }, { text: 'line two' }]);
    assert.equal(doc.blocks[2].items.length, 2);
  });

  it('joins soft-wrapped lines with a space, and Chinese lines without one', () => {
    const { doc } = read('one\ntwo\n\n中文\n文字\n');
    assert.deepEqual(doc.blocks[0].runs, [{ text: 'one two' }]);
    assert.deepEqual(doc.blocks[1].runs, [{ text: '中文文字' }]);
  });
});

describe('Markdown round trip holds for any document in the profile', () => {
  it('300 random documents: doc → text → doc keeps everything, text → doc → text is identical', () => {
    let seed = 20261125;
    const rand = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 0x100000000);
    const pick = arr => arr[Math.floor(rand() * arr.length)];
    const words = ['a', 'b c', '*', '加粗', '“引号”', '2*3', '_x_', '#', '1.', '- ', '[x]', '$', '|', '`', '<a>', '&amp;', '\\', ' ', 'www.a.b', 'https://e.x/y', '😀', '~', '> q'];
    let n = 0;
    const id = p => `${p}${n++}`;
    const runs = ({ breaks = true, cell = false } = {}) => {
      const out = [];
      for (let k = Math.floor(rand() * 5); k > 0; k--) {
        if (breaks && rand() < 0.08) { out.push({ break: true }); continue; }
        if (rand() < 0.08) { out.push(inlineMath(pick(['x', 'a^2', '\\frac{1}{2}']))); continue; }
        const marks = {};
        if (rand() < 0.25) marks.bold = true;
        if (rand() < 0.25) marks.italic = true;
        if (rand() < 0.15) marks.strike = true;
        if (rand() < 0.12) marks.code = true;
        if (rand() < 0.12) marks.link = pick(['https://x.example/a', 'https://x.example/(b)', '#h0']);
        const word = pick(words);
        // A cell cannot hold code with a backslash before a pipe.
        out.push(run(cell && word === '\\' ? '/' : word, Object.keys(marks).length ? marks : undefined));
      }
      return out;
    };
    const itemChild = depth => {
      const r = rand();
      if (r < 0.4) return paragraph(runs(), { id: id('p') });
      if (r < 0.6 && depth < 5) return randomList(depth + 1);
      if (r < 0.8) return codeBlock(pick(['a', '', 'x\n\ny', '```']), { language: pick(['text', 'js']), id: id('k') });
      return image(pick(['a.png', 'https://i.example/b c.png']), { alt: pick([undefined, 'alt', '[x]*y*']), id: id('g') });
    };
    const randomList = depth => {
      const style = pick(['bullet', 'ordered', 'task']);
      const items = [];
      for (let k = 1 + Math.floor(rand() * 3); k > 0; k--) {
        const blocks = rand() < 0.3 ? [itemChild(depth)] : undefined;
        items.push(listItem(runs(), { id: id('i'), ...(style === 'task' ? { checked: rand() < 0.5 } : {}), ...(blocks ? { blocks } : {}) }));
      }
      return list(style, items, { id: id('l'), ...(style === 'ordered' && rand() < 0.5 ? { start: Math.floor(rand() * 20) } : {}) });
    };
    const block = (depth, inQuote) => {
      const r = rand();
      if (r < 0.25) return paragraph(runs(), { id: id('p') });
      if (r < 0.35 && !inQuote) return heading(1 + Math.floor(rand() * 4), normalizeInlines(runs({ breaks: false }), { inHeading: true }), { id: id('h') });
      if (r < 0.42 && depth < 2) return quote([block(depth + 1, true), ...(rand() < 0.5 ? [block(depth + 1, true)] : [])], { id: id('q') });
      if (r < 0.48 && depth < 2) return callout(pick(['info', 'tip', 'warning', 'danger']), [block(depth + 1, false)], { id: id('c') });
      if (r < 0.62) return randomList(1);
      if (r < 0.7) return codeBlock(pick(['x', 'a\n\n  b', '```\ny', '', 'tab\tx']), { language: pick(['text', 'js', 'c++']), id: id('k') });
      if (r < 0.76) return mathBlock(pick(['x', 'a\\\\\nb', '$$', '']), { id: id('m') });
      if (r < 0.86) {
        const cols = 1 + Math.floor(rand() * 3);
        const cells = () => Array.from({ length: cols }, () => runs({ breaks: false, cell: true }));
        const header = cells();
        const body = [tableRow(cells(), { id: id('r') })];
        return table(tableRow(header, { id: id('r') }), body, { id: id('t'), ...(rand() < 0.5 ? { align: Array.from({ length: cols }, () => pick(['start', 'center', 'end'])) } : {}) });
      }
      if (r < 0.92) return divider({ id: id('d') });
      return image('img/x.png', { alt: pick([undefined, 'a picture']), id: id('g') });
    };
    for (let doc = 0; doc < 300; doc++) {
      const blocks = Array.from({ length: 1 + Math.floor(rand() * 6) }, () => block(0, false));
      const title = rand() < 0.3 ? pick(['Title', '# Hash', 'a *b*']) : undefined;
      const meta = rand() < 0.15 ? { frontMatter: pick(['', 'tags: [a]', 'title: x\nn: 1']) } : undefined;
      roundTrip(createDocument({ blocks, ...(title ? { title } : {}), ...(meta ? { meta } : {}) }));
    }
  });
});

describe('Markdown ids', () => {
  const base = createDocument({
    blocks: [paragraph('first', { id: 'p-a' }), paragraph('second', { id: 'p-b' }), list('bullet', [listItem('x', { id: 'li-x' }), listItem('y', { id: 'li-y' })], { id: 'l-1' }), paragraph('third', { id: 'p-c' })],
  });
  const text = write(base);

  it('derives the same valid, unique ids from the same text', () => {
    const a = read(text).doc;
    const b = read(text).doc;
    assert.deepEqual(a, b);
    const ids = [...a.blocks.map(x => x.id), ...a.blocks[2].items.map(i => i.id)];
    assert.ok(ids.every(x => /^[a-z0-9_-]{1,32}$/.test(x)));
    assert.equal(new Set(ids).size, ids.length);
    const twice = read('same\n\nsame\n').doc;
    assert.notEqual(twice.blocks[0].id, twice.blocks[1].id);
  });

  it('keeps previous ids for unchanged blocks, an edited block in place and moved neighbors', () => {
    const edited = text.replace('second', 'second, edited elsewhere').replace('first', 'new paragraph\n\nfirst');
    const { doc } = read(edited, normalizeDocument(base));
    assert.deepEqual(doc.blocks.map(b => b.id).slice(1), ['p-a', 'p-b', 'l-1', 'p-c']);
    assert.notEqual(doc.blocks[0].id, 'p-a');
    assert.deepEqual(doc.blocks[3].items.map(i => i.id), ['li-x', 'li-y']);
    assert.equal(doc.blocks[2].runs[0].text, 'second, edited elsewhere');
    // One new at the front and the last one changed: every one between keeps its own.
    const both = read(`New.\n\n${text.replace('third', 'third, edited')}`, normalizeDocument(base)).doc;
    assert.deepEqual(both.blocks.map(b => b.id).slice(1), ['p-a', 'p-b', 'l-1', 'p-c']);
  });

  it('reads a leading # line as a heading, marks kept, whatever the previous document had', () => {
    const withHeading = normalizeDocument(createDocument({ blocks: [heading(1, 'Intro', { id: 'h-1' }), paragraph('x', { id: 'p-1' })] }));
    const out = write(withHeading);
    assert.equal(out, md(['# Intro', '', 'x']));
    assert.equal(read(out).doc.title, undefined);
    assert.deepEqual(read(out, withHeading).doc, withHeading);
    const titled = normalizeDocument(createDocument({ title: 'Intro', blocks: [paragraph('x', { id: 'p-1' })] }));
    assert.deepEqual(read(out, titled).doc.blocks.map(b => b.type), ['heading', 'paragraph'], 'reading depends on the bytes alone');
    assert.deepEqual(read('# *Some* title\n').doc.blocks[0].runs, [{ text: 'Some', italic: true }, { text: ' title' }]);
  });

  it('promotes a leading heading to the title only when asked, as plain text, saying when marks are dropped', () => {
    const plain = markdownToDocument('# Intro\n\nx\n', { title: 'leading-heading' });
    assert.deepEqual([plain.doc.title, plain.doc.blocks.map(b => b.type), plain.problems], ['Intro', ['paragraph'], []]);
    const marked = markdownToDocument('# *Some* title\n\nx\n', { title: 'leading-heading' });
    assert.equal(marked.doc.title, 'Some title');
    assert.deepEqual(marked.problems.map(p => [p.severity, p.subject?.rule]), [['warning', 'title-marks']]);
    assert.equal(markdownToDocument('## Two\n', { title: 'leading-heading' }).doc.title, undefined, 'only a level-1 heading');
  });

  it('typed over a document with a title, the leading heading is the title but for one that stood below it', () => {
    const previous = createDocument({ title: 'Plan', blocks: [heading(1, 'Intro', { id: 'i' }), paragraph('Goals.', { id: 'g' })] });
    for (const [text, title, blocks] of [
      ['# Plan\n\n# Intro\n\nGoals.\n', 'Plan', ['i Intro', 'g Goals.']],
      ['# Intro\n\nGoals.\n', undefined, ['i Intro', 'g Goals.']],
      ['# Other\n\n# Intro\n\nGoals.\n', 'Other', ['i Intro', 'g Goals.']],
      ['# Plans\n\n# Intros\n\nGoals.\n', 'Plans', ['i Intros', 'g Goals.']],
      ['# Plan\n\nGoals.\n', 'Plan', ['g Goals.']],
    ]) {
      const { doc } = markdownToDocument(text, { previous, title: 'leading-heading' });
      assert.deepEqual([doc.title, doc.blocks.map(b => `${b.id} ${plainText(b.runs)}`)], [title, blocks], text);
    }
  });

  it('round-trips exactly: Markdown → doc → Markdown, and a document in the Markdown profile → Markdown → doc', () => {
    const text = md(['# *Plan* for `Q3`', '', 'Intro.', '', '## Goals', '', '- one', '- two']);
    assert.equal(write(read(text).doc), text);
    const doc = normalizeDocument(createDocument({ blocks: [heading(1, [run('Plan', { italic: true }), run(' for '), run('Q3', { code: true })], { id: 'h-1' }), paragraph('Intro.', { id: 'p-1' })] }));
    assert.deepEqual(read(write(doc), doc).doc, doc);
  });

  it('writes a title as the leading heading, and says Markdown cannot hold it', () => {
    const { text, problems } = documentToMarkdown(createDocument({ title: 'Notes', blocks: [paragraph('x', { id: 'p' })] }));
    assert.equal(text, md(['# Notes', '', 'x']));
    assert.deepEqual(problems.map(p => [p.code, p.subject?.field]), [['FORMAT', 'title']]);
  });

  it('keeps front matter verbatim', () => {
    const src = md(['---', 'tags: [a, b]', 'draft: true', '---', '', '# Note', '', 'body']);
    const { doc } = read(src);
    assert.deepEqual(doc.meta, { frontMatter: 'tags: [a, b]\ndraft: true' });
    assert.equal(write(doc), src);
  });
});

describe('Markdown says what it could not keep', () => {
  const warnings = text => read(text).problems.filter(p => p.severity === 'warning' && p.code === 'FORMAT').map(p => p.message);

  it('warns when reading what Markdown-in-Jinshu cannot hold', () => {
    assert.ok(warnings('<div>x</div>\n').some(m => /Raw HTML is kept as text/.test(m)));
    assert.deepEqual(read('<div>\nx\n</div>\n').doc.blocks[0].runs, [{ text: '<div>' }, { break: true }, { text: 'x' }, { break: true }, { text: '</div>' }]);
    assert.ok(warnings('a <span>b</span>\n').some(m => /Raw HTML/.test(m)));
    assert.ok(warnings('###### six\n').some(m => /level-6 heading is read as level 4/.test(m)));
    assert.ok(warnings('> # h\n').some(m => /heading inside a quote/.test(m)));
    assert.ok(warnings('see ![i](a.png) here\n').some(m => /image inside text/.test(m)));
    assert.ok(warnings('> [!IMPORTANT]\n> x\n').some(m => /no callout tone/.test(m)));
    assert.ok(warnings('> [!NOTE] Title\n> x\n').some(m => /callout title/.test(m)));
    assert.ok(warnings('[2](附录)\n').some(m => /kept as text/.test(m)));
    assert.equal(read('[2](附录)\n').doc.blocks[0].runs[0].text, '[2](附录)', 'an invalid link keeps every character');
  });

  it('a text past the limits is an error, not a document cut short', () => {
    const { problems } = read(`${'x'.repeat(50_001)}\n`);
    assert.deepEqual(problems.map(p => [p.severity, p.subject?.limit]), [['error', 'block-text']]);
  });

  it('checkDocument refuses what the profile does not allow, and applyOps with it', () => {
    const doc = createDocument({
      lang: 'en',
      blocks: [
        paragraph([run('u', { underline: true }), run('h', { highlight: 'warning' })], { id: 'p' }),
        details('More', [paragraph('x', { id: 'p2' })], { id: 'd' }),
        image('a.png', { alt: '', caption: 'c', id: 'g' }),
        image('b.png', { alt: 'two\nlines', id: 'g2' }),
        codeBlock('x', { language: 'js', filename: 'a.js', id: 'k' }),
        table(null, [['a']], { id: 't' }),
        callout('tip', [paragraph('y', { id: 'p3' })], { title: 'Title', id: 'c' }),
      ],
    });
    const errors = formatErrors(checkDocument(doc, { format: 'markdown' }));
    const text = errors.map(e => `${e.id ?? '-'} ${e.message}`).join('\n');
    for (const want of ['- Markdown cannot hold the document\'s "lang".', 'p Markdown cannot hold underline.', 'p Markdown cannot hold highlight.', 'd Markdown cannot hold "details" blocks.', 'g Markdown cannot hold "caption"', 'g2 A Markdown image alt is one line.', 'k Markdown cannot hold "filename"', 't A Markdown table needs a header row', 'c Markdown cannot hold "title"']) {
      assert.ok(text.includes(want), `missing: ${want}\n${text}`);
    }
    assert.ok(!/^g .*alt/m.test(text), 'an empty alt is the same as none');
    assert.deepEqual(formatErrors(checkDocument(doc)), [], 'JSON holds all of it');
    const ok = createDocument({ blocks: [paragraph('x', { id: 'p' })] });
    const res = applyOps(ok, [{ op: 'replace', id: 'p', blocks: [paragraph([run('x', { underline: true })], { id: 'p' })] }], { format: 'markdown' });
    assert.ok(res.problems.some(p => p.code === 'FORMAT' && p.severity === 'error'));
    assert.equal(res.doc, ok, 'the edit is refused');
  });

  it('every word of every block is in the Markdown once, also after the file is read and written again, and what is told as lost is what is not in it', () => {
    for (const { type, block, words } of fullBlocks()) {
      const doc = createDocument({ blocks: [block] });
      const { text, problems } = documentToMarkdown(doc);
      for (const file of [text, documentToMarkdown(markdownToDocument(text).doc).text]) assert.deepEqual(words.filter(([, word]) => file.split(word).length !== 2), [], `${type}: ${file}`);
      const fields = problems.flatMap(({ subject }) => (subject?.field ? [subject.field] : []));
      assert.deepEqual(fields.filter(field => ['title', 'caption', 'filename', 'transcript', 'description', 'poster', 'cover', 'durationMs'].includes(field)), { video: ['poster', 'durationMs'], audio: ['cover', 'durationMs'] }[type] ?? [], type);
    }
  });

  it('documentToMarkdown degrades what it cannot hold and lists each loss', () => {
    const doc = createDocument({
      blocks: [
        details('Summary', [paragraph('body', { id: 'p1' })], { id: 'd' }),
        video('https://v.example/a.mp4', { id: 'v' }),
        paragraph([run('under', { underline: true }), run(' x')], { id: 'p2' }),
      ],
    });
    const out = documentToMarkdown(doc);
    assert.equal(out.text, md(['**Summary**', '', 'body', '', '[https://v.example/a.mp4](https://v.example/a.mp4)', '', 'under x']));
    assert.deepEqual(out.problems.map(p => p.id).sort(), ['d', 'p2', 'v']);
    assert.ok(out.problems.every(p => p.severity === 'error' && p.code === 'FORMAT'));
  });
});

describe('formatAllows', () => {
  it('lets JSON hold everything and Markdown its profile', () => {
    assert.equal(formatAllows('json', { block: 'video' }), true);
    assert.equal(formatAllows('markdown', { block: 'video' }), false);
    assert.equal(formatAllows('markdown', { block: 'callout' }), true);
    assert.equal(formatAllows('markdown', { block: 'callout', field: 'title' }), false);
    assert.equal(formatAllows('markdown', { block: 'image', field: 'alt' }), true);
    assert.equal(formatAllows('markdown', { block: 'image', field: 'caption' }), false);
    assert.equal(formatAllows('markdown', { mark: 'strike' }), true);
    assert.equal(formatAllows('markdown', { mark: 'underline' }), false);
    assert.equal(formatAllows('markdown', { mark: 'atom' }), false);
    assert.equal(formatAllows('markdown', { mark: 'math' }), true);
  });
});

describe('Pasting Markdown', () => {
  it('gives fresh ids and keeps the Jinshu shorthand in JSON documents', () => {
    const blocks = markdownToBlocks('# H\n\n==mark== and ++u++\n\n- a\n- b\n');
    assert.deepEqual(blocks.map(b => b.type), ['heading', 'paragraph', 'list']);
    assert.ok(blocks[1].runs.some(r => r.highlight === 'accent'));
    assert.ok(blocks[1].runs.some(r => r.underline));
    const plain = markdownToBlocks('==mark==\n', { format: 'markdown' });
    assert.deepEqual(plain[0].runs, [{ text: '==mark==' }]);
    assert.notEqual(markdownToBlocks('x\n')[0].id, markdownToBlocks('x\n')[0].id);
  });

  it('shorthand in the markdown dialect writes only what Markdown holds', () => {
    const runs = [run('a', { bold: true }), run('b', { underline: true })];
    assert.equal(inlinesToShorthand(runs, { dialect: 'markdown' }), '**a**b');
    assert.deepEqual(shorthandToInlines('++b++ www.x.com', { dialect: 'markdown' }), [{ text: '++b++ ' }, { text: 'www.x.com', link: 'http://www.x.com' }]);
  });
});

describe('Markdown leaves what it does not need to say', () => {
  it('does not write empty paragraphs or spaces at line edges', () => {
    const doc = createDocument({ blocks: [paragraph([], { id: 'a' }), paragraph(' padded ', { id: 'b' }), paragraph([run('x '), { break: true }, run(' y')], { id: 'c' }), quote([paragraph([], { id: 'd' })], { id: 'q' })] });
    assert.equal(write(doc), md(['padded', '', 'x\\', 'y', '', '>']));
    assert.deepEqual(checkDocument(doc, { format: 'markdown' }).filter(p => p.code === 'FORMAT'), []);
    roundTrip(doc);
  });

  it('writes an empty alt as no alt, without complaint', () => {
    const doc = createDocument({ blocks: [image('a.png', { alt: '', id: 'g' })] });
    assert.deepEqual(documentToMarkdown(doc), { text: md(['![](a.png)']), problems: [] });
  });
});

describe('Markdown task lists', () => {
  it('is a task list only when every item has a box; otherwise the box is the item\'s text', () => {
    const src = md(['- 一', '- [x] 任务']);
    const { doc } = read(src);
    assert.equal(doc.blocks[0].style, 'bullet');
    assert.deepEqual(doc.blocks[0].items.map(i => i.runs), [[{ text: '一' }], [{ text: '[x] 任务' }]]);
    assert.equal(write(doc), src, 'written back without escaping and without new boxes');
    assert.equal(read(md(['- [ ] a', '- [x] b'])).doc.blocks[0].style, 'task');
  });

  it('keeps an empty task item as a bare box', () => {
    const text = roundTrip(createDocument({ blocks: [list('task', [listItem([], { id: 'a', checked: false }), listItem('b', { id: 'b', checked: true })], { id: 'l' })] }));
    assert.equal(text, md(['- [ ]', '- [x] b']));
  });
});

describe('Markdown keeps the bytes of what did not change', () => {
  const sample = [
    '---',
    'title: Notes',
    'tags: [a]',
    '---',
    '# Weekly notes',
    '',
    'This paragraph is hard',
    'wrapped at a narrow',
    'width, as people do.',
    '',
    '| Name | Value |',
    '|:---|---:|',
    '| a  |  1 |',
    '',
    '<div align="center">',
    '  raw html',
    '</div>',
    '',
    '- 一',
    '- [x] 任务',
    '',
    '*   odd   spacing item',
    '*   another',
    '',
    'Setext Heading',
    '--------------',
    '',
    '',
    '[ref]: https://example.com',
    'See [the ref][ref].   ',
    '',
  ].join('\n');

  it('writes an unedited file back byte for byte', () => {
    for (const text of [sample, sample.replace(/\n/g, '\r\n'), `﻿${sample}`, sample.trimEnd(), '', '\n\n', '[r]: https://r.example\n', '&nbsp;\n']) {
      const { doc, original } = read(text);
      assert.equal(documentToMarkdown(doc, { original }).text, text, JSON.stringify(text.slice(0, 30)));
    }
  });

  it('writes any file back byte for byte', () => {
    let seed = 7;
    const rand = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 0x100000000);
    const pick = arr => arr[Math.floor(rand() * arr.length)];
    const lines = ['', '', 'text', 'wrapped\ncontinued', '# H', 'Setext', '===', '---', '- a', '- [x] b', '* c', '1. one', '2) two', '   - indented', '> quote', '> [!NOTE]', '> > deep', '```js', '```', '~~~', '    code', '$$', 'x^2', '| a | b |', '|:---|---:|', '| 1 | 2 |', '<div>', '</div>', '[r]: https://r.example', 'see [r]', '![i](a.png)', '  edge  ', '\ttab', '***', 'a  ', 'b\\', '&nbsp;', '中文', '---\nfm: 1\n---'];
    for (let n = 0; n < 500; n++) {
      const text = Array.from({ length: Math.floor(rand() * 12) }, () => pick(lines)).join(pick(['\n', '\r\n'])) + pick(['', '\n', '\n\n']);
      const { doc, original } = read(text);
      assert.equal(documentToMarkdown(doc, { original }).text, text, JSON.stringify(text));
    }
  });

  it('rewrites only the lines of an edited block', () => {
    const { doc, original } = read(sample);
    const edited = structuredClone(doc);
    const i = edited.blocks.findIndex(b => b.type === 'paragraph');
    edited.blocks[i].runs = [{ text: 'Rewritten.' }];
    const out = documentToMarkdown(edited, { original }).text;
    assert.equal(out, sample.replace('This paragraph is hard\nwrapped at a narrow\nwidth, as people do.', 'Rewritten.'));
    const crlf = read(sample.replace(/\n/g, '\r\n'));
    const e2 = structuredClone(crlf.doc);
    e2.blocks[i].runs = [{ text: 'Rewritten.' }];
    assert.equal(documentToMarkdown(e2, { original: crlf.original }).text, out.replace(/\n/g, '\r\n'), 'keeps the file\'s line endings');
  });

  it('inserts, deletes and moves blocks without disturbing the rest', () => {
    const { doc, original } = read(sample);
    const d = structuredClone(doc);
    const [moved] = d.blocks.splice(0, 1);
    d.blocks.push(moved);
    d.blocks.splice(1, 0, paragraph('New', { id: 'p-new' }), list('bullet', [listItem('x', { id: 'i-new' })], { id: 'l-new' }));
    const out = documentToMarkdown(d, { original }).text;
    assert.ok(out.includes('<div align="center">\n  raw html\n</div>'), 'untouched blocks keep their bytes');
    const strip = x => JSON.stringify(x, (k, v) => (k === 'id' ? undefined : v));
    assert.equal(strip(markdownForm(read(out, { previous: d }).doc)), strip(markdownForm(d)));
  });

  /** The file after `word` was changed. */
  const typeAt = (text, word, next = `${word}z`) => {
    const { doc, original } = read(text);
    const typed = JSON.parse(JSON.stringify(doc.blocks, (key, value) => (typeof value === 'string' && key !== 'id' ? value.replaceAll(word, next) : value)));
    // As a draft keeps it.
    return documentToMarkdown({ ...doc, blocks: typed }, { original: structuredClone(original) });
  };

  it('a letter typed in a file is all that changes in it, whatever stands beside it', () => {
    for (const [what, text] of [
      ['a definition nobody uses, on the line above', '[link]: https://e.org\nHere\n\nText\n'],
      ['one between lists', '[link]: https://e.org\n\n* Here\n\n- Two\n'],
      ['one in a list', '- One\n\n  [site]: https://e.org\n\n- Here\n'],
      ['one in a quote', '> One\n>\n> [site]: https://e.org\n>\n> Here\n'],
      ['one in the same quote of a list', '- > [site]: https://e.org\n  >\n  > Here\n'],
      ['link titles and a cell too many', '| A | B |\n| --- | --- |\n| Here | [b](https://e.org "t") |\n| c | keep | extra |\n'],
      ['an image title in another item', '- One\n\n  ![pic](p.jpg "credit")\n\n- Here\n'],
      ['headings below the fourth level', '##### Five\n\nHere\n\n- One\n\n  ###### Six\n\n- Two\n'],
      ['what a fence says after its language', '```js title="x"\nHere\n```\n'],
      ['other marks, tabs and numbers', '*\tOne\n*\tHere\n\n7) a\n7) b\n\n+   c\n'],
      ['a box in capitals', '- [X] One\n- [ ] Here\n'],
      ['a callout with a title', '> [!WARNING] Title\n> One\n>\n> Here\n'],
      ['spaces at line edges', '  Name  \n\n\nHere\n'],
      ['lines, marks, links by name, escapes and entities', 'One __two__ of\nHere *three* \\* &amp; [text][name]\n  _four_ and [name].  \nEnd\n\n[name]: https://e.org\n'],
      ['spaces before a hard break', 'Here \\\n  and  \nmore\n'],
      ['a mark and a link around it', 'One [two __Here__\nthree][r] and _four_\n\n[r]: https://e.org\n'],
      ['HTML inside text', 'One <kbd>Here</kbd><br>\nand &lt; <!-- note -->\n'],
      ['a wrapped item, with a box', '- [ ] One __two__\n  Here _three_\n- [x] b\n'],
      ['a line further left than its item', '* One __two__\nHere\n* b\n'],
      ['a wrapped quote', '> One __two__\n>Here _three_\nfour\n'],
      ['a quote in an item', '- One\n  > two\n  > Here _three_\n'],
      ['headings of both kinds', '## Here _one_ ##\n\nTwo __three__\nfour\n---\n'],
      ['a heading over two lines', 'Two __three__\nHere\n---\n'],
      ['the width of a table', '| A    |  B |\n|------|---:|\n|  Here | a \\| [b][r] |\n| c    | __d__ |\n\n[r]: https://e.org\n'],
      ['code by indentation, and a formula on one line', '    Here\n    more\n\n$$ x^2 $$\n'],
    ]) {
      const { text: out, problems } = typeAt(text, 'Here');
      assert.equal(out, text.replace('Here', 'Herez'), what);
      assert.deepEqual(problems.filter(p => p.subject?.rule?.startsWith('lines-')), [], what);
    }
  });

  it('a change of words, marks or paragraphs is written where it is, the rest of the text as it was', () => {
    const text = (...runs) => runs.map(run => (typeof run === 'string' ? { text: run } : run));
    const bold = text => ({ text, bold: true });
    const italic = text => ({ text, italic: true });
    const file = 'One **two three** &amp;\nfour _five_ end\n\nSix\n__seven__\n';
    const [five, six] = [italic('five'), text('Six ', bold('seven'))];
    for (const [what, paragraphs, want] of [
      ['words here and there', [text('A ', bold('two 3'), ' & four ', five, ' end.'), six], file.replace('One', 'A').replace('three', '3').replace('end', 'end.')],
      ['a word gone, with its marks', [text('One & four ', five, ' end'), six], file.replace('**two three** ', '')],
      ['a mark taken away', [text('One two three & four ', five, ' end'), six], file.replaceAll('**', '')],
      ['a mark on more', [text(bold('One two three'), ' & four ', five, ' end'), six], file.replace('One **two', '**One two')],
      ['a mark on another word', [text('One ', bold('two three'), ' & ', bold('four'), ' ', five, ' end'), six], file.replace('four', '**four**')],
      ['what Markdown reads as more than itself', [text('One ', bold('two three'), ' & four ', five, ' end *a <b> '), six], file.replace('end', 'end \\*a \\<b>')],
      ['a word gone at the end of a line', [text('One ', bold('two three'), '  four ', five, ' end'), six], file.replace(' &amp;\n', '  ')],
      ['split in two', [text('One ', bold('two')), text(bold('three'), ' & four ', five, ' end'), six], file.replace('two three', 'two**\n\n**three')],
      ['joined into one', [text('One ', bold('two three'), ' & four ', five, ' end, ', ...six)], file.replace('end\n\n', 'end,\n')],
      ['a line that would start a list', [text('One ', bold('two three'), ' & - four ', five, ' end'), text('- Six ', bold('seven'))], file.replace('\nfour', '\n\\- four').replace('Six', '\\- Six')],
    ]) {
      const { doc, original } = read(file);
      const blocks = paragraphs.map((runs, i) => {
        // The one that starts as it did is the same; so is the last, when none was joined to another.
        const was = i === 0 ? doc.blocks[0] : i === paragraphs.length - 1 && /Six/.test(runs[0].text) ? doc.blocks[1] : { type: 'paragraph', id: `new${i}` };
        return { ...was, runs };
      });
      assert.equal(documentToMarkdown({ ...doc, blocks }, { original }).text, want, what);
    }
    for (const [two, one] of [['第一段**文字**\n接着\n\n第二段文字\n还有\n', '第一段**文字**\n接着第二段文字\n还有\n'], ['One\n\ntwo *b*\n', 'Onetwo *b*\n']]) {
      const { doc, original } = read(two);
      const runs = [...doc.blocks[0].runs, ...doc.blocks[1].runs];
      assert.equal(documentToMarkdown({ ...doc, blocks: [{ ...doc.blocks[0], runs }] }, { original }).text, one, 'two joined with no space between, on one line');
    }
    const html = '<div class="a">\n  &lt; **x**\n  <img src="b">\n</div>\n\nEnd\n';
    assert.equal(typeAt(html, 'x**', 'xy**').text, html.replace('x**', 'xy**'), 'raw HTML, while it is that');
    assert.equal(typeAt('See [Here] and [r].\n\n[Here]: https://e.org\n\n[r]: https://e.org/r\n', 'Here').text.split('\n')[0], 'See [Herez][Here] and [r].', 'a link found by its text keeps that as its name');
  });

  it('files of any kinds of Markdown change where they were edited, and keep every line outside a block that was deleted or added', () => {
    // `@` stands for a word of its own.
    const KINDS = [
      '@', '@ wrapped\nover __@__ lines\n  and @', 'One @ [text][r]\nand @ [r] \\* &amp;\n_@_', '@ <kbd>@</kbd><br>\n@ &lt;', '<p align="center">\n  @ <a href="@">&lt;**x**</a>\n</p>', '- @ of\n  __more__ @\n- [r] @\nlazy @', '> @ and\n>_more_ @\nlazy @', '# @', '##### @', '###### @ ###', 'Set\n-----', '**@** and *more* `code`', '[@](https://e.org "credit")', 'See [@][r] and [r]', '[u@]: https://e.org/@ "why"', '[u@]: https://e.org/@\nWords @', "[u@]: <a b>\n't'\n# Head @",
      '- @\n- @', '* @\n* @\n\n  more @\n* @', '+   @\n+   @', '1. @\n2. @\n3. @', '1. @\n1. @\n1. @', '7) @\n8) @', ' - @\n - @\n   - @\n   - @\n - @',
      '- [ ] @\n- [x] @', '* [X] @\n* [ ] @', '- @\n\n  [u@]: https://e.org/@\n\n- @', '- @\n\n  ![pic](p.jpg "credit")\n\n- @', '- @\n\n  ##### Deep\n\n- @', '- @\n\n  ```js title=x\n  a  b\n  ```\n- @', '- @\n  - @\n    1. @\n    2. @\n  - @\n- @', '-\t@\n-\t@', '- @\n\n\n- @',
      '> @\n>\n> @', '>@\n>\n>@', '> @\n>\n> [u@]: https://e.org/@\n>\n> @', '> - @\n> - @\n>\n> @', '> > @\n>\n> @', '> [!TIP]\n> @\n>\n> $y = x^2$', '> [!WARNING] Title\n>\n> @', '> [!note]\n> * @\n> * @', '> ## Head @\n>\n> @',
      '| A | @ |\n| --- | :-: |\n| @ | keep | extra |\n| c | [l](u "credit") |', 'a@ | b\n-|-\n@ | d\ne | f',
      '```js title="x"\n[not]: a def\n@\n```', '~~~\n@\n~~~', '$$\nx_{@}\n$$', '<div align="center">\n  text\n</div>', '***', '- - -', '![a](b.png "t")', '![a](b.png) ![c](d.png)', '<!-- note -->', '&nbsp;', '\\* @ \\_', '中文**@**文字', '[^1]: note @', 'Foo[^1] @',
    ];
    const isList = part => /^ ?(?:[-*+]|\d+[.)])\s+[^-*\s]/.test(part);
    let seed = 20261226;
    const rand = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 0x100000000);
    const pick = arr => arr[Math.floor(rand() * arr.length)];
    let edits = 0;
    for (let n = 0; n < 150; n++) {
      const words = [];
      const parts = Array.from({ length: 1 + Math.floor(rand() * 5) }, (_, part) =>
        pick(KINDS).replace(/@/g, () => { words.push({ word: `w${words.length}w`, part }); return words.at(-1).word; }));
      const eol = pick(['\n', '\n', '\r\n']);
      const text = (pick(['', '', '---\nk: v\n---\n\n', '\n']) + parts.reduce((all, part) => all + pick(['\n\n', '\n\n\n']) + part) + pick(['\n', '', '\n\n'])).replaceAll('\n', eol);
      for (const { word, part } of words) {
        const changed = pick([`${word}z`, 'other words']);
        const { text: out } = typeAt(text, word, changed);
        // A word of a definition is in no block.
        if (out === text) assert.match(text, new RegExp(`\\[u?${word}|^.*\\[u.*${word}`, 'm'));
        else {
          edits += 1;
          assert.equal(out, text.replace(word, changed), `file ${n}: ${word} changed`);
        }

        const { doc, original } = read(text);
        const at = doc.blocks.findIndex(b => JSON.stringify(b).includes(`${word}`));
        // Lists beside each other can be one, or need other marks once they are.
        if (at < 0 || isList(parts[part - 1] ?? '') || isList(parts[part + 1] ?? '')) continue;
        const isDeleted = rand() < 0.5;
        const blocks = isDeleted ? doc.blocks.toSpliced(at, 1) : doc.blocks.toSpliced(at + 1, 0, paragraph('Added.', { id: 'added' }));
        const next = documentToMarkdown({ ...doc, blocks }, { original }).text.split('\n');
        const others = parts.filter((_, i) => !isDeleted || i !== part).join('\n').split('\n').filter(Boolean).map(line => line + eol.slice(0, -1));
        let from = 0;
        for (const line of others) {
          from = next.findIndex((l, i) => i >= from && l.replace(/\r$/, '') === line.replace(/\r$/, '')) + 1;
          assert.ok(from > 0, `${JSON.stringify(text)}\n${isDeleted ? 'without the block' : 'with one after that'} of ${word} lost ${JSON.stringify(line)}:\n${JSON.stringify(next.join('\n'))}`);
        }
      }
    }
    assert.ok(edits > 400, `only ${edits} edits`);
  });

  it('where a file cannot be written over, the lines that would go are put back or named', () => {
    const written = file => {
      const { doc, original } = read(file);
      const [first, ...rest] = doc.blocks;
      return documentToMarkdown({ ...doc, blocks: [{ ...first, runs: [{ text: 'There' }] }, ...rest] }, { original: { text: original.text, segments: [{ kind: 'blocks' }] } });
    };
    const back = written('Here\n\n[site]: https://e.org\n\n- One\n\n  [other]: https://e.org/2\n');
    assert.deepEqual([back.text.match(/There|One|\[site\]: https:\/\/e\.org$|\[other\]: https:\/\/e\.org\/2$/gm).sort(), back.problems], [['One', 'There', '[other]: https://e.org/2', '[site]: https://e.org'], []]);
    const link = '[Link](https://e.org "credit")';
    // Each block is said to stand where the other does.
    const swapped = file => {
      const { doc: { blocks: [first, last] }, original: { text, segments: [a, b] } } = read(file);
      return documentToMarkdown(createDocument({ blocks: [{ ...first, runs: [{ text: 'There' }] }, last] }), { original: { text, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }] } });
    };
    assert.deepEqual(swapped(`Here\n\n${link}\n`).problems.map(p => [p.severity, p.subject]), [['error', { rule: 'lines-lost', lines: [link] }]]);
  });

  it('without a source writes the canonical form', () => {
    const { doc } = read(sample);
    const out = write(doc);
    assert.ok(out.includes('| :-- | --: |') && out.includes('\\<div'));
  });

  it('what is typed in a heading, which shows no bold, is as bold as the text it stands in', () => {
    const typed = (text, ...edits) => {
      const { doc, original } = markdownToDocument(`${text}\n`);
      const ops = edits.map(([from, to, put]) => ({ op: 'text', target: { blockId: doc.blocks[0].id, field: 'runs' }, from, to, insert: [{ text: put }] }));
      return documentToMarkdown(applyOps(doc, ops).doc, { original }).text.trim();
    };
    for (const [text, edits, want] of [
      ['## **Key points**', [[4, 4, 'new ']], '## **Key new points**'],
      ['## **Key points**', [[10, 10, ' '], [11, 11, 'now']], '## **Key points now**'],
      ['## **Key points**', [[0, 3, 'Main']], '## **Main points**'],
      ['## **Note:** read this', [[6, 10, 'see']], '## **Note:** see this'],
      ['## Read **this**', [[5, 5, 'all ']], '## Read all **this**'],
    ]) assert.equal(typed(text, ...edits), want);
    const raised = createDocument({ blocks: [heading(2, [{ text: 'x' }, { text: '10', script: 'super' }, { text: ' is' }], { id: 'h' })] });
    const put = (from, to) => applyOps(raised, [{ op: 'text', target: { blockId: 'h', field: 'runs' }, from, to, insert: [{ text: '7' }] }]).doc.blocks[0].runs.map(({ text, script }) => (script ? `^${text}^` : text)).join('');
    assert.deepEqual([put(2, 2), put(1, 3), put(3, 3)], ['x^170^ is', 'x^7^ is', 'x^10^7 is']);
  });

  it('a table or an alert in a list item, read as paragraphs, stays one in the file when its words are changed', () => {
    const table = ['| **a** x | b \\| c | |', '| :-- | --: | - |', '| `c` | [d](https://a.example "T") | |', '| | e | f |', '| same | x | y |', '| same | x | y |'];
    const alert = ['> [!TIP] Title', '> body', '>', '> - in it'];
    const edited = (part, change) => {
      const file = lines => `- item\n\n${lines.map(line => `  ${line}`).join('\n')}\n- next\n`;
      const { doc, original } = markdownToDocument(file(part));
      const [first, ...rest] = doc.blocks[0].items;
      const { text } = documentToMarkdown({ ...doc, blocks: [{ ...doc.blocks[0], items: [{ ...first, blocks: change(first.blocks) }, ...rest] }] }, { original });
      const [head, tail] = ['- item\n\n', '\n- next\n'];
      assert.ok(text.startsWith(head) && text.endsWith(tail), text);
      return text.slice(head.length, -tail.length).split('\n').map(line => line.slice(2));
    };
    const words = (at, find, put) => blocks => blocks.map((block, i) => (i === at ? { ...block, runs: block.runs.map(run => (run.text ? { ...run, text: run.text.replace(find, put) } : run)) } : block));
    const row = (at, line) => table.map((own, i) => (i === at ? line : own));
    for (const [change, lines] of [
      [words(0, 'a', 'A'), row(0, '| **A** x | b \\| c | |')],
      [words(0, 'b | c', 'b | cc'), row(0, '| **a** x | b \\| cc | |')],
      [words(1, 'd', 'dd'), row(2, '| `c` | [dd](https://a.example "T") | |')],
      [words(2, 'e', ''), row(3, '| |  | f |')],
      [words(4, 'same', 'other'), row(5, '| other | x | y |')],
      // Halfway through typing "x y".
      [words(3, 'x', 'x '), table],
      [blocks => blocks.filter((_, i) => i !== 2), table.filter((_, i) => i !== 3)],
    ]) assert.deepEqual(edited(table, change), lines);
    assert.deepEqual(edited(alert, words(1, 'body', 'words')), ['> [!TIP] Title', '> words', '>', '> - in it']);
  });
});

describe('Jinshu shorthand tones', () => {
  it('reads a space after =={tone} as content and writes it back the same', () => {
    const runs = shorthandToInlines('=={warning} warm!==');
    assert.deepEqual(runs, [{ text: ' warm!', highlight: 'warning' }]);
    assert.equal(inlinesToShorthand(runs), '=={warning} warm!==');
  });
});

describe('An edited Markdown paragraph keeps what Jinshu reads as text', () => {
  const fix = (text, from, to) => {
    const { doc, original } = read(text);
    const d = structuredClone(doc);
    for (const b of d.blocks) if (b.runs) b.runs = b.runs.map(r => ('text' in r ? { ...r, text: r.text.replace(from, to) } : r));
    return documentToMarkdown(d, { original }).text;
  };

  it('an inline image, raw HTML and a footnote reference stay as written', () => {
    assert.equal(fix('Badge ![build](https://ci/badge.svg) and teh text\n', 'teh', 'the'), 'Badge ![build](https://ci/badge.svg) and the text\n');
    assert.equal(fix('Press <kbd>Ctrl</kbd> and teh key<br>next\n', 'teh', 'the'), 'Press <kbd>Ctrl</kbd> and the key<br>next\n');
    assert.equal(fix('See teh note[^1].\n\n[^1]: The note.\n', 'teh', 'the'), 'See the note[^1].\n\n[^1]: The note.\n');
  });

  it('a level 5 or 6 heading keeps its level when edited', () => {
    const out = fix('# T\n\n##### Five\n\n###### Six\n\np\n', /Five|Six/, m => (m === 'Five' ? 'Fünf' : 'Sechs'));
    assert.equal(out, '# T\n\n##### Fünf\n\n###### Sechs\n\np\n');
  });
});

describe('Shorthand keeps a mark on a leading or trailing space', () => {
  it('round-trips marks whose edge is a space', () => {
    for (const runs of [
      [{ text: 'word ', bold: true }, { text: 'next' }],
      [{ text: 'a' }, { text: ' b', bold: true }],
      [{ text: 'Hello ', italic: true }, { text: 'world', bold: true, italic: true }],
      [{ text: ' x ', strike: true }],
    ]) {
      for (const dialect of ['jinshu', 'markdown']) {
        const sh = inlinesToShorthand(runs, { dialect });
        assert.deepEqual(shorthandToInlines(sh, { dialect }), runs, `${dialect}: ${sh}`);
      }
    }
  });
});

it('prose is written as it stands, and what only looks like prose is escaped', () => {
  const written = text => documentToMarkdown({ version: 1, blocks: [{ id: 'p', type: 'paragraph', runs: [{ text }] }] }).text;
  for (const text of ["It's a well-known line, with 3 parts; and a stop.", '一句话，带有标点。', 'Version 2 of it']) assert.equal(written(text), `${text}\n`);
  for (const text of ['See www. for it', '1. not a list', '- nor this', 'a *b* c']) {
    const out = written(text);
    assert.notEqual(out, `${text}\n`);
    assert.deepEqual(markdownToDocument(out).doc.blocks.map(b => [b.type, b.runs]), [['paragraph', [{ text }]]]);
  }
});

it('a block moved to the front of a long text and one changed leave every other id with its own words', () => {
  const parts = Array.from({ length: 1_200 }, (_, i) => `Text ${i} here.\n`);
  const { doc: before } = read(parts.join('\n'));
  const moved = [parts[900], ...parts.filter((_, i) => i !== 900)];
  moved[400] = 'Another.\n';
  const after = read(moved.join('\n'), before).doc;
  const was = new Map(before.blocks.map(b => [b.id, b.runs[0].text]));
  // The moved one may count as new; the one changed keeps its id.
  assert.ok(after.blocks.filter(b => was.get(b.id) === b.runs[0].text).length >= 1_198);
  assert.equal(was.get(after.blocks[400].id), 'Text 399 here.');
});

describe('long input costs what its length does', () => {
  /**
   * How many times more CPU one text takes than sixteen texts of a sixteenth, at their best of five: 1 when only the
   * length counts, 16 when it counts twice. What a pattern tries over and over shows in no count of calls.
   */
  const growth = (make, fn) => {
    const [short, long] = [make(4_000), make(64_000)];
    const cost = (input, times) => {
      const start = process.cpuUsage();
      for (let i = 0; i < times; i++) fn(input);
      const { user, system } = process.cpuUsage(start);
      return user + system;
    };
    cost(short, 16);
    const rounds = [1, 2, 3, 4, 5].map(() => [cost(short, 16), cost(long, 1)]);
    return Math.min(...rounds.map(([, l]) => l)) / Math.min(...rounds.map(([s]) => s));
  };
  const doc = text => ({ version: 1, blocks: [{ id: 'p', type: 'paragraph', runs: [{ text }] }] });

  for (const [name, line] of [['the same paragraph again and again', 'Same.\n\n'], ['lines wrapped by hand', 'a line\n'], ['a quote of them', '> a\n'], ['one long gap', ' ']]) {
    it(`reading ${name}`, () => {
      assert.ok(growth(size => `a${line.repeat(size / line.length)}b`, markdownToBlocks) < 6);
    });
  }

  it('writing a run of asterisks', () => {
    assert.ok(growth(size => doc('*'.repeat(size / 4)), documentToMarkdown) < 6);
  });
});

describe('text without any Markdown', () => {
  it('is written as it stands, and not read back to see that it says the same', () => {
    const { stringify } = JSON;
    const readBack = runs => {
      let count = 0;
      const doc = createDocument({ title: 'T', blocks: [paragraph(runs, { id: 'p' })] });
      JSON.stringify = (...args) => (count++, stringify(...args));
      try {
        documentToMarkdown(doc);
      } finally {
        JSON.stringify = stringify;
      }
      return count;
    };
    const none = readBack([]);
    for (const text of ['Plain words, and more.', '(1.4) A limit: "what it is", at 10:30?', 'And/or 25% – that’s it (so far)!', '第一段（完）。']) assert.equal(readBack([run(text)]), none, text);
    assert.ok(readBack([run('2 * 3 * 4')]) > none);
  });

  it('a quote more than ten deep goes on in the tenth, with a warning', () => {
    const text = `${Array.from({ length: 14 }, (_, i) => `${'> '.repeat(i + 1)}Reply ${i + 1}\n${'> '.repeat(i + 1)}`).join('\n')}\n`;
    const { doc, problems } = markdownToDocument(text);
    let depth = 0;
    let within = doc.blocks;
    while (within.at(-1).type === 'quote') [within, depth] = [within.at(-1).blocks, depth + 1];
    assert.equal(depth, 10);
    assert.deepEqual(within.map(b => b.runs[0].text), ['Reply 10', 'Reply 11', 'Reply 12', 'Reply 13', 'Reply 14']);
    assert.ok(problems.some(p => p.severity === 'warning' && p.about?.rule === 'quote-depth' || /Quotes nest at most 10 deep/.test(p.message)), JSON.stringify(problems));
  });
});
