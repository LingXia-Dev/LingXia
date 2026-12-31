import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { buildSync } from 'esbuild';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const parser = (async () => {
  const dir = mkdtempSync(join(tmpdir(), 'liuli-markdown-'));
  buildSync({ entryPoints: [fileURLToPath(new URL('./parse.ts', import.meta.url))], bundle: true, format: 'esm', outfile: join(dir, 'parse.mjs'), logLevel: 'silent' });
  return import(pathToFileURL(join(dir, 'parse.mjs')).href);
})();

test('inline: marks nest, a link carries its runs, and what is not Markdown stays text', async () => {
  const { parseInline } = await parser;
  assert.deepEqual(parseInline('A **bold _both_** and `code`'), [
    { text: 'A ' }, { text: 'bold ', isStrong: true }, { text: 'both', isStrong: true, isEmphasis: true }, { text: ' and ' }, { text: 'code', isCode: true },
  ]);
  assert.deepEqual(parseInline('[a *link*](https://x.y) <https://a.b>'), [
    { text: 'a ', href: 'https://x.y' }, { text: 'link', href: 'https://x.y', isEmphasis: true }, { text: ' ' }, { text: 'https://a.b', href: 'https://a.b' },
  ]);
  assert.deepEqual(parseInline('snake_case_word 2 * 3 \\*not\\* ~~gone~~'), [{ text: 'snake_case_word 2 * 3 *not* ' }, { text: 'gone', isStruck: true }]);
  assert.deepEqual(parseInline('one\ntwo  \nthree'), [{ text: 'one two\nthree' }], 'a line end is a space; two spaces before it break the line');
  assert.deepEqual(parseInline('`a * b` and ![a photo](p.png)'), [{ text: 'a * b', isCode: true }, { text: ' and a photo' }], 'code is taken as written; an image is its alternative text');
});

test('inline: a bare address or e-mail links itself, without trailing punctuation; never in code or a link\'s own text', async () => {
  const { parseInline } = await parser;
  assert.deepEqual(parseInline('See https://example.com/a?b=1. Or www.example.org, or mail ana@example.com!'), [
    { text: 'See ' }, { text: 'https://example.com/a?b=1', href: 'https://example.com/a?b=1' }, { text: '. Or ' },
    { text: 'www.example.org', href: 'http://www.example.org' }, { text: ', or mail ' },
    { text: 'ana@example.com', href: 'mailto:ana@example.com' }, { text: '!' },
  ]);
  assert.deepEqual(parseInline('`https://a.b` and [www.c.d](https://e.f)'), [
    { text: 'https://a.b', isCode: true }, { text: ' and ' }, { text: 'www.c.d', href: 'https://e.f' },
  ]);
  assert.deepEqual(parseInline('(see https://x.org/wiki/A_(b))'), [{ text: '(see ' }, { text: 'https://x.org/wiki/A_(b)', href: 'https://x.org/wiki/A_(b)' }, { text: ')' }]);
});

test('inline: emphasis pairs as CommonMark does, and a link keeps balanced parentheses in its address', async () => {
  const { parseInline } = await parser;
  assert.deepEqual(parseInline('***x***'), [{ text: 'x', isStrong: true, isEmphasis: true }]);
  assert.deepEqual(parseInline('***a** b*'), [{ text: 'a', isStrong: true, isEmphasis: true }, { text: ' b', isEmphasis: true }]);
  assert.deepEqual(parseInline('2*3*4 and foo__bar__baz'), [{ text: '2' }, { text: '3', isEmphasis: true }, { text: '4 and foo__bar__baz' }]);
  assert.deepEqual(parseInline('**unclosed and *em*'), [{ text: '**unclosed and ' }, { text: 'em', isEmphasis: true }]);
  assert.deepEqual(parseInline('[a](http://x.com/a_(b)) after'), [{ text: 'a', href: 'http://x.com/a_(b)' }, { text: ' after' }]);
  assert.deepEqual(parseInline('**[a](u)** `c`'), [{ text: 'a', href: 'u', isStrong: true }, { text: ' ' }, { text: 'c', isCode: true }]);
});

