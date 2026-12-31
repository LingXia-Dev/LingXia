// What comes with a paste, wherever it is made: text, HTML or files alone, or nothing at all.
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { setLx } from '@lingxia/logic/testing';
import { alive, fileOf, fromMenu, keysOf, middleOf, open, press, seeded, tap } from '../testing/board.mjs';
import { channel, shape } from '../testing/make.mjs';
import { slowly } from '../testing/world.mjs';
import { wordsOfHtml } from '../internal/paste.ts';

const HTML = '<html><head><title>No</title></head><body><!--StartFragment--><p>One &amp; <b>two</b></p><p>Three</p><!--EndFragment--></body></html>';
const PICTURE = { path: 'lx://temp/a.png', name: 'a.png', type: 'image/png', size: 10 };
const CLIPBOARDS = {
  text: { text: 'Words' },
  'text with HTML': { text: 'Words', html: HTML },
  'HTML alone': { text: '', html: HTML },
  'HTML without words': { text: '', html: '<img src="a.png">' },
  'a file alone': { text: '', files: [PICTURE] },
  'a file with HTML that shows it': { text: '', html: '<img src="a.png">', files: [PICTURE] },
  nothing: { text: '' },
};
const WORDS = { text: 'Words', 'text with HTML': 'Words', 'HTML alone': 'One & two\nThree' };
const settled = async screen => { await new Promise(resolve => setTimeout(resolve, 60)); await screen.settle(); };

test('a paste brings its text, else the words of its HTML, else its pictures, and one with none of them changes nothing', async t => {
  setLx({
    media: { imageInfo: async () => ({ width: 40, height: 20, type: 'image/png' }) },
    fs: { file: path => ({ bytes: async () => new TextEncoder().encode(path), base64: async () => Buffer.from(path).toString('base64') }) },
  });
  t.after(() => setLx(undefined));
  for (const [what, clipboard] of Object.entries(CLIPBOARDS)) {
    const words = WORDS[what];
    const pictures = clipboard.files ? ['image'] : [];
    const board = async () => {
      const source = await seeded();
      const screen = await open(source);
      const were = alive(source);
      const added = () => alive(source).filter(({ id }) => !were.some(each => each.id === id)).map(each => (each.type === 'image' ? 'image' : each.originalText));
      return { source, screen, added, isKept: () => were.every(({ id, originalText }) => alive(source).some(each => each.id === id && each.originalText === originalText)) };
    };

    const { source, screen, added, isKept } = await board();
    tap(screen, middleOf(screen, 'login'));
    const keys = keysOf(screen);
    assert.equal(keys.paste(clipboard).prevented, true, what);
    await settled(screen);
    assert.deepEqual([added(), isKept()], [[...(words ? [words] : []), ...pictures], true], `${what}, on the board`);
    await source.close({ force: true });

    const other = await board();
    tap(other.screen, middleOf(other.screen, 'login'), 2);
    await other.screen.settle();
    const label = () => other.screen.getByTestId('board-text');
    const before = label().props.inputValue;
    other.screen.paste(label(), { ...clipboard, selection: { start: 0, end: before.length } });
    await settled(other.screen);
    assert.deepEqual([label().props.inputValue, other.added()], [words ?? before, pictures], `${what}, in a label`);
    other.screen.blur(label());
    await other.screen.settle();

    other.screen.command('Mod+F');
    await other.screen.settle();
    const find = () => other.screen.getByTestId('board-find-words');
    other.screen.type(find(), 'Login');
    other.screen.paste(find(), { ...clipboard, selection: { start: 0, end: 5 } });
    await other.screen.settle();
    assert.equal(find().props.inputValue, (words ?? 'Login').replace('\n', ' '), `${what}, in the search`);
    await other.source.close({ force: true });
  }
});

test('the menu’s Paste takes the picture where there is no text, and what was copied here only when the clipboard cannot be read', async t => {
  const media = { imageInfo: async () => ({ width: 40, height: 20, type: 'image/png' }) };
  const fs = { file: path => ({ stat: async () => ({ size: 10 }), bytes: async () => new TextEncoder().encode(path), base64: async () => btoa(path) }) };
  t.after(() => setLx(undefined));
  const { error } = console;
  console.error = () => {};
  t.after(() => (console.error = error));
  for (const [readText, items, added] of [
    [async () => ({ status: 'ok', text: 'Words' }), [], ['text']],
    [async () => ({ status: 'ok' }), [{ kind: 'image', path: 'lx://temp/shot.png' }], ['image']],
    [async () => ({ status: 'ok' }), [], []],
    [async () => { throw new Error('not allowed'); }, [], ['rectangle', 'text']],
  ]) {
    setLx({ media, fs, clipboard: { readText, read: async () => ({ status: 'ok', items }) } });
    const source = await seeded();
    const screen = await open(source);
    tap(screen, middleOf(screen, 'login'));
    keysOf(screen).copy();
    const count = alive(source).length;
    await fromMenu(screen, [300, 560], 'paste');
    await settled(screen);
    assert.deepEqual(alive(source).slice(count).map(({ type }) => type), added);
    await source.close({ force: true });
  }
});

