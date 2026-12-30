/**
 * A person at work in the editor, by chance: fields left open, pauses of any length, every kind of command, in both
 * formats and in the Markdown text. A model of the words says after each step what stands where, what one Undo takes
 * back, and that nothing typed is ever told to be kept that is only in a field.
 */
import { wait } from '../testing/clock.mjs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { agentAs, createJinshuSource, serveOn, suggestionsOf } from '../testing/source.mjs';
import { registry, oldBadge, tasks, moveTasks, keepsTicks } from '../testing/tasks.mjs';
import { createRegistry, defineBlock, callout, codeBlock, createDocument, documentToMarkdown, fileBlock, heading, image, list, listItem, markdownToDocument, paragraph, plainText, table } from '../schema/internal.ts';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const PAUSE = 500;
const labelOf = node => node.props.ariaLabel ?? node.props['aria-label'] ?? '';
const page = linked => `import { useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
function Own({ nav }: any) {
  return <view>
    <button data-testid="undo" onClick={() => nav.undo()}><text>{nav.state.canUndo ? 'back' : '-'}</text></button>
    <button data-testid="redo" onClick={() => nav.redo()}><text>{nav.state.canRedo ? 'on' : '-'}</text></button>
  </view>;
}
function Badge({ block, updateAttributes }: any) {
  return <button data-testid="badge" onClick={() => updateAttributes({ note: 'Friday' })}>
    <text>{block.attributes.color + ' ' + (block.attributes.note ?? 'empty')}</text>
  </button>;
}
function Editor() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return actions?.syncDoc ? <view><Own nav={nav} /><JinshuEditor customBlocks={{ 'x-app-badge': Badge }} nav={nav} channel={actions.syncDoc} docKey="w" confirmLeave={false} tools={['find', 'history', 'markdown']} /></view> : <view />;
}
export function render() { return <page><Editor /></page>; }
`;

/** Every text of a document in reading order, and the way to its field. */
const placesOf = doc => [
  { key: 'title', text: doc.title ?? '' },
  ...doc.blocks.flatMap(block => {
    if (block.type === 'list') return block.items.map(item => ({ key: item.id, text: plainText(item.runs), kind: 'item' }));
    if (block.type === 'table') return block.rows.flatMap(row => row.cells.map((cell, i) => ({ key: `${row.id}:${i}`, text: plainText(cell.runs), kind: 'cell' })));
    if (block.type === 'image') return [{ key: block.id, text: '[]', kind: 'image' }, { key: `${block.id}:caption`, text: plainText(block.caption ?? []), kind: 'caption' }];
    if (block.type === 'callout') return [{ key: `${block.id}:tone`, text: block.tone, kind: 'tone' }, ...placesOf({ blocks: block.blocks }).slice(1).map(place => ({ ...place, kind: `held ${place.kind}` }))];
    return [{ key: block.id, text: block.type === 'code' ? block.code : plainText(block.runs), kind: block.type }];
  }),
];
const textsOf = doc => placesOf(doc).map(({ text }) => text);

/** Keep the page mounted while its channel goes away and another one opens. */
async function connected(source) {
  let connect, close, receive;
  const wire = { skipAck: false, typed: 0 };
  const screen = await renderPage(page, { env: desk, channels: { syncDoc(params, channel) {
    channel.onData(msg => {
      if (receive && msg.t === 'typing' && msg.typed) wire.typed++;
      receive?.(msg);
    });
    connect = next => {
      const { promise, resolve } = Promise.withResolvers();
      close = resolve;
      serveOn(next, params, {
        closed: promise,
        send: msg => {
          if (msg.t === 'reject' && wire.delay) wire.release = () => channel.send(msg);
          else if (!wire.skipAck || msg.t !== 'ack') channel.send(msg);
        },
        onData: fn => (receive = fn, () => { receive = undefined; }),
      });
    };
    connect(source);
  } } });
  await screen.settle();
  return Object.assign(wire, { screen, close: () => close(), open: (next = source) => connect(next) });
}