test('inline: Chinese runs without spaces bold through punctuation; `**Note:**text` closes; word-internal marks stay text', async () => {
  const { parseInline } = await parser;
  const bold = text => ({ text, isStrong: true });
  assert.deepEqual(parseInline('**注意：**请查看'), [bold('注意：'), { text: '请查看' }]);
  assert.deepEqual(parseInline('他说**“你好”**。'), [{ text: '他说' }, bold('“你好”'), { text: '。' }]);
  assert.deepEqual(parseInline('这是**（括号）**内容'), [{ text: '这是' }, bold('（括号）'), { text: '内容' }]);
  assert.deepEqual(parseInline('价格**¥100**起'), [{ text: '价格' }, bold('¥100'), { text: '起' }]);
  assert.deepEqual(parseInline('**点击“确定”**即可'), [bold('点击“确定”'), { text: '即可' }]);
  assert.deepEqual(parseInline('**Note:**text'), [bold('Note:'), { text: 'text' }]);
  assert.deepEqual(parseInline('**加粗**文字'), [bold('加粗'), { text: '文字' }]);
  assert.deepEqual(parseInline('「**粗体**」'), [{ text: '「' }, bold('粗体'), { text: '」' }]);
  assert.deepEqual(parseInline('snake_case and __init__'), [{ text: 'snake_case and ' }, bold('init')]);
  assert.deepEqual(parseInline('a * b * c'), [{ text: 'a * b * c' }]);
  assert.deepEqual(parseInline('www.foo.com/bar_(baz) and first.last+tag@x.co.uk'), [
    { text: 'www.foo.com/bar_(baz)', href: 'http://www.foo.com/bar_(baz)' }, { text: ' and ' }, { text: 'first.last+tag@x.co.uk', href: 'mailto:first.last+tag@x.co.uk' },
  ]);
  assert.deepEqual(parseInline('`code_with_*stars*`'), [{ text: 'code_with_*stars*', isCode: true }]);
});

test('inline: unclosed marks, code fences and trailing parentheses cost linear time', async () => {
  const { parseMarkdown } = await parser;
  // Quadratic scans took seconds on these; a linear pass is a few milliseconds.
  for (const source of ['**a '.repeat(5000), '*a '.repeat(5000), '_a '.repeat(5000), '~~a '.repeat(5000), '`a ``b '.repeat(3000), ' http://a.b' + ')'.repeat(5000)]) {
    const started = performance.now();
    parseMarkdown(source);
    const took = performance.now() - started;
    assert.ok(took < 400, `${JSON.stringify(source.slice(0, 8))}… took ${took.toFixed(0)} ms`);
  }
});

test('blocks: a list interrupts a paragraph only from 1, or with a second item under it; deep nesting reads on as text instead of overflowing', async () => {
  const { parseMarkdown } = await parser;
  assert.deepEqual(parseMarkdown('The year was\n1984. It was cold.').blocks, [{ type: 'paragraph', runs: [{ text: 'The year was 1984. It was cold.' }] }]);
  assert.deepEqual(parseMarkdown('Steps:\n1. one\n2. two').blocks.map(block => block.type), ['paragraph', 'list']);
  assert.deepEqual(parseMarkdown('Total\n2. two\n3. three').blocks.map(block => block.type), ['paragraph', 'list'], 'two numbered lines in a row are a list, whatever the first number');
  let quote = parseMarkdown('>'.repeat(3000) + ' deep').blocks[0];
  let depth = 0;
  for (; quote.type === 'quote'; quote = quote.blocks[0]) depth += 1;
  assert.ok(depth > 8 && depth < 40, `${depth} quotes`);
  assert.equal(quote.type, 'paragraph');
  assert.ok(quote.runs.map(run => run.text).join('').endsWith('> deep'), 'the rest stays as text');
  const nested = parseMarkdown(Array.from({ length: 500 }, (_, i) => ' '.repeat(i * 2) + '- item').join('\n')).blocks;
  assert.equal(nested[0].type, 'list');
});