test('the words of HTML are read as they look', () => {
  for (const [html, words] of [
    ['<div><div>a</div>\n<div>b<br>c</div></div>', 'a\nb\nc'],
    ['<style>p { color: red }</style><p>x &lt;y&gt;&nbsp;z &#8364;&#x1F600; &unknown;</p>', 'x <y> z €😀 &unknown;'],
    ['<table><tr><td>1</td><td>2</td></tr><tr><td>3</td></tr></table>', '1\t2\n3'],
    ['<pre>if (a)\n  b</pre>', 'if (a)\n  b'],
    ['<img src="a.png" alt="A">', ''],
  ]) assert.equal(wordsOfHtml(html), words);
});

test('rows from a spreadsheet become a table and an address gets its link, and one undo leaves the words', async () => {
  const source = await seeded();
  const screen = await open(source);
  const were = new Set(alive(source).map(({ id }) => id));
  const added = () => alive(source).filter(({ id }) => !were.has(id));
  const paste = async text => { keysOf(screen).paste({ text }); await settled(screen); };
  await paste('Name\tDays\r\nDraft\t2\r\nTest\t\r\n');
  const cells = added().filter(({ type }) => type === 'rectangle');
  const words = added().filter(({ type }) => type === 'text');
  assert.deepEqual([cells.length, words.map(({ originalText }) => originalText).sort()], [6, ['2', 'Days', 'Draft', 'Name', 'Test']]);
  assert.ok(words.every(({ containerId }) => cells.some(({ id }) => id === containerId)));
  assert.equal(new Set(cells.map(({ groupIds }) => groupIds.join())).size, 1);
  const [name, days, draft] = cells;
  assert.deepEqual([name.x + name.width, name.y, name.y + name.height], [days.x, days.y, draft.y]);
  assert.deepEqual([...source.getState().selectedIds].sort(), cells.map(({ id }) => id).sort());
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual(added().map(({ originalText }) => originalText), ['Name\tDays\r\nDraft\t2\r\nTest']);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  await paste('https://example.com/a?b=1');
  assert.deepEqual(added().map(({ type, link }) => [type, link]), [['text', 'https://example.com/a?b=1']]);
  await paste('One\ttwo');
  assert.equal(added().at(-1).originalText, 'One\ttwo', 'one line is no table');
  await source.close({ force: true });
});

test('the text of a flowchart becomes shapes joined by arrows, all in sight, and one undo leaves the words', async () => {
  const source = await seeded();
  const screen = await open(source);
  const were = new Set(alive(source).map(({ id }) => id));
  const added = () => alive(source).filter(({ id }) => !were.has(id));
  const text = 'flowchart TD\n  A[Order] --> B{In stock?}\n  B -->|yes| C(Ship)\n  B -. no .-> D[Wait]\n  D --> B';
  const paste = async words => { keysOf(screen).paste({ text: words }); await settled(screen); };
  await paste(text);
  const made = added();
  const of = type => made.filter(each => each.type === type);
  assert.deepEqual([of('rectangle').length, of('diamond').length, of('arrow').length], [3, 1, 4]);
  assert.ok(of('arrow').every(({ startBinding, endBinding }) => startBinding && endBinding));
  assert.deepEqual([...source.getState().selectedIds].sort(), made.filter(({ type }) => type !== 'text').map(({ id }) => id).sort());
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual(added().map(({ originalText }) => originalText), [text]);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  await paste('flowchart TD\n  A --> B\n  what is this?');
  assert.deepEqual(added().map(({ type }) => type), ['text'], 'what it cannot read whole stays as words');
  await source.close({ force: true });
});

test('the text of a sequence diagram becomes participants with their messages, and one undo leaves the words', async () => {
  const source = await seeded();
  const screen = await open(source);
  const were = new Set(alive(source).map(({ id }) => id));
  const added = () => alive(source).filter(({ id }) => !were.has(id));
  const text = 'sequenceDiagram\n  title Sign in\n  actor U as User\n  U->>+S: Password\n  S->>S: Check\n  alt right\n    S-->>-U: Welcome\n  else wrong\n    S--xU: Try again\n  end\n  Note over U,S: Once a day';
  const paste = async words => { keysOf(screen).paste({ text: words }); await settled(screen); };
  await paste(text);
  const made = added();
  const arrows = made.filter(({ type }) => type === 'arrow');
  assert.equal(arrows.length, 4);
  assert.ok(arrows.every(({ startBinding, endBinding }) => startBinding && endBinding));
  const labels = new Set(made.filter(({ containerId }) => containerId).map(({ id }) => id));
  assert.deepEqual([...source.getState().selectedIds].sort(), made.filter(({ id }) => !labels.has(id)).map(({ id }) => id).sort(), 'the title too');
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual(added().map(({ originalText }) => originalText), [text]);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual(added(), []);
  await paste('sequenceDiagram\n  A->>B: Hello\n  loop every day');
  assert.deepEqual(added().map(({ type }) => type), ['text'], 'one that is cut off stays as words');
  await source.close({ force: true });
});