async function session(format, seed, length) {
  const keyboard = seed % 2 === 0;
  let words = 0;
  let state = seed * 7919 + 13;
  const draw = n => ((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % n;
  const pick = of => of[draw(of.length)];
  const isJson = format === 'json';
  let file = { text: '', version: 1 };
  const write = doc => (isJson ? JSON.stringify(doc) : documentToMarkdown(doc).text);
  const read = text => (isJson ? JSON.parse(text) : markdownToDocument(text).doc);
  const first = createDocument({ title: isJson ? 'Plan' : undefined, blocks: [heading(2, 'Report'), paragraph('June'), paragraph('June'), list('bullet', [listItem('ice'), listItem('tea')]), table(['Name', 'Pay', 'Tax'], [['Ann', '0', '0'], ['Ben', '0', '0']]), codeBlock('let'), callout('info', [codeBlock('sea')]), paragraph('End')] });
  file.text = write(first);
  let locked = false;
  const source = createJinshuSource({
    beforeApply: () => locked ? { accept: false, message: 'Locked' } : { accept: true },
    key: 'w', format, registry, saveMode: 'manual',
    load: async () => ({ ...file, version: `${file.version}` }),
    save: async ({ text }) => ({ status: 'saved', version: `${(file = { text, version: file.version + 1 }).version}` }),
    media: { pick: async () => null, upload: async ({ name }) => ({ src: `https://cdn.example/${name}` }) },
    ...(isJson ? { defaultDoc: first } : { defaultText: file.text }), defaultVersion: '1',
  });
  const connection = await connected(source);
  const { screen } = connection;

  const log = [];
  let [now, undo, redo, saved] = [textsOf(source.getState().doc), [], [], undefined];
  saved = now;
  let clock = 0;
  /** The run of typing: its field, when its last letter came, and what Redo had. */
  let run = null;
  const at = what => `${format} seed ${seed}: ${what}\n${log.slice(-12).join('\n')}`;
  const isSame = (a, b) => a.length === b.length && a.every((text, i) => text === b[i]);
  const rest = async ms => {
    log.push(`  rest ${ms}`);
    screen.advance(ms);
    clock += ms;
    await Promise.all([wait(ms), screen.settle()]);
    await screen.settle();
  };
  /** Typed and taken back again: nothing happened. */
  const isNothing = () => run !== null && !run.isIn && isSame(undo.at(-1), now);
  const endRun = () => {
    if (isNothing()) [redo] = [run.redo, undo.pop()];
    run = null;
  };
  const step = next => {
    endRun();
    undo.push(now);
    [now, redo] = [next, []];
  };
  const wrote = (key, next, composing = false) => {
    if (run?.key !== key || (!run.composing && clock - run.at >= PAUSE)) {
      endRun();
      run = { key, redo };
      undo.push(now);
    }
    run.composing = composing;
    [now, redo, run.at] = [next, [], clock];
  };
  const changed = (index, text) => now.map((old, i) => (i === index ? text : old));
  const docTexts = () => textsOf(source.getState().doc);
  /** The editor's button, the page's own through `nav`, or the field command. */
  const turn = async action => {
    const label = action === 'undo' ? 'Undo' : 'Redo';
    const way = pick(['button', 'nav', 'key']);
    log.push(`  by ${way}`);
    if (way === 'key') {
      const target = openField() ?? heldField();
      if (target) {
        // A word still composing is the keyboard's to take back: `composing.test.mjs`.
        if (keyboard && target === openField()) screen.type(target, target.props.inputValue, { composing: false });
        return screen[action](openField() ?? heldField());
      }
      if (screen.command(action === 'undo' ? 'Mod+Z' : 'Mod+Shift+Z')) return;
    }
    if (way === 'nav') screen.press(screen.getByTestId(action));
    else screen.press(byLabel(label));
  };
  const check = async (what, texts = now) => {
    await screen.settle();
    const shown = ['undo', 'redo'].map(id => screen.getByTestId(id).children[0].text !== '-');
    assert.deepEqual(shown, ['Undo', 'Redo'].map(label => byLabel(label) !== undefined), at(`${what}: what nav says of Undo and Redo, and the buttons`));
    const { unsaved, saveStatus } = source.getState();
    if (!isSame(texts, saved)) assert.ok(unsaved !== 'none' && saveStatus !== 'saved', at(`${what}: told as kept, with words that are only in a field (${unsaved}, ${saveStatus})`));
  };
  const isIn = what => assert.deepEqual(docTexts(), now, at(`${what}: what stands in the document`));

  const byLabel = label => screen.queryAll(node => labelOf(node) === label && node.props.enabled !== 0)[0];
  const heldField = () => screen.queryAll(node => node.tag === 'textarea' && /selected$/.test(labelOf(node)))[0];
  const openField = () => screen.queryAll(node => (node.tag === 'textarea' || node.tag === 'input') && /^(Edit |Code$|Caption$|Document title$|List item|Header|Cell|Row )/.test(labelOf(node)))[0];
  /** The place whose field is open, as far as the page left one open. */
  let open = null;
  const goTo = async index => {
    const place = placesOf(source.getState().doc)[index];
    const key = place.key;
    if (['image', 'tone'].includes(place.kind) || (place.kind === 'caption' && !isJson)) return false;
    if (open === key && openField()) return true;
    let button;
    if (key === 'title') button = byLabel('Edit document title') ?? screen.queryAll(node => node.tag === 'button' && labelOf(node).startsWith('Edit title'))[0];
    else if (place.kind.endsWith('code')) {
      const codes = placesOf(source.getState().doc).filter(({ key: id, kind = '' }) => kind.endsWith('code') && (id !== open || !openField()));
      button = screen.queryAll(node => labelOf(node) === 'Edit code')[codes.findIndex(({ key: id }) => id === key)];
    } else if (place.kind === 'caption') {
      const picture = byLabel('Select: Image without a description');
      if (!picture) return false;
      screen.press(picture);
      await screen.settle();
      for (let node = screen.queryAll(each => each.text === (place.text || 'Add a caption'))[0]; node && !button; node = node.parent) if (node.tag === 'button') button = node;
    }
    else if (place.kind === 'item' || place.kind === 'cell') {
      for (let node = screen.queryAll(each => each.text === place.text && now.filter(text => text === place.text).length === 1)[0]; node && !button; node = node.parent) if (node.tag === 'button') button = node;
    } else button = openerOf(screen, key);
    // Its field is open already: a command left the caret in it.
    if (!/^Edit /.test(button ? labelOf(button) : '') && ['paragraph', 'heading'].includes(place.kind)) return (open = openField() ? key : null) !== null;
    if (!button) return false;
    screen.press(button);
    await screen.settle();
    open = openField() ? key : null;
    return open !== null;
  };
  const field = () => openField();
  const valueOf = () => field().props.inputValue ?? '';
  let made = 0;
  const token = () => `K${++made}`;

  // Another window changes the grid while a value is still in the field.
  const inGrid = async () => {
    const { id, rows } = source.getState().doc.blocks.find(block => block.type === 'table');
    const order = [0, 1, 2];
    const columns = [0, 1, 2];
    const row = pick([1, 2]);
    const col = pick([1, 2]);
    const start = placesOf(source.getState().doc).findIndex(place => place.kind === 'cell');
    const cells = now.slice(start, start + 9);
    const tail = now.slice(start + 9);
    const show = () => [...now.slice(0, start), ...order.flatMap(r => columns.map(c => c < 0 ? '' : cells[3 * r + c])), ...tail];
    const value = token();
    screen.press(screen.queryAll(node => labelOf(node).startsWith(`Edit row ${row}, column ${col + 1}`))[0]);
    await screen.settle();
    let away = seed % 2 === 0;
    if (away) await connection.close();
    screen.type(field(), value);
    await screen.settle();
    for (const action of pick([['row', 'move'], ['move', 'row'], ['insert', 'row'], ['row', 'delete']])) {
      const index = action === 'delete' ? 3 - col : 1;
      const op = action === 'row' ? { op: 'table-row', id, action: 'move', rowId: rows[2].id, before: rows[1].id }
        : { op: 'table-column', id, action, index, ...(action === 'move' ? { toIndex: 2 } : {}) };
      log.push(`another window: ${action} while typing ${value} in ${row},${col}`);
      assert.equal(source.apply([op], { by: 'person' }).status, 'applied', at(action));
      if (action === 'row') order.push(...order.splice(1, 1));
      else if (action === 'move') columns.push(...columns.splice(1, 1));
      else if (action === 'delete') columns.splice(index, 1);
      else columns.splice(index, 0, -1);
      step(show());
      if (away) {
        connection.open();
        away = false;
      }
      await screen.settle();
      assert.equal(valueOf(), value, at('the value stayed in the field'));
      assert.equal(labelOf(field()), `Row ${order.indexOf(row)}, column ${columns.indexOf(col) + 1}`, at('the field moved with its cell'));
    }
    screen.key(field(), 'Escape');
    cells[3 * row + col] = value;
    step(show());
    await screen.settle();
    isIn('the value was written where it belongs');
  };
  await inGrid();

  const actions = {
    async type(index) {
      const place = placesOf(source.getState().doc)[index];
      const isPlain = valueOf() === now[index];
      let to = isPlain ? pick([0, now[index].length, draw(now[index].length + 1)]) : pick([0, valueOf().length]);
      // Beside marks the place in the words is known at both ends alone.
      let inWords = isPlain ? to : to === 0 ? 0 : now[index].length;
      const end = keyboard ? ['press', 'open', 'space'][words++ % 3] : 'plain';
      log.push('  keyboard ' + end);
      for (const letter of draw(3) === 0 ? ` ${token()}`.slice(0, 1 + draw(3)) : token()) {
        if (letter === ' ' && (!isPlain || to === 0 || to === valueOf().length)) continue;
        const was = valueOf();
        if (field().props.onSelectionChange) screen.selectText(field(), to, to);
        const composing = keyboard && letter !== ' ';
        screen.type(field(), was.slice(0, to) + letter + was.slice(to), { composing });
        const text = now[index].slice(0, inWords) + letter + now[index].slice(inWords);
        [to, inWords] = [to + 1, inWords + 1];
        wrote(place.key, changed(index, text), composing);
        await check('typing');
        await rest(pick([0, 0, 40, 180, 180, 450, 700]));
      }
      if (!keyboard || !run?.composing) return;
      if (end === 'space' && isPlain && to < valueOf().length) {
        screen.type(field(), valueOf().slice(0, to) + ' ' + valueOf().slice(to), { composing: false });
        wrote(place.key, changed(index, now[index].slice(0, inWords) + ' ' + now[index].slice(inWords)));
      } else if (end === 'press') {
        screen.type(field(), valueOf(), { composing: false });
        run.composing = false;
        run.at = clock;
        screen.blur(field());
        run.isIn = true;
        await screen.settle();
        isIn('left the word');
      }
    },
    async 'type and take back'(index) {
      const { key } = placesOf(source.getState().doc)[index];
      const [was, text] = [valueOf(), now[index]];
      if (field().props.onSelectionChange) screen.selectText(field(), was.length, was.length);
      screen.type(field(), `${was}Z`);
      wrote(key, changed(index, `${text}Z`));
      await check('one letter');
      await rest(pick([0, 60, 300]));
      screen.type(field(), was);
      wrote(key, changed(index, text));
      await rest(pick([0, 60]));
      if (draw(2) === 0) return;
      // Saved as it was, and written in again at once.
      await actions.save();
      await rest(pick([0, 60, 180]));
      if (field()) await actions.type(index);
    },
    async paste(index) {
      const word = token();
      const spaced = pick([word, ' ' + word, word + ' ', ' ' + word + ' ']);
      const isPlain = valueOf() === now[index];
      const to = isPlain ? draw(now[index].length + 1) : valueOf().length;
      // Test separators between words. Markdown trims spaces at a line boundary.
      const left = to ? spaced : spaced.trimStart();
      const v = to === valueOf().length ? left.trimEnd() : left;
      const html = !/code$/.test(placesOf(source.getState().doc)[index].kind) && draw(2) === 0 ? `<b>${word}</b>` : undefined;
      const edge = placesOf(source.getState().doc)[index].kind === 'paragraph' && (seed + to) % 2 === 0;
      const text = edge ? (v.startsWith(' ') ? '\n' : '') + word + (v.endsWith(' ') ? '\r\n' : '') : v;
      screen.paste(field(), { text, ...(html ? { html } : {}), selection: { start: to, end: to } });
      step(changed(index, isPlain ? now[index].slice(0, to) + v + now[index].slice(to) : now[index] + v));
    },
    async bold(index) {
      const { kind } = placesOf(source.getState().doc)[index];
      if (!['paragraph', 'item', 'cell'].includes(kind) || valueOf() !== now[index] || now[index].trim().length < 3) return false;
      screen.selectText(field(), 0, now[index].length);
      screen.key(field(), 'Mod+B', { selection: { start: 0, end: now[index].length } });
      step(now);
    },
    async link(index) {
      const [text, was] = [now[index], valueOf()];
      if (!['paragraph', 'item'].includes(placesOf(source.getState().doc)[index].kind) || was !== text || text.trim() === '' || text !== text.trim()) return false;
      screen.selectText(field(), 0, text.length);
      screen.key(field(), 'Mod+K', { selection: { start: 0, end: text.length } });
      await screen.settle();
      screen.type(byLabel('Link address'), 'https://x.dev/a');
      await screen.settle();
      screen.press(screen.queryAll(node => node.tag === 'button' && labelOf(node) === 'Insert' && node.props.enabled !== 0 && node.children.some(child => child.tag === 'text'))[0]);
      step(now);
    },
    async turn(index) {
      const { kind } = placesOf(source.getState().doc)[index];
      // A heading holds no bold: the page says so.
      if (kind !== 'heading' && (kind !== 'paragraph' || valueOf() !== now[index])) return false;
      screen.key(field(), kind === 'heading' ? 'Mod+0' : pick(['Mod+1', 'Mod+2', 'Mod+3']));
      step(now);
    },
    async 'paste lines'(index) {
      if (placesOf(source.getState().doc)[index].kind !== 'paragraph' || valueOf() !== now[index] || now[index].trim() === '' || now.length > 20) return false;
      const [a, b] = [token(), token()];
      const to = now[index].length;
      screen.paste(field(), { text: `${a}\n\n${b}`, html: `<p>${a}</p><p>${b}</p>`, selection: { start: to, end: to } });
      step([...now.slice(0, index), now[index] + a, b, ...now.slice(index + 1)]);
      open = null;
    },
    async 'mixed paste'(index) {
      const { kind } = placesOf(source.getState().doc)[index];
      if (kind !== 'paragraph' || valueOf() !== now[index] || !now[index]) return false;
      const text = token();
      const to = now[index].length;
      const picture = !now.includes('[]') && draw(2) === 0;
      const separate = picture && seed % 2 === 0;
      const name = text + '.png';
      screen.paste(field(), {
        text, html: separate ? undefined : '<p>' + text + '</p>' + (picture ? '<img src="file:///' + name + '">' : ''),
        files: [{ path: 'lx://temp/' + name, type: 'image/png', name, size: 5 }], selection: { start: to, end: to },
      });
      const next = changed(index, now[index] + text);
      if (picture) next.splice(index + 1, 0, '[]', '');
      step(next);
      open = null;
    },
    async 'code fields'(index) {
      if (!placesOf(source.getState().doc)[index].kind?.endsWith('code')) return false;
      await actions.save();
      endRun();
      const name = isJson && draw(2) === 0 ? 'File name' : 'Language';
      const word = token();
      screen.type(byLabel(name), word);
      await screen.settle();
      screen.blur(byLabel(name));
      await screen.settle();
      screen.type(byLabel('Code'), now[index] + token());
      await screen.settle();
      screen.press(byLabel('Undo'));
      await screen.settle();
      isIn('undo just the code');
      assert.ok(JSON.stringify(source.getState().doc).includes(word), at('the name stays'));
      screen.press(byLabel('Undo'));
      await screen.settle();
      assert.ok(!JSON.stringify(source.getState().doc).includes(word), at('undo the name'));
      if (byLabel('Code')) {
        screen.key(byLabel('Code'), 'Escape');
        await screen.settle();
      }
      open = null;
      // Writing the next letter leaves both undone steps behind.
      assert.ok(await goTo(index));
      screen.type(field(), now[index] + 'x');
      wrote(open, changed(index, now[index] + 'x'));
    },
    async 'refuse typing'(index) {
      if (placesOf(source.getState().doc)[index].kind !== 'paragraph') return false;
      await actions.save();
      endRun();
      const word = 'Refused' + token();
      locked = true;
      screen.type(field(), word);
      await screen.settle();
      if (undo.length && draw(3)) {
        await turn('undo');
        await screen.settle();
      } else {
        const saving = source.save();
        await screen.settle();
        await saving;
        await screen.settle();
      }
      locked = false;
      isIn('refusal');
      if (screen.nodes.some(n => n.text === 'Not saved')) {
        screen.press(byLabel('Dismiss') ?? screen.getByText('Dismiss').parent);
        await screen.settle();
      }
      screen.key(field(), 'Escape');
      open = null;
      await screen.settle();
      assert.notEqual(source.getState().unsaved, 'none', at('refused text is still unsaved'));
      assert.ok(screen.nodes.some(n => n.text === word), at('the refused words can be copied'));
      const copy = screen.getByText('Copy the text');
      screen.press(copy.parent);
      await screen.settle();
      assert.equal(screen.clipboard.at(-1).text, word, at('the refused words'));
      for (const label of ['Discard…', 'Delete permanently']) {
        screen.press(screen.getByText(label).parent);
        await screen.settle();
      }
    },
    async 'markdown with typing'(index) {
      if (placesOf(source.getState().doc)[index].kind !== 'paragraph' || valueOf() !== now[index]) return false;
      const word = token();
      const underline = isJson && draw(2) === 0;
      screen.type(field(), underline ? '++' + word + '++' : word);
      wrote(open, changed(index, word));
      await screen.settle();
      const isHeld = /"(caption|underline)":/.test(JSON.stringify(source.getState().doc));
      assert.equal(!byLabel('Edit as Markdown')?.props.onClick, isHeld, at('whether Markdown is offered'));
      if (isHeld) return;
      screen.press(byLabel('Edit as Markdown'));
      await screen.settle();
      if (underline) {
        assert.ok(!byLabel('Back to blocks'), at('Markdown cannot hold an underline'));
        await actions.save();
        await actions.undo();
      } else {
        assert.ok(field() === undefined && screen.nodes.some(n => n.props.inputValue?.includes(word)), at('the latest typing is in Markdown'));
        screen.press(byLabel('Back to blocks'));
        await screen.settle();
        endRun();
        open = null;
      }
    },
    async picture(index) {
      if (!['paragraph', 'heading'].includes(placesOf(source.getState().doc)[index].kind) || now[index] === '' || now.includes('[]')) return false;
      const name = `${token()}.png`;
      screen.paste(field(), { text: '', files: [{ path: `lx://temp/${name}`, type: 'image/png', name, size: 5 }] });
      step([...now.slice(0, index + 1), '[]', '', ...now.slice(index + 1)]);
      open = null;
    },
    async 'add a row'(index) {
      const places = placesOf(source.getState().doc);
      if (places[index].kind !== 'cell' || now.length > 24) return false;
      screen.press(screen.getByText('Add row').parent);
      const last = places.findLastIndex(({ kind }) => kind === 'cell');
      await screen.settle();
      const { length } = docTexts();
      step([...now.slice(0, last + 1), ...Array(length - now.length).fill(''), ...now.slice(last + 1)]);
      open = null;
    },
    async enter(index) {
      const { kind } = placesOf(source.getState().doc)[index];
      if (!['paragraph', 'heading', 'item'].includes(kind) || valueOf() !== now[index] || now[index].trim() === '') return false;
      const to = 1 + draw(now[index].length);
      if (/\s/.test(now[index].slice(to - 1, to + 1))) return false;
      screen.selectText(field(), to, to);
      screen.key(field(), 'Enter', { selection: { start: to, end: to } });
      step([...now.slice(0, index), now[index].slice(0, to), now[index].slice(to), ...now.slice(index + 1)]);
      open = null;
    },
    async join(index) {
      const places = placesOf(source.getState().doc);
      if (places[index].kind !== 'paragraph' || places[index - 1].kind !== 'paragraph' || now[index].trim() === '' || now[index - 1] === '') return false;
      screen.selectText(field(), 0, 0);
      screen.key(field(), 'Backspace', { selection: { start: 0, end: 0 } });
      step([...now.slice(0, index - 1), now[index - 1] + now[index], ...now.slice(index + 1)]);
      open = null;
    },
    async move(index) {
      const places = placesOf(source.getState().doc);
      if (places[index].kind !== 'paragraph' || !['paragraph', 'heading', 'code'].includes(places[index - 1].kind)) return false;
      screen.command('Mod+Shift+ArrowUp');
      step([...now.slice(0, index - 1), now[index], now[index - 1], ...now.slice(index + 1)]);
    },
    async tone(index) {
      const places = placesOf(source.getState().doc);
      if (places[index].kind !== 'held code') return false;
      const names = { info: 'Info', tip: 'Tip', warning: 'Warning' };
      const at = places.findIndex(({ kind }) => kind === 'tone');
      const next = pick(Object.keys(names).filter(name => name !== now[at]));
      screen.press(byLabel(names[now[at]]));
      await screen.settle();
      screen.press(byLabel(names[next]) ?? screen.getByText(names[next]).parent);
      step(changed(at, next));
    },
    /** By its grip, from any place to any other, whatever field is open meanwhile. */
    async drag() {
      const spans = source.getState().doc.blocks.map(block => placesOf({ blocks: [block] }).length - 1);
      const [from, to] = [draw(spans.length), draw(spans.length)];
      if (from === to) return false;
      let taken = 1;
      const groups = spans.map(span => now.slice(taken, (taken += span)));
      screen.reorder(screen.queryAll(node => node.props.onReorder)[0], from, to);
      groups.splice(to, 0, ...groups.splice(from, 1));
      step([now[0], ...groups.flat()]);
    },
    async duplicate(index) {
      if (placesOf(source.getState().doc)[index].kind !== 'paragraph' || now.length > 24) return false;
      screen.command('Mod+D');
      step([...now.slice(0, index + 1), now[index], ...now.slice(index + 1)]);
      open = null;
    },
    async delete(index) {
      const { kind } = placesOf(source.getState().doc)[index];
      if (!['paragraph', 'code'].includes(kind) || now.length < 10) return false;
      screen.key(field(), 'Escape');
      await screen.settle();
      const held = heldField();
      if (!held) return false;
      screen.key(held, 'Delete');
      step(now.filter((_, i) => i !== index));
      open = null;
    },
    async replace() {
      const word = pick(now.slice(1).flatMap(text => text.match(/[A-Z][a-z]+|K\d+/g) ?? []));
      if (!word) return false;
      const v = token();
      screen.command('Mod+Shift+H');
      await screen.settle();
      // The caret went to the search.
      if (openField()) screen.blur(openField());
      await screen.settle();
      screen.type(byLabel('Find text'), word);
      await screen.settle();
      screen.type(byLabel('Replace with'), v);
      await screen.settle();
      if (!byLabel('Match case').props.ariaPressed) screen.press(byLabel('Match case'));
      await screen.settle();
      screen.press(byLabel('Replace all') ?? screen.getByText('Replace all').parent);
      await screen.settle();
      const next = now.map((text, i) => (i === 0 ? text : text.replaceAll(word, v)));
      step(next);
      screen.press(byLabel('Close find'));
    },
    async 'answer a suggestion'(index) {
      const target = 1 + draw(now.length - 1);
      const place = placesOf(source.getState().doc)[target];
      if (target === index || !['paragraph', 'heading'].includes(place.kind) || place.text === '' || run) return false;
      const v = token();
      const agent = agentAs(source, { kind: 'agent', id: 'helper' });
      agent.read();
      const answer = agent.apply([{ op: 'text', target: { blockId: place.key }, from: place.text.length, to: place.text.length, insert: [{ text: v }] }], { mode: 'suggest' });
      assert.equal(answer.status, 'suggested', at(JSON.stringify(answer)));
      await screen.settle();
      // Words typed while it waits are a step before it.
      if (field()) await actions.type(index);
      screen.press(screen.queryAll(node => node.tag === 'button' && /^Accept/.test(labelOf(node) || node.children?.[0]?.text || ''))[0]);
      await screen.settle();
      assert.equal(suggestionsOf(source).length, 0, at('it is answered'));
      step(changed(target, `${now[target]}${v}`));
    },
    async undo() {
      endRun();
      if (undo.length === 0) return false;
      await turn('undo');
      redo.push(now);
      now = undo.pop();
      open = null;
      await screen.settle();
      isIn('Undo');
    },
    async redo() {
      if ((isNothing() ? run.redo : redo).length === 0) return false;
      endRun();
      await turn('redo');
      undo.push(now);
      now = redo.pop();
      open = null;
      await screen.settle();
      isIn('Redo');
    },
    async save() {
      if (run && !isSame(undo.at(-1), now)) run.isIn = true;
      const saving = source.save();
      await screen.settle();
      assert.equal((await saving).status, 'saved', at('save'));
      await screen.settle();
      isIn('save');
      saved = now;
      // Markdown has no empty paragraph.
      const said = texts => (isJson ? texts : texts.filter(Boolean));
      assert.deepEqual(said(textsOf(read(file.text))), said(now), at('the file'));
    },
    async markdown() {
      // Half the time over a saved text that is typed in, taken back and typed in again at once.
      const plan = draw(2) === 0 ? ['type', 'undo', 'type'] : [];
      if (plan.length > 0) await actions.save();
      const button = byLabel('Edit as Markdown');
      if (!button?.props.onClick) return false;
      endRun();
      screen.press(button);
      await screen.settle();
      const area = () => screen.queryAll(node => node.tag === 'textarea' && /^Markdown text/.test(labelOf(node)))[0];
      let said = [area().props.inputValue];
      let [texts, last] = [[now], -1];
      for (let left = 3 + draw(4); left > 0; left--) {
        const planned = plan.shift();
        if (said.length > 1 && (planned ? planned === 'undo' : draw(5) < 2)) {
          screen.press(draw(2) === 0 ? byLabel('Undo') : screen.getByTestId('undo'));
          [said, texts] = [said.slice(0, -1), texts.slice(0, -1)];
          last = -1;
          log.push('  Undo in the text');
        } else {
          const words = [...new Set(texts.at(-1).slice(1).flatMap(text => text.match(/[A-Za-z0-9]+/g) ?? []))].filter(word => said.at(-1).split(word).length === 2 && texts.at(-1).filter(text => text.includes(word)).length === 1);
          if (words.length === 0) break;
          const [word, v] = [pick(words), token()];
          // One paste, or one letter: apart from what was typed before by its place or a pause.
          if (last >= 0 && clock - last < PAUSE) await rest(600);
          const next = said.at(-1).replace(word, `${v}${word}`);
          if (draw(2) === 0) screen.paste(area(), { text: v, selection: { start: said.at(-1).indexOf(word), end: said.at(-1).indexOf(word) } });
          else if (keyboard) {
            for (let i = 1; i <= v.length; i++) screen.type(area(), said.at(-1).replace(word, v.slice(0, i) + word), { composing: true });
            screen.type(area(), next, { composing: false });
          } else screen.type(area(), next);
          said.push(next);
          log.push(`  ${v} before ${word}`);
          texts.push(texts.at(-1).map((text, at) => (at === 0 ? text : text.replace(word, `${v}${word}`))));
          last = clock;
        }
        await screen.settle();
        assert.equal(area().props.inputValue, said.at(-1), at('the Markdown text'));
        await check('in the Markdown text', texts.at(-1));
        await rest(pick(planned === 'type' ? [600, 1500] : planned ? [0, 100, 200] : [0, 100, 200, 600, 1500]));
      }
      screen.press(byLabel('Back to blocks'));
      await screen.settle();
      if (texts.length > 1) step(texts.at(-1));
      open = null;
      isIn('out of the Markdown text');
    },
  };
  const often = ['mixed paste', 'code fields', 'refuse typing', 'markdown with typing', 'type', 'type', 'type', 'type', 'type and take back', 'paste', 'paste', 'paste lines', 'picture', 'bold', 'link', 'turn', 'enter', 'enter', 'join', 'move', 'drag', 'drag', 'tone', 'duplicate', 'delete', 'add a row', 'replace', 'answer a suggestion', 'undo', 'undo', 'undo', 'redo', 'save', 'save', 'markdown'];
  for (let i = 0; i < length; i++) {
    const name = pick(often);
    const known = placesOf(source.getState().doc).findIndex(({ key }) => key === open);
    let index = known >= 0 && draw(3) > 0 ? known : draw(now.length);
    if (index === 0 && !isJson) index = 1;
    log.push(`${i} ${name} ${index} ${JSON.stringify(now[index])}`);
    if (!['undo', 'redo', 'save', 'drag', 'replace', 'markdown', 'answer a suggestion'].includes(name) && !(await goTo(index))) continue;
    if (name === 'answer a suggestion' && !(known >= 0 && field())) continue;
    let isDone = await actions[name](name === 'answer a suggestion' ? known : index);
    // It fits few places: another one, with the field left open in this one.
    for (let tries = 0; isDone === false && !['undo', 'redo', 'drag', 'replace', 'markdown', 'answer a suggestion'].includes(name) && tries < 8; tries++) {
      index = 1 + draw(now.length - 1);
      log[log.length - 1] = `${i} ${name} ${index} ${JSON.stringify(now[index])}`;
      if (await goTo(index)) isDone = await actions[name](index);
    }
    if (isDone === false) {
      log.pop();
      continue;
    }
    await check(name);
    // What is pasted stands in the field, and goes in with the next step at the latest.
    if (!run && name !== 'paste') isIn(name);
    await rest(pick([0, 0, 90, 300, 700, 1500]));
  }
  // Every state a person saw, back to the first and forward again.
  await actions.save();
  while (undo.length > 0) await actions.undo();
  while (redo.length > 0) await actions.redo();

  const extra = [tasks(), paragraph('Next'), list('ordered', [listItem('Plan', { id: 'dest' })], { id: 'target' })];
  if (isJson) extra.push(oldBadge());
  assert.equal(source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: extra }]).status, 'applied');
  await screen.settle();
  const agent = agentAs(source, { kind: 'agent', id: 'partner' });
  const direct = op => agent.apply([op], { mode: 'direct', base: source.getState().revision });
  if (isJson) {
    const writers = pick([['agent', 'person'], ['person', 'agent']]);
    const ids = {};
    const expected = new Set();
    const checkBadge = async () => {
      await screen.settle();
      const [color, note] = [expected.has('agent') ? 'red' : 'blue', expected.has('person') ? 'Friday' : 'empty'];
      assert.equal(screen.getByTestId('badge').children[0].text, color + ' ' + note, at('the badge'));
    };
    for (const who of writers) {
      if (who === 'agent') assert.equal(direct({ op: 'update', id: 'g', attributes: { color: 'red' } }).status, 'applied');
      else screen.press(screen.getByTestId('badge'));
      expected.add(who);
      await checkBadge();
      ids[who] = source.getState().history.at(-1).batchId;
    }
    for (const who of pick([writers, [...writers].reverse()])) {
      const by = who === 'agent' && draw(2) ? agent : source;
      assert.equal(by.undo(ids[who]).status, 'applied');
      expected.delete(who);
      await checkBadge();
    }
  }
  const move = moveTasks(pick, 'tasks', 'target', 'dest');
  const before = source.getState().doc;
  assert.equal(direct(move).status, 'applied', at(JSON.stringify(move)));
  await screen.settle();
  assert.ok(keepsTicks(before, source.getState().doc), at(JSON.stringify(move)));
  const end = { end: 'doc' };
  const section = heading(1, token());
  const line = paragraph(token());
  source.apply([{ op: 'insert', at: end, blocks: [section, line] }]);
  agent.read();
  const name = token();
  const mark = token();
  log.push('another window renames the last heading to ' + name);
  source.apply([{ op: 'edit', id: section.id, find: plainText(section.runs), replace: name }], { by: 'person' });
  if (draw(2)) agent.read({ range: { from: line.id, to: line.id } });
  if (draw(2)) {
    const stream = agent.stream({ at: end, mode: 'direct' });
    stream.push('<p>' + mark + '</p>');
    assert.equal(stream.finish().reason, 'changed-since', at('stream'));
  } else {
    const result = agent.apply([{ op: 'insert', at: { after: line.id }, blocks: [paragraph(mark)] }], { mode: 'direct' });
    assert.equal(result.reason, 'changed-since', at('insert'));
  }
  assert.ok(!source.file().includes(mark), at('under an unread heading'));
}