test('blocks: headings, lists with tasks and nesting, quotes, code, rules and tables', async () => {
  const { parseMarkdown } = await parser;
  const { blocks } = parseMarkdown('# Title\n\nPara one\nstill.\n\n- a\n- [x] done\n  more\n  - nested\n- [ ] todo\n\n3. three\n4. four\n\n> quote\n> more\n\n```ts\nconst a = 1;\n\nb();\n```\n\n---\n\n| A | B |\n|---|--:|\n| 1 | **2** |\n| x \\| y | 4 |\n');
  assert.deepEqual(blocks.map(block => block.type), ['heading', 'paragraph', 'list', 'list', 'quote', 'code', 'rule', 'table']);
  const [, paragraph, bullets, numbers, quote, code, , table] = blocks;
  assert.deepEqual(paragraph.runs, [{ text: 'Para one still.' }]);
  assert.deepEqual(bullets.items.map(item => item.isDone), [undefined, true, false]);
  assert.deepEqual(bullets.items[1].blocks.map(block => block.type), ['paragraph', 'list'], 'an indented list belongs to its item');
  assert.deepEqual([numbers.isOrdered, numbers.start, numbers.items.length], [true, 3, 2]);
  assert.deepEqual(quote.blocks[0].runs, [{ text: 'quote more' }]);
  assert.deepEqual([code.language, code.text], ['ts', 'const a = 1;\n\nb();']);
  assert.deepEqual(table.align, ['start', 'end']);
  assert.deepEqual(table.rows[1][0], [{ text: 'x | y' }], 'an escaped bar stays in its cell');
  assert.deepEqual(parseMarkdown('<b>raw</b> text').blocks, [{ type: 'paragraph', runs: [{ text: '<b>raw</b> text' }] }], 'raw HTML is text');
});

test('Note: headings at their levels, a link the app opens, tasks read by their labels, numbers in their list', async () => {
  const screen = await renderExample('Markdown/Markdown', 'Note');
  const headings = screen.queryAll(node => node.props.role === 'heading');
  assert.deepEqual(headings.map(node => [textOf(node), node.props.headingLevel]), [['Trip to the coast', 2], ['To pack', 3], ['On the way', 3]], '# starts at level 2');
  const links = screen.queryAll(node => node.tag === 'link');
  assert.deepEqual(links.map(textOf), ['ten minutes from the beach', 'www.ferries.example/summer', 'desk@ferries.example'], 'bare addresses link themselves');
  screen.press(links[0]);
  screen.getByText('Opened https://example.com/house');
  screen.press(screen.queryAll(node => node.tag === 'link')[2]);
  screen.getByText('Opened mailto:desk@ferries.example');
  const lists = screen.queryAll(node => node.props.role === 'list');
  assert.deepEqual(lists.map(list => list.children.length), [4, 3]);
  const marks = screen.queryAll(node => node.props.role === 'img');
  assert.deepEqual(marks.map(mark => mark.props.ariaLabel), ['Done', 'Done', 'Not done', 'Not done']);
  assert.deepEqual(lists[1].children.map(item => item.children[0].text), ['1.', '2.', '3.']);
  assert.ok(lists[1].children.every(item => item.children[0].props.ariaHidden === 1), 'the list counts its items itself');
});

test('Reference: code keeps its lines in a sideways scroll, colored by its fence\'s language; the table is a Table read with its headings; without onLinkClick nothing is a link', async () => {
  const screen = await renderExample('Markdown/Markdown', 'Reference');
  const code = screen.queryAll(node => node.tag === 'scroll')[0].children[0];
  assert.deepEqual([code.props.whiteSpace, code.props.fontFamily], ['pre', 'mono']);
  const parts = code.children.map(child => [child.text, child.tag === 'span' ? child.props.color : null]);
  assert.match(parts.map(([text]) => text).join(''), /^const reply = [^\n]+\nif \(reply\.status === 401\) await signIn\(\);$/);
  assert.deepEqual(parts.slice(0, 1), [['const', 'accent']], 'a keyword takes CodeBlock\'s keyword color');
  assert.ok(parts.some(([text, color]) => text === "'/api/notes'" && color === 'chart-5'), 'a string takes the string color');
  const copy = screen.queryAll(node => node.props.ariaLabel === 'Copy');
  assert.equal(copy.length, 1, 'the code block has a copy button');
  screen.press(copy[0]);
  await screen.settle();
  assert.match(screen.clipboard[0].text, /^const reply = [^\n]+\nif \(reply\.status === 401\) await signIn\(\);$/, 'it copies the code as written');
  const grid = screen.queryAll(node => node.props.role === 'grid')[0];
  assert.equal(grid.props.ariaLabel, 'Status, Meaning, Retry');
  const cell = screen.queryAll(node => node.props.role === 'gridcell' && node.props.ariaLabel === 'Retry: after 30 s');
  assert.equal(cell.length, 1);
  const plain = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() { return <page><Markdown source="See [the docs](https://example.com)." /></page>; }
  `);
  assert.equal(plain.queryAll(node => node.tag === 'link').length, 0);
  plain.getByText('See the docs.');
});

test('a task mark is centered on its item\'s first line, in a line box of the item\'s type', async () => {
  const screen = await renderExample('Markdown/Markdown', 'Note');
  const slots = screen.queryAll(node => node.props.role === 'img' || (node.children?.[0]?.tag === 'text' && node.children?.[1]?.props.borderTopWidth === 2));
  assert.ok(slots.length > 0, 'task marks');
  for (const slot of slots) {
    const [ghost, mark] = slot.children;
    assert.deepEqual([slot.props.flexDirection, slot.props.align, slot.props.height], ['row', 'center', undefined]);
    assert.deepEqual([ghost.tag, ghost.text, ghost.props.opacity], ['text', '\u200B', undefined]);
    assert.equal(mark.props.borderTopWidth, 2);
  }
});

test('each block reads in its own direction: English stays left-to-right on a Hebrew page', async () => {
  const screen = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() { return <page dir="rtl"><Markdown source={'# 1. License\\n\\nYou are granted a license.\\n\\nשלום עולם.'} /></page>; }
  `);
  assert.equal(screen.getByText('1. License').props.direction, 'ltr');
  assert.equal(screen.getByText('You are granted a license.').props.direction, 'ltr');
  assert.equal(screen.getByText('שלום עולם.').props.direction, 'rtl');
});