test('a drawing that is dropped as a file goes in where it was dropped, and one that is none is told', async t => {
  const files = { 'lx://temp/a.excalidraw': fileOf([shape('x', 'ellipse', 900, 900, 100, 60), shape('login', 'rectangle', 1100, 900, 80, 60)]), 'lx://temp/b.excalidraw': '{"type":"else"}' };
  setLx({ fs: { file: path => ({ text: async () => files[path] }) } });
  t.after(() => setLx(undefined));
  const source = await seeded();
  const screen = await open(source);
  const were = new Set(alive(source).map(({ id }) => id));
  const drop = async name => { keysOf(screen).paste({ text: '', files: [{ path: `lx://temp/${name}`, name, type: 'application/json', size: 90 }] }); await settled(screen); };
  await drop('a.excalidraw');
  const added = alive(source).filter(({ id }) => !were.has(id));
  assert.deepEqual(added.map(({ type }) => type), ['ellipse', 'rectangle']);
  assert.equal(added[1].x - added[0].x, 200);
  assert.ok(Math.abs(added[0].x) < 900, 'it is where the board is looked at');
  assert.deepEqual([...source.getState().selectedIds].sort(), added.map(({ id }) => id).sort());
  const { error } = console;
  console.error = () => {};
  await drop('b.excalidraw');
  console.error = error;
  assert.ok(screen.queryAll(node => /could not be added/.test(node.text ?? '')).length);
  assert.equal(alive(source).length, were.size + 2);
  await source.close({ force: true });
});

describe('where the system lets no app read its clipboard, the board’s Paste brings', () => {
  const NOTICE = /clipboard|剪贴板/i;
  const setUp = t => {
    const logged = t.mock.method(console, 'error', () => {});
    setLx({ clipboard: { readText: async () => { throw Object.assign(new Error('no'), { code: 'E_PERMISSION_DENIED' }); } } });
    t.after(() => setLx(undefined));
    return logged;
  };
  const at = async (t, way) => {
    const source = await seeded();
    t.after(() => source.close({ force: true }));
    const screen = await open(way ? { serve: (params, channel) => source.serve(params, slowly(channel, way)) } : source);
    const pick = async id => { tap(screen, middleOf(screen, id)); await screen.settle(); };
    const copy = async id => { await pick(id); keysOf(screen).copy(); await screen.settle(); };
    const paste = async () => {
      const were = new Set(alive(source).map(({ id }) => id));
      await fromMenu(screen, [300, 560], 'paste');
      await settled(screen);
      return alive(source).filter(({ id }) => !were.has(id)).map(({ type, originalText }) => originalText ?? type);
    };
    return { source, screen, pick, copy, paste, isTold: () => screen.queryAll(node => NOTICE.test(node.text ?? '')).length > 0 };
  };
  const wordsOf = (source, id) => alive(source).find(each => each.id === `${id}-text`).originalText;

  test('nothing but the reason, until something was copied on any board', async t => {
    const logged = setUp(t);
    const [one, other] = [await at(t), await at(t)];
    // What an earlier test copied is still kept.
    const page = channel();
    one.source.serve({ role: 'editor' }, page);
    page.say({ t: 'keep-clip', name: '', ids: [], isCut: false, isMore: false });
    assert.deepEqual([await other.paste(), other.isTold()], [[], true]);
    await one.copy('login');
    assert.deepEqual([await other.paste(), other.isTold()], [['rectangle', wordsOf(one.source, 'login')], false]);
    await other.copy('session');
    assert.deepEqual(await one.paste(), ['rectangle', wordsOf(one.source, 'session')]);
    assert.equal(logged.mock.callCount(), 0, 'it is no fault');
  });

  test('what was copied last, also when Logic could not be told', async t => {
    setUp(t);
    const way = { isSlow: false, lines: new Set() };
    const board = await at(t, way);
    await board.copy('login');
    for (const line of [...way.lines]) line.cut();
    await board.screen.settle();
    await board.copy('session');
    press(board.screen, 'Connect again');
    await settled(board.screen);
    assert.deepEqual(await board.paste(), ['rectangle', wordsOf(board.source, 'session')]);
  });

  test('no shape copied before the words that are on the clipboard now', async t => {
    setUp(t);
    const board = await at(t);
    await board.copy('login');
    await board.pick('session');
    await fromMenu(board.screen, middleOf(board.screen, 'session'), 'copyWords');
    await board.screen.settle();
    assert.equal(board.screen.clipboard.at(-1).text, wordsOf(board.source, 'session'));
    assert.deepEqual([await board.paste(), board.isTold()], [[], true]);
  });
});