test('every command writes what was typed as a step of its own first, wherever it was typed: nothing sends ops around it, or commits one field alone', () => {
  const files = [
    // What sends ops, and what commits the block's field: with all others, as it is left, or for what was done in it.
    [/\bsendOps\(|t: 'ops'/, { 'JinshuEditor.tsx': ['sendOps', 'writeTyped', 'writeStep', 'splitTyped'], 'BlockEditors.tsx': [] }],
    [/(?<!onBlur.*)\bcommitField\(/, { 'JinshuEditor.tsx': ['commitField', 'flushDraft', 'leaveField', 'writeFormat', 'onFieldInput'], 'BlockEditors.tsx': [] }],
  ];
  for (const [what, allowed] of files) for (const [file, names] of Object.entries(allowed)) {
    const lines = readFileSync(new URL(file, import.meta.url), 'utf8').split('\n');
    lines.forEach((line, at) => {
      if (!what.test(line)) return;
      const within = lines.slice(0, at + 1).findLast(each => /^ {2}(?:const|function) \w+/.test(each))?.match(/\w+(?= =|\()/)?.[0];
      assert.ok(names.includes(within), `${file}:${at + 1}: ${line.trim()} in ${within}; use \`command\`, \`startStep\` or \`writeTyped\``);
    });
  }
});

for (const format of ['json', 'markdown']) {
  test(format + ' history requested before a refusal leaves earlier saved work alone', async () => {
    for (const how of ['button', 'key', 'twice', 'redo', 'paste', ...(format === 'json' ? ['title'] : ['language'])]) {
      const start = createDocument({ title: format === 'json' ? 'Title' : undefined, blocks: [paragraph('Old', { id: 'a' }), paragraph('Other', { id: 'b' }), codeBlock('run()')] });
      let file;
      let locked = false;
      const reason = { message: 'Locked', notice: 'Ask the owner' };
      const source = createJinshuSource({ key: 'w', defaultDoc: start, format, saveMode: 'auto',
        save: async ({ text }) => (file = text, { status: 'saved', version: '2' }),
        beforeApply: () => locked && how === 'button' ? { accept: false, ...reason } : { accept: true },
        validateBatch: () => locked ? [{ ...reason, severity: 'error', code: 'REJECTED' }] : [] });
      const edit = (find, replace) => source.apply([{ op: 'edit', id: 'a', find, replace }], { by: 'person' });
      edit('Old', 'Receipt');
      if (how === 'redo') {
        edit('Receipt', 'Next');
        source.undo();
      }
      await source.save();
      const saved = file;
      const wire = await connected(source);
      const { screen } = wire;
      wire.delay = true;
      const button = label => screen.queryAll(n => labelOf(n) === label)[0];
      const field = () => screen.queryAll(n => n.tag === 'textarea' || n.tag === 'input')[0];
      screen.press(how === 'language' ? button('Edit code') : how === 'title' ? button('Edit document title') : openerOf(screen, 'b'));
      await screen.settle();
      locked = how !== 'language';
      const area = how === 'language' ? button('Language') : field();
      const word = how === 'language' ? 'Visual Basic' : 'Restricted';
      if (how === 'paste') screen.paste(area, { text: word, selection: { start: 0, end: 5 } });
      else screen.type(area, word);
      if (how !== 'paste') await screen.settle();
      if (how === 'key') screen.undo(field());
      else if (how === 'twice') {
        screen.press(screen.getByTestId('undo'));
        screen.press(screen.getByTestId('undo'));
      } else screen.press(button(how === 'redo' ? 'Redo' : 'Undo'));
      await screen.settle();
      wire.release();
      await screen.settle();
      screen.advance(4000);
      await wait(4000);
      await screen.settle();
      assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Receipt', how);
      assert.equal(file, saved, how);
      const shown = screen.nodes.flatMap(n => n.text || n.props.inputValue || []);
      assert.ok(shown.some(text => text.includes(word)), how + ' ' + shown);
      if (locked) assert.ok(shown.includes(reason.notice), how + ' ' + shown);
    }
  });

  test(`${format} follows a cell through shared typing, a reconnect and a restart`, async () => {
    for (const how of ['merge', 'overlap', 'untouched', 'typing', 'unanswered', 'continued', 'restart']) {
      const initial = createDocument({ blocks: [table(['Pay', 'Tax'], [['red apple', 'red apple']], { id: 't' })] });
      const start = () => createJinshuSource({ key: 'w', format, defaultDoc: initial, saveMode: 'manual' });
      const source = start();
      const wire = await connected(source);
      const { screen } = wire;
      const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
      screen.press(screen.queryAll(n => labelOf(n).startsWith('Edit row 1, column 1'))[0]);
      await screen.settle();
      const peer = how === 'merge' || how === 'overlap';
      const sent = how === 'unanswered' || how === 'continued';
      if (!peer && !sent) await wire.close();
      let ours = how === 'overlap' ? 'yellow apple' : 'red apple pie';
      if (how !== 'untouched') screen.type(field(), ours);
      await screen.settle();
      if (sent) {
        wire.skipAck = true;
        screen.blur(field());
        await screen.settle();
        assert.ok(textsOf(source.getState().doc).includes(ours));
        await wire.close();
        wire.skipAck = false;
        if (how === 'continued') {
          ours += '!';
          screen.type(field(), ours);
          await screen.settle();
        }
      }
      const { id, rows } = source.getState().doc.blocks[0];
      const move = { op: 'table-column', id, action: 'move', index: 0, toIndex: 1 };
      const edit = { op: 'text', target: { blockId: id, field: { cell: [rows[1].id, 0] } }, from: 0, to: 3, insert: [{ text: 'green' }] };
      assert.equal(source.apply(peer ? [edit, move] : [move], { by: 'person' }).status, 'applied');
      if (!peer) wire.open(how === 'restart' ? start() : source);
      await screen.settle();
      const told = () => screen.queryAll(n => n.tag === 'text' && n.text === ours).length;
      assert.equal(told(), how === 'restart' ? 1 : 0, how);
      if (how === 'restart') {
        assert.equal(field(), undefined);
        continue;
      }
      const expected = peer ? how === 'merge' ? 'green apple pie' : 'green apple' : how === 'untouched' ? 'red apple' : ours;
      if (how === 'typing') assert.ok(wire.typed > 0, 'the page told the new channel about its typing');
      assert.equal(labelOf(field()), 'Row 1, column 2', how);
      assert.equal(field().props.inputValue, how === 'overlap' ? ours : expected, how);
      screen.key(field(), 'Escape');
      await screen.settle();
      assert.deepEqual(textsOf(source.getState().doc).slice(-2), ['red apple', expected], how);
      if (how === 'overlap') assert.equal(told(), 1);
    }
  });

  test(`${format} keeps the words of a missing cell in a notice`, async () => {
    for (const how of ['row', 'column', 'replacement']) {
      const grid = () => table(['Name', 'Pay', 'Tax'], [['Ann', '0', '0'], ['Ben', '0', '0']], { id: 't' });
      const source = createJinshuSource({ key: 'w', format, defaultDoc: createDocument({ blocks: [grid()] }) });
      const screen = await renderPage(page, { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
      await screen.settle();
      screen.press(screen.queryAll(n => labelOf(n).startsWith('Edit row 1, column 2'))[0]);
      await screen.settle();
      const fields = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n).startsWith('Row '));
      screen.type(fields()[0], '800');
      await screen.settle();
      const { id, rows } = source.getState().doc.blocks[0];
      const op = how === 'row' ? { op: 'table-row', id, action: 'delete', rowId: rows[1].id }
        : how === 'column' ? { op: 'table-column', id, action: 'delete', index: 1 } : { op: 'replace', id, blocks: [grid()] };
      assert.equal(source.apply([op], { by: 'person' }).status, 'applied', how);
      await screen.settle();
      assert.equal(fields().length, 0, how);
      assert.equal(textsOf(source.getState().doc).includes('800'), false, how);
      for (const text of ['800', 'Copy the text']) assert.equal(screen.queryAll(n => n.tag === 'text' && n.text === text).length, 1, how);
    }
  });

  test(`${format}: by chance, each Undo takes back one thing done, and what is only in a field is never told as kept`, async () => {
    for (const seed of (process.env.SEEDS ?? '1,2,3,4,5,14,22').split(',')) await session(format, Number(seed), Number(process.env.STEPS ?? 60));
  });
}

/** The page adds headings of its own. Undo and Redo change only the person's rows below them. */
async function pageSession(format, seed, steps) {
  let state = seed;
  const pick = choices => choices[((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % choices.length];
  const style = pick(['bullet', 'ordered']);
  const first = createDocument({ blocks: [
    paragraph('Lead', { id: 'lead' }), paragraph('Body', { id: 'body' }),
    list('task', [listItem('Plan', { blocks: [list(style, [listItem('Note')])] }), listItem('Buy', { checked: true })]),
    list(style, [listItem('Pack', { blocks: [list('task', [listItem('Ship')])] }), listItem('Finish')]),
  ] });
  const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(linked + '/src/index')};
export function render() {
  const doc = useLocal<any>(JSON.parse(useView().data.start));
  const nav = useJinshuNav();
  const add = () => {
    const id = 'banner' + doc.value.blocks.filter(b => b.type === 'heading').length;
    doc.set({ ...doc.value, blocks: [{ type: 'heading', level: 2, id, runs: [{ text: id }] }, ...doc.value.blocks] });
  };
  return <page>
    <button data-testid="update" onClick={() => doc.set({ ...doc.value, blocks: doc.value.blocks.map((b: any) =>
      b.id === 'lead' ? { ...b, runs: [{ text: 'New Lead' }] } : b) })}><text>Update</text></button>
    <button data-testid="add" onClick={add}><text>Add</text></button>
    <button data-testid="undo" onClick={() => nav.undo()}><text>Undo</text></button>
    <button data-testid="redo" onClick={() => nav.redo()}><text>Redo</text></button>
    <text data-testid="doc">{JSON.stringify(doc.value)}</text>
    <JinshuEditor nav={nav} doc={doc.value} format={useView().data.format} onChange={d => doc.set(d)} confirmLeave={false} />
  </page>;
}`, { env: desk, data: { start: JSON.stringify(first), format } });
  await screen.settle();
  const rows = (blocks, depth = 0) => blocks.flatMap(b => b.type !== 'list' ? [plainText(b.runs)] :
    b.items.flatMap((item, i) => {
      const mark = b.style === 'task' ? item.checked ? 'x' : 'o' : b.style === 'ordered' ? (b.start ?? 1) + i : '-';
      return [' '.repeat(depth) + mark + plainText(item.runs), ...rows(item.blocks ?? [], depth + 1)];
    }));
  const banners = [], done = [], undone = [], log = [];
  let now = rows(first.blocks);
  const area = () => screen.queryAll(n => n.tag === 'textarea')[0];
  const changeAt = pick(Array.from({ length: steps }, (_, i) => i));
  for (let step = 0; step < steps; step++) {
    if (step === changeAt) {
      if (area()?.props.inputValue !== 'Lead') screen.press(openerOf(screen, 'lead'));
      await screen.settle();
      const suffix = ' ' + seed;
      screen.type(area(), 'Lead' + suffix, { composing: pick([true, false]) });
      await screen.settle();
      screen.press(screen.getByTestId('update'));
      await screen.settle();
      screen.key(area(), 'Escape');
      await screen.settle();
      for (const lines of [...done, now]) lines[lines.indexOf('Lead')] = 'New Lead';
      done.push([...now]);
      undone.length = 0;
      now[now.indexOf('New Lead')] += suffix;
      assert.equal(plainText(JSON.parse(screen.getByTestId('doc').text).blocks.find(b => b.id === 'lead').runs), 'New Lead' + suffix);
    }
    const actions = ['add', 'tick', 'paste', 'swap'];
    if (done.length) actions.push('undo', 'undo');
    if (undone.length) actions.push('redo', 'redo');
    if (!now.find(line => line.endsWith('Buy')).startsWith(' ')) actions.push('Tab');
    if (now.some(line => line.endsWith('Ship') && line.startsWith(' '))) actions.push('Shift+Tab');
    const action = pick(actions);
    log.push(action);
    if (['undo', 'redo', 'add'].includes(action)) {
      screen.press(screen.getByTestId(action));
      if (action === 'add') banners.unshift('banner' + banners.length);
      else {
        const [from, to] = action === 'undo' ? [done, undone] : [undone, done];
        to.push(now);
        now = from.pop();
      }
    } else {
      done.push(now);
      now = [...now];
      undone.length = 0;
      const word = action === 'swap' ? now[0] : action === 'tick' ? pick(['Plan', 'Buy', 'Ship']) :
        action === 'Tab' ? 'Buy' : action === 'Shift+Tab' ? 'Ship' : 'Finish';
      if (area()?.props.inputValue !== word) {
        let button = action === 'swap' ? openerOf(screen, word === 'Body' ? 'body' : 'lead') : screen.getByText(word);
        while (button.tag !== 'button') button = button.parent;
        screen.press(button);
        await screen.settle();
      }
      const i = now.findIndex(line => line.endsWith(word));
      if (action === 'swap') {
        screen.command('Mod+Shift+ArrowDown');
        [now[0], now[1]] = [now[1], now[0]];
      } else if (action === 'paste') {
        const end = word.length;
        const quote = pick(['', '> ', '> > ']);
        const alert = quote && pick([true, false]) ? quote + '[!NOTE]\n' : '';
        screen.paste(area(), { text: alert + quote + '- [x] A' + step + '\n' + quote + '- [ ] B' + step, selection: { start: end, end } });
        now.splice(i + 1, 0, 'xA' + step, 'oB' + step);
      } else {
        screen.key(area(), action === 'tick' ? 'Mod+Enter' : action);
        now[i] = action === 'tick' ? now[i].replace(/[xo]/, c => c === 'x' ? 'o' : 'x') : action === 'Tab' ? ' ' + now[i] : now[i].trim();
      }
    }
    await screen.settle();
    const doc = JSON.parse(screen.getByTestId('doc').text);
    const saved = format === 'json' ? doc : markdownToDocument(documentToMarkdown(doc).text).doc;
    for (const actual of [doc, saved]) assert.deepEqual(rows(actual.blocks), [...banners, ...now], format + ' seed ' + seed + ' ' + log.join(' '));
  }
}

for (const format of ['json', 'markdown']) test(format + ' page edits, boxes, indentation and history by chance', async () => {
  for (const seed of (process.env.SEEDS ?? '1,2,3,4,49,57,103').split(',')) await pageSession(format, Number(seed), Number(process.env.STEPS ?? 30));
});

const card = defineBlock({
  type: 'x-school-card', version: 2, aiDescription: 'A card.', content: 'none',
  attributesSchema: { type: 'object', required: ['name'], properties: { name: { type: 'string' } } },
  upgrade: a => ({ name: a.title }), fallbackText: a => a.name,
});

async function cardSession(page, seed, steps) {
  let state = seed;
  const old = { id: 'old', type: card.type, version: 1, attributes: { title: 'First' }, fallback: 'Original' };
  const future = { id: 'future', type: card.type, version: 3, attributes: { body: 'Later' }, fallback: 'Future' };
  const start = createDocument({ blocks: [callout('info', [paragraph('Beside', { id: 'beside' }), old, future]),
    { ...future, id: 'loose', fallback: 'Later' }, paragraph('End', { id: 'end' })] });
  const source = createJinshuSource({ key: 'cards', defaultDoc: start, registry: createRegistry({ blocks: [card] }) });
  const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(linked + '/src/index')};
import { createRegistry, defineBlock } from '@liulidesign/jinshu/schema';
const registry = createRegistry({ blocks: [defineBlock({ ...${JSON.stringify(card)}, upgrade: ${card.upgrade}, fallbackText: ${card.fallbackText} })] });
function Card({ block, updateAttributes }: any) {
  const name = block.attributes.name;
  return <button data-testid="edit" onClick={() => updateAttributes({ name: name + '!' })}><text>{'Card ' + name}</text></button>;
}
export function render() {
  const { actions, data } = useView<any>();
  const doc = useLocal<any>(JSON.parse(data.first));
  const nav = useJinshuNav();
  return <page>
    <button data-testid="back" onClick={() => nav.undo()}><text>Back</text></button>
    <button data-testid="again" onClick={() => nav.redo()}><text>Again</text></button>
    <text data-testid="saved">{JSON.stringify(doc.value)}</text>
    {actions?.syncDoc && <JinshuEditor nav={nav} customBlocks={{ 'x-school-card': Card }} confirmLeave={false}
      ${page ? 'doc={doc.value} registry={registry} onChange={d => doc.set(d)}' : 'docKey="cards" channel={actions.syncDoc}'} />}
  </page>;
}`, { env: desk, data: { first: JSON.stringify(start) }, channels: { syncDoc: (p, c) => serveOn(source, p, c) } });
  await screen.settle();
  let now = { word: 'Beside', card: old, loose: start.blocks[1] };
  const done = [], undone = [];
  for (let i = 0; i < steps; i++) {
    const choices = ['type', 'edit', ...(now.loose ? ['cut'] : []), ...(done.length ? ['back', 'back'] : []), ...(undone.length ? ['again'] : [])];
    const action = choices[((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % choices.length];
    if (action === 'back' || action === 'again') {
      const [from, to] = action === 'back' ? [done, undone] : [undone, done];
      to.push(now);
      now = from.pop();
      screen.press(screen.getByTestId(action));
    } else {
      done.push(now);
      undone.length = 0;
      if (action === 'cut') {
        screen.press(openerOf(screen, 'end'));
        await screen.settle();
        screen.key(screen.queryAll(n => n.tag === 'textarea')[0], 'Escape');
        await screen.settle();
        const selected = () => screen.queryAll(n => n.tag === 'textarea' && /selected$/.test(labelOf(n)))[0];
        screen.key(selected(), 'ArrowUp');
        await screen.settle();
        screen.cut(selected());
        await screen.settle();
        done.push({ ...now, loose: undefined });
        screen.paste(screen.queryAll(n => labelOf(n) === 'Between blocks')[0], screen.clipboard.at(-1));
      } else if (action === 'type') {
        screen.advance(PAUSE + 1);
        await wait(PAUSE + 1);
        screen.press(openerOf(screen, 'beside'));
        await screen.settle();
        const field = screen.queryAll(n => n.tag === 'textarea')[0];
        now = { ...now, word: 'Line ' + i };
        screen.type(field, now.word);
        await screen.settle();
        screen.key(screen.queryAll(n => n.tag === 'textarea')[0], 'Escape');
      } else {
        const name = (now.card.attributes.name ?? 'First') + '!';
        now = { ...now, card: { ...old, version: 2, attributes: { name }, fallback: name } };
        screen.press(screen.getByTestId('edit'));
      }
    }
    await screen.settle();
    const doc = page ? JSON.parse(screen.getByTestId('saved').text) : source.getState().doc;
    const [p, a, b] = doc.blocks[0].blocks;
    assert.deepEqual(doc.blocks.slice(1), [...(now.loose ? [now.loose] : []), start.blocks[2]], 'seed ' + seed + ', step ' + i + ' ' + action);
    assert.deepEqual([plainText(p.runs), a, b], [now.word, now.card, future], 'seed ' + seed + ', step ' + i + ' ' + action);
    assert.ok(screen.getByText('Card ' + (now.card.attributes.name ?? 'First')));
    assert.ok(screen.getByText('Future'));
  }
}

for (const page of [true, false]) test((page ? 'page' : 'source') + ' edits beside old and newer cards by chance', async () => {
  for (const seed of (process.env.SEEDS ?? '1,2,3,4').split(',')) await cardSession(page, Number(seed), Number(process.env.STEPS ?? 30));
});

for (const format of ['json', 'markdown']) {
  test(format + ' two writers keep separate changes and see overlapping words in a notice', async () => {
    for (const kind of ['paragraph', 'heading', 'item', 'code', 'cell', 'overlap', 'overlap code', 'overlap cell', 'deleted', ...(format === 'json' ? ['title', 'overlap title'] : [])]) {
      const overlaps = kind.startsWith('overlap');
      const place = kind.replace('overlap ', '');
      const item = kind === 'item' || kind === 'deleted';
      const block = item ? list('task', [listItem('red apple', { id: 'one', checked: true }), listItem('red apple', { id: 'two' })])
        : place === 'code' ? codeBlock('red apple') : place === 'cell' ? table(['Fruit'], [['red apple']])
        : kind === 'heading' ? heading(2, 'red apple') : paragraph('red apple');
      let file;
      const start = createDocument({ blocks: [block, paragraph('End')], ...(place === 'title' ? { title: 'red apple' } : {}) });
      const source = createJinshuSource({ key: 'w', format, defaultDoc: start, save: async ({ text }) => (file = text, { status: 'saved', version: '2' }) });
      const { screen } = await connected(source);
      const field = () => screen.queryAll(n => n.tag === 'textarea' || labelOf(n) === 'Document title')[0];
      const button = place === 'title' ? 'Edit document title' : place === 'code' ? 'Edit code' : place === 'cell' ? 'Edit row 1' : 'Edit to-do 1';
      screen.press(item || ['code', 'title', 'cell'].includes(place) ? screen.queryAll(n => labelOf(n).startsWith(button))[0] : openerOf(screen, block.id));
      await screen.settle();
      screen.type(field(), 'red apple pie', { composing: kind !== 'paragraph' });
      await screen.settle();
      const other = overlaps ? 'red apple juice' : 'fresh red apple';
      const op = place === 'title' ? { op: 'set-meta', title: other }
        : place === 'code' ? { op: 'update', id: block.id, attributes: { code: other } }
        : kind === 'deleted' ? { op: 'delete', id: 'one' }
        : { op: 'text', target: { blockId: item ? 'one' : block.id, ...(place === 'cell' ? { field: { cell: [block.rows[1].id, 0] } } : {}) }, from: 0, to: 9, insert: [{ text: other }] };
      assert.equal(source.apply([op], { by: 'person' }).status, 'applied', kind);
      await screen.settle();
      if (overlaps) {
        // Nobody takes the words out from under the caret: they are asked about once the person leaves.
        assert.equal(field().props.inputValue, 'red apple pie', kind);
        assert.ok(!screen.nodes.some(n => n.text === 'Copy the text'), kind);
        // The first letter after a pause starts a step, and still does not write over the other change.
        await screen.advance(5000);
        screen.type(field(), 'red apple pies');
        await screen.settle();
        assert.ok([source.getState().doc.title, ...textsOf(source.getState().doc)].includes(other), kind);
      }
      if (field()) screen.key(field(), 'Escape');
      await screen.settle();
      const notice = screen.nodes.map(n => n.text).filter(Boolean);
      if (overlaps || kind === 'deleted') {
        assert.ok(notice.includes(overlaps ? 'red apple pies' : 'red apple pie'), kind + ' ' + notice.join(' | '));
        assert.ok(notice.includes('Copy the text'));
        if (kind === 'deleted') {
          const [kept] = source.getState().doc.blocks[0].items;
          assert.deepEqual([kept.id, plainText(kept.runs), !!kept.checked], ['two', 'red apple', false]);
        } else {
          const { doc } = source.getState();
          assert.ok([doc.title, ...textsOf(doc)].includes(other), kind);
        }
      } else {
        assert.ok(!notice.includes('Copy the text'), kind);
        const saving = source.save();
        await screen.settle();
        assert.equal((await saving).status, 'saved', kind);
        assert.ok(textsOf(format === 'json' ? JSON.parse(file) : markdownToDocument(file).doc).includes('fresh red apple pie'), kind + ' ' + file);
      }
    }
  });

  test(format + ' by chance two windows edit the same line, leave media open and paste at the end', async () => {
    const url = 'https://example.org/';
    for (const seed of (process.env.SEEDS ?? '1,2,3,4,14,20,21').split(',').map(Number)) {
      let state = seed;
      const pick = a => a[((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % a.length];
      const words = ['one', 'two', 'three'];
      const json = format === 'json';
      const media = json ? fileBlock(url + 'contract.pdf', 'contract.pdf') : image(url + 'chart');
      const start = createDocument({ blocks: [...words.map((w, i) => paragraph(w, { id: 'p' + i })), media, image(url + 'end', { alt: 'Next' })] });
      let file;
      const source = createJinshuSource({ key: 'w', format, defaultDoc: start, saveMode: 'manual',
        media: { pick: async () => null, upload: async f => ({ src: url + f.name }) },
        save: async ({ text }) => (file = text, { status: 'saved', version: '2' }) });
      const windows = [(await connected(source)).screen, (await connected(source)).screen];
      const by = (s, name) => s.queryAll(n => labelOf(n) === name)[0];
      const area = s => s.queryAll(n => n.tag === 'textarea')[0];
      const press = async (s, n) => { s.press(n); await s.settle(); };
      const type = async (s, field, value) => { s.type(field, value, { composing: pick([false, true]) }); await s.settle(); };
      const actions = ['line', 'line', 'dialog', 'tail'];
      let description;
      while (actions.length) {
        const action = pick(actions);
        actions.splice(actions.indexOf(action), 1);
        const a = pick(windows), b = windows.find(w => w !== a);
        const token = 'W' + seed + 'S' + actions.length;
        if (action === 'line') {
          const i = pick([0, 1, 2]);
          for (const s of [a, b]) await press(s, openerOf(s, 'p' + i));
          await type(a, area(a), words[i] + ' ' + token);
          await type(b, area(b), token + ' ' + words[i]);
          for (const s of pick([[a, b], [b, a]])) {
            s.key(area(s), 'Escape');
            for (const w of windows) await w.settle();
          }
          words[i] = token + ' ' + words[i] + ' ' + token;
        } else if (action === 'dialog') {
          if (json) {
            await press(a, a.queryAll(n => n.tag === 'button' && labelOf(n).includes('contract.pdf'))[0]);
            await press(a, a.queryAll(n => n.tag === 'button' && /^More( actions)?$/.test(labelOf(n) || n.children?.[0]?.text)).at(-1));
            let info = a.getByText('Name and description');
            while (info.tag !== 'button') info = info.parent;
            await press(a, info);
          } else {
            await press(a, by(a, 'Select: Image without a description'));
            await press(a, a.getByText('Add alt text').parent);
          }
          await type(a, a.queryAll(n => n.tag === 'input' && /description|Alt text/i.test(labelOf(n)))[0], description = token);
          await press(a, by(a, 'Next'));
        } else {
          await press(a, by(a, 'Continue writing at the end'));
          const name = token + '.png';
          a.paste(area(a), { text: '', files: [{ name, type: 'image/png', path: 'lx://temp/' + name, size: 5 }] });
          await a.settle();
          assert.equal(source.getState().doc.blocks.at(-1).src, url + name, 'seed ' + seed);
        }
        const doc = source.getState().doc;
        assert.deepEqual(doc.blocks.slice(0, 3).map(b => plainText(b.runs)), words, 'seed ' + seed);
        if (description) assert.equal(doc.blocks[3].alt || doc.blocks[3].description, description, 'seed ' + seed);
      }
      const [a, b] = pick([windows, [...windows].reverse()]);
      const i = pick([0, 1, 2]);
      const action = pick(['panel', 'bold', 'paste']);
      const suffix = ' jam';
      const selection = { start: words[i].length + 1, end: words[i].length + suffix.length };
      for (const s of windows) await press(s, openerOf(s, 'p' + i));
      b.selectText(area(b), 0, 0);
      await type(a, area(a), words[i] + suffix);
      a.selectText(area(a), selection.start, selection.end);
      if (action === 'panel') {
        a.key(area(a), 'Mod+K', { selection });
        await a.settle();
        await type(a, by(a, 'Link address'), url);
      }
      // The line's first word again could stand in two places while the other's words are not there yet: that is handed back.
      if (action === 'panel') await b.settle();
      const prefix = pick(['fresh', action === 'panel' ? words[i].split(' ')[0] : 'fresh']) + ' ';
      await type(b, area(b), prefix + area(b).props.inputValue);
      b.key(area(b), 'Escape');
      for (const s of [b, a]) await s.settle();
      if (action === 'panel') a.key(by(a, 'Link address'), 'Enter');
      else {
        const end = area(a).props.inputValue.length;
        if (action === 'bold') a.key(area(a), 'Mod+B', { selection: { start: end - 3, end } });
        else a.paste(area(a), { text: '!', selection: { start: end, end } });
      }
      for (const s of windows) await s.settle();
      const runs = source.getState().doc.blocks[i].runs;
      assert.equal(plainText(runs), prefix + words[i] + suffix + (action === 'paste' ? '!' : ''), action + seed);
      if (action !== 'paste') {
        assert.equal(runs.at(-1).text, 'jam', action + seed);
        assert.equal(action === 'panel' ? runs.at(-1).link : runs.at(-1).bold, action === 'panel' ? url : true);
      }
      const saving = source.save();
      for (const s of windows) await s.settle();
      assert.equal((await saving).status, 'saved');
      for (const w of [...words, description]) assert.ok(file.includes(w), w);
    }
  });
}

test('leaving the page over another change keeps both words, or asks about ours once', async () => {
  const page = linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/index`)};
export function render() {
  const { actions } = useView();
  const shown = useLocal(true);
  return <page>
    <button data-testid="leave" onClick={() => shown.set(false)}><text>Leave</text></button>
    {shown.value && actions?.syncDoc && <JinshuEditor docKey="w" channel={actions.syncDoc} confirmLeave={false} />}
  </page>;
}`;
  for (const place of ['paragraph', 'title', 'code']) for (const composing of [false, true]) for (const other of ['fresh Meet', 'Meet Bob']) {
    const what = [place, other, composing].join(' ');
    const start = createDocument({ title: 'Meet', blocks: [paragraph('Meet', { id: 'p' }), codeBlock('Meet', { id: 'c' })] });
    const source = createJinshuSource({ key: 'w', defaultDoc: start });
    const screen = await renderPage(page, { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
    await screen.settle();
    const button = { title: 'Edit document title', code: 'Edit code' }[place];
    screen.press(button ? screen.queryAll(n => labelOf(n).startsWith(button))[0] : openerOf(screen, 'p'));
    await screen.settle();
    screen.type(screen.queryAll(n => n.props.inputValue === 'Meet')[0], 'Meet Ann', { composing });
    await screen.settle();
    const op = place === 'title' ? { op: 'set-meta', title: other }
      : place === 'code' ? { op: 'update', id: 'c', attributes: { code: other } }
      : { op: 'text', target: { blockId: 'p' }, from: 0, to: 4, insert: [{ text: other }] };
    assert.equal(source.apply([op], { by: 'person' }).status, 'applied', what);
    await screen.settle();
    screen.press(screen.getByTestId('leave'));
    await screen.settle();
    const { doc, waiting } = source.getState();
    const said = { paragraph: plainText(doc.blocks[0].runs), title: doc.title, code: doc.blocks[1].code }[place];
    const isApart = other === 'fresh Meet';
    assert.equal(said, isApart ? 'fresh Meet Ann' : other, what);
    assert.deepEqual(waiting.map(({ kind, text }) => [kind, text.includes('Meet Ann')]), isApart ? [] : [['displaced-edit', true]], what);
  }
});