test('a list reads in its own direction too, its markers on the side its text starts', async () => {
  const screen = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() { return <page dir="rtl"><Markdown source={'- Account details\\n- Devices\\n\\nשלום\\n\\n- פריט\\n- עוד'} /></page>; }
  `);
  const [english, hebrew] = screen.queryAll(node => node.props.role === 'list');
  assert.equal(english.props.direction, 'ltr');
  assert.equal(hebrew.props.direction, 'rtl');
});

test('a quote and a note read in their own direction, as a list does', async () => {
  const screen = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() { return <page dir="rtl"><Markdown data-testid="doc" source={'> Terms apply.\\n\\nשלום[^a]\\n\\n[^a]: See the terms.'} /></page>; }
  `);
  const quote = screen.queryAll(node => node.tag === 'view' && node.children.some(child => textOf(child) === 'Terms apply.')).at(-1);
  assert.equal(quote.props.direction, 'ltr');
  const [note] = screen.getByTestId('doc-notes').children;
  assert.equal(note.props.direction, 'ltr');
});

test('Article: footnotes are numbered as first cited, raised in the text and listed at the end; an unknown one stays text', async () => {
  const { parseMarkdown } = await parser;
  const { blocks, notes } = parseMarkdown('B[^b] and A[^a], B again[^b], and [^none].\n\n[^a]: First.\n[^b]: Second,\n  on two lines.');
  assert.deepEqual(blocks[0].runs.filter(run => run.note).map(run => run.note), [1, 2, 1]);
  assert.equal(blocks[0].runs.at(-1).text, ', and [^none].');
  assert.deepEqual(notes.map(note => [note.id, note.number, note.runs.map(run => run.text).join('')]), [['b', 1, 'Second, on two lines.'], ['a', 2, 'First.']]);
  const screen = await renderExample('Markdown/Markdown', 'Article');
  assert.ok(textOf(screen.getByTestId('article')).includes('six¹,'));
  const list = screen.getByTestId('article-notes');
  assert.equal(list.props.ariaLabel, 'Notes');
  assert.deepEqual(list.children.map(textOf), ['1.Earlier in June, when it is light enough by half past four.', '2.Three with a stop for breakfast on the top.']);
});

test('an image alone in its paragraph is drawn at its own size within the text; inline, or once it fails, it reads as its alternative text', async () => {
  const { parseMarkdown } = await parser;
  assert.deepEqual(parseMarkdown('Intro.\n\n![A \\[map\\]](maps/route.png)\n\nSee ![x](x.png) here.').blocks.map(block => block.type), ['paragraph', 'image', 'paragraph']);
  const screen = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() { return <page><Markdown source={'Intro.\\n\\n![The route](maps/route.png)'} /></page>; }
  `);
  const picture = screen.queryAll(node => node.tag === 'image')[0];
  assert.deepEqual([picture.props.imageAlt, picture.props.maxWidthPercent, picture.props.heightAuto], ['The route', 100, 1]);
  screen.image(picture, 'error', 'E_NOT_FOUND');
  assert.equal(screen.queryAll(node => node.tag === 'image').length, 0);
  screen.getByText('The route');
});

test('a failed image is tried again once its source changes; one without alternative text leaves no line behind', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() {
      const src = useLocal('a.png');
      return <page><button data-testid="next" onClick={() => src.set('b.png')}><text>Next</text></button><Markdown data-testid="md" source={'![](' + src.value + ')'} /></page>;
    }
  `);
  const picture = () => screen.queryAll(node => node.tag === 'image')[0];
  screen.image(picture(), 'error', 'E_NOT_FOUND');
  assert.equal(picture(), undefined);
  assert.equal(screen.getByTestId('md').children.length, 0, 'nothing stands in for an image that says nothing');
  await screen.press(screen.getByTestId('next'));
  assert.equal(picture()?.props.src ?? picture()?.props.imageSrc, 'b.png');
});

test('a paragraph of 300 styled runs renders whole', async () => {
  const source = Array.from({ length: 150 }, (_, i) => `**b${i}** _i${i}_`).join(' ');
  const screen = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() { return <page><Markdown source={${JSON.stringify(source)}} data-testid="md" /></page>; }`);
  const [paragraph, ...more] = screen.queryAll(node => node.tag === 'text' && textOf(node).includes('b149'));
  assert.equal(more.length, 0, 'one paragraph');
  assert.ok(textOf(paragraph).startsWith('b0 i0 b1') && textOf(paragraph).endsWith('b149 i149'), textOf(paragraph).slice(0, 40));
  assert.equal(paragraph.children.length, 599, 'the 300 marks and the 299 spaces between, each its own run');
});

test('a heading stands nearer the text it opens than the text above it, and starts its box flush', async () => {
  const render = size => renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() {
      return <page><Markdown size="${size}" source={'# One\\n\\nText\\n\\n## Two\\n\\nText\\n\\n### Three\\n\\nText\\n\\n> # Quoted\\n\\n# Last'} data-testid="md" /></page>;
    }`);
  const spaces = screen => {
    const root = screen.getByTestId('md');
    return screen.queryAll(node => node.props.role === 'heading' && node.parent === root)
      .map(node => [root.props.rowGap ?? root.props.gap, node.props.marginTop ?? 0, node.props.marginBottom ?? 0])
      .map(([gap, top, bottom]) => [gap + top, gap + bottom]);
  };
  const md = spaces(await render('md'));
  assert.deepEqual(md, [[12, 8], [24, 8], [16, 8], [24, 12]], 'the first has nothing above it, the last nothing below');
  const quoted = (await render('md')).getByText('Quoted');
  assert.equal((quoted.props.marginTop ?? 0) + (quoted.props.marginBottom ?? 0), 0);
  for (const [index, [above, below]] of spaces(await render('sm')).entries()) assert.ok(above <= md[index][0] && below <= md[index][1], `${index}`);
});

test('streaming: only the block being written has plain lines, and each settles once the next starts', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Markdown } from '@liulidesign/core/Markdown';
    const written = [
      '# Title',
      '# Title\\n\\nText',
      '# Title\\n\\nText\\n\\n- One\\n- Two',
      '# Title\\n\\nText\\n\\n- One\\n- Two\\n\\n> Quote',
      '# Title\\n\\nText\\n\\n- One\\n- Two\\n\\n> Quote\\n\\n| Head |\\n| --- |\\n| First |\\n| Second |',
    ];
    export function render() {
      const step = useLocal(0);
      return <page>
        <button data-testid="next" onClick={() => step.set(step.value + 1)}><text>Next</text></button>
        <Markdown source={written[Math.min(step.value, written.length - 1)]} streaming={step.value < written.length} />
      </page>;
    }`);
  const wrap = text => { for (let at = screen.getByText(text); at; at = at.parent) if (at.props.textWrap !== undefined) return at.props.textWrap; };
  const settled = { Title: 'balance', Text: 'pretty', One: 'pretty', Two: 'pretty', Quote: 'pretty', First: 'pretty', Second: 'pretty' };
  for (const [shown, growing] of [[1, 'Title'], [2, 'Text'], [4, 'Two'], [5, 'Quote'], [7, 'Second'], [7]]) {
    const texts = Object.keys(settled).slice(0, shown);
    assert.deepEqual(Object.fromEntries(texts.map(text => [text, wrap(text)])), Object.fromEntries(texts.map(text => [text, text === growing ? 'wrap' : settled[text]])), growing ?? 'done');
    await screen.press(screen.getByTestId('next'));
  }
});
