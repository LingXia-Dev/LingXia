// Weeks and days of writing, late answers, other writers and tight places: every word stands where it was put, once.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { wait } from '../testing/clock.mjs';
import { byChance } from '../testing/chance.mjs';
import { labelOf, linesOf, open, pageOn, world } from '../testing/editor.mjs';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { codeBlock, createDocument, heading, list, listItem, mathBlock, paragraph, plainText, table } from '../schema/internal.ts';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } };

/** `lines` with each text of `changes` replaced by its lines, or taken out for null. Each stands there once. */
const changed = (lines, changes) => Object.entries(changes).reduce((text, [was, now]) => {
  assert.equal(text.split(`\n${was}\n`).length, 2, `the test names one place: ${was}`);
  return text.replace(`\n${was}\n`, () => (now === null ? '\n' : `\n${now}\n`));
}, `\n${lines.join('\n')}\n`).split('\n').slice(1, -1);

async function writer(format, first, saveMode) {
  const app = world(format, createDocument({ blocks: [paragraph(first)] }), { saveMode });
  let lines = [first];
  const m = { e: await app.start() };
  const reads = async (what, expected, ms) => {
    await m.e.rest(ms);
    assert.deepEqual(m.e.says(), expected, what);
  };
  /** What changed in the document, and what the open field holds beyond it. */
  m.step = async (what, changes = {}, field) => {
    lines = changed(lines, changes);
    await reads(what, lines, 600);
    if (field !== undefined) assert.equal(m.e.value(), field, what);
  };
  /** Undo step by step and Redo as far again. `last` are the words still in the field, which go in first; `steps` what each Undo changes. */
  m.backAndForth = async (what, last, ...steps) => {
    const states = [changed(lines, last)];
    for (const [i, step] of steps.entries()) {
      states.push(changed(states[i], step));
      await m.e.undo();
      await reads(`${what}: Undo ${i + 1}`, states[i + 1], 50);
    }
    for (let i = steps.length - 1; i >= 0; i--) {
      await m.e.redo();
      await reads(`${what}: Redo to ${i} steps back`, states[i], 50);
    }
    [lines] = states;
  };
  m.back = async (what, step) => {
    lines = changed(lines, step);
    await m.e.undo();
    await reads(`Undo of ${what}`, lines, 50);
  };
  /** Closes the app and opens it: the file and the page say the same as before. */
  m.again = async () => {
    await m.e.rest(3000);
    m.e.close();
    await wait(300);
    m.e = await app.start();
    await reads('opened again', lines, 400);
    assert.deepEqual(linesOf(m.e.stored()), lines, 'the file');
  };
  /** Opens a text whose field may be open already, with the shorthand of its marks. */
  m.go = async text => {
    if (!m.e.field() || m.e.value().replace(/\*+|\[(.*?)\]\(.*?\)/g, '$1') !== text) await m.e.into(text);
  };
  m.end = () => [m.e.value().length, m.e.value().length];
  return m;
}

for (const format of ['json', 'markdown']) {
  test(`${format}: weeks of lists, to-dos, a table and pastes stand as written after every step, Undo and Redo`, async () => {
    const m = await writer(format, 'Start', 'manual');
    const { step, backAndForth, back } = m;
    const { into, type, key, paste } = m.e;
    await into('Start'); await key('Enter', [5, 5]); await step('Enter', { Start: 'Start\n' });
    await type('# '); await step('a heading', { '': '# ' });
    await type('Packing list'); await step('its words', {}, 'Packing list');
    await key('Enter', [12, 12]); await step('Enter below it', { '# ': '# Packing list\n' });
    await type('- '); await step('a list', { '': '- ' });
    await type('socks'); await key('Enter', [5, 5]); await type('shoes'); await step('a second item', { '- ': '- socks\n- ' }, 'shoes');
    await key('Enter', [5, 5]); await key('Tab'); await type('brown'); await step('one in it', { '- ': '- shoes\n  - ' }, 'brown');
    await key('Enter', [5, 5]); await key('Shift+Tab'); await type('hat'); await step('out again', { '  - ': '  - brown\n- ' }, 'hat');
    await key('Enter', [3, 3]); await key('Enter', [0, 0]); await step('Enter twice leaves the list', { '- ': '- hat\n' });
    await type('[] '); await step('a to-do', { '': '[ ] ' });
    await type('passport'); await key('Mod+Enter'); await step('ticked', { '[ ] ': '[x] passport' });
    await key('Enter', [8, 8]); await type('visa'); await step('the next one', { '[x] passport': '[x] passport\n[ ] ' }, 'visa');
    await backAndForth('to-dos', { '[ ] ': '[ ] visa' },
      { '[ ] visa': '[ ] ' }, { '[ ] ': null }, { '[x] passport': '[ ] passport' }, { '[ ] passport': '[ ] ' },
      { '[ ] ': '[] ' }, { '[] ': '' }, { '- hat\n': '- hat\n- ' }, { '- hat\n- ': '- hat' });
    await into('visa'); await key('Enter', [4, 4]); await key('Enter', [0, 0]); await step('out of the to-dos', { '[ ] visa': '[ ] visa\n' });
    await type('1. '); await type('Book'); await key('Enter', [4, 4]); await type('Pay'); await step('numbers', { '': '1. Book\n2. ' }, 'Pay');
    await key('Enter', [3, 3]); await key('Enter', [0, 0]);
    await type('> '); await type('Be early'); await step('a quote', { '2. ': '2. Pay\n>\n  ' }, 'Be early');

    const pasted = 'StartDear all,\nplease bring:\n- water\n- [x] map\n| When | Who |\n| Mon | Ann |\nBye';
    await into('Start');
    await paste({ text: 'Dear all,\n\nplease bring:\n\n- water\n- [x] map\n\n| When | Who |\n|---|---|\n| Mon | Ann |\n\nBye' }, 5);
    await step('Markdown pasted behind a word', { Start: pasted, '  ': '  Be early' });
    await backAndForth('the paste', {}, { [pasted]: 'Start' });
    await into('Mon'); await key('Tab'); await type('X', { at: 0 }); await step('Tab to the next cell', {}, 'XAnn');
    await key('Tab'); await step('Tab past the last cell', { '| Mon | Ann |': '| Mon | XAnn |\n|  |  |' });
    await type('Tue'); await key('Tab'); await type('Ben'); await step('the new row', { '|  |  |': '| Tue |  |' }, 'Ben');
    await backAndForth('the table', { '| Tue |  |': '| Tue | Ben |' },
      { '| Tue | Ben |': '| Tue |  |' }, { '| Tue |  |': '|  |  |' }, { '|  |  |': null }, { '| Mon | XAnn |': '| Mon | Ann |' });
    const cells = ['| Mon | XAnn |\n| Tue | Ben |', '| Thu | Cid |\n| Fri | Dot |\n| Sat | Eve |'];
    await into('Mon'); await paste({ text: 'Thu\tCid\nFri\tDot\nSat\tEve' }, 0, 3); await step('cells of a sheet', { [cells[0]]: cells[1] });
    await backAndForth('the cells', {}, { [cells[1]]: cells[0] });

    await into('passport'); await key('Tab'); await step('Tab on a first item');
    await into('visa'); await key('Tab'); await step('Tab on the next', { '[ ] visa': '  [ ] visa' });
    await key('Shift+Tab'); await step('Shift+Tab', { '  [ ] visa': '[ ] visa' });
    await into('visa'); await key('Backspace', [0, 0]); await step('Backspace joins it', { '[x] passport\n[ ] visa': '[x] passportvisa' });
    await back('the join', { '[x] passportvisa': '[x] passport\n[ ] visa' });
    assert.equal((await m.e.save()).status, 'saved');
    await m.again();
  });

  test(`${format}: weeks of marks, links, code, web pages, moves and Markdown mode stand as written after every step, Undo and Redo`, async () => {
    const m = await writer(format, 'Trip to Oslo', 'auto');
    const { step, backAndForth, back, go, again } = m;
    const line = 'We leave on Friday at 7, so be ready.';
    await go('Trip to Oslo'); await m.e.type('# ', { at: 0 }); await step('a heading', { 'Trip to Oslo': '# Trip to Oslo' });
    await m.e.key('Enter', [12, 12]); await step('Enter below it', { '# Trip to Oslo': '# Trip to Oslo\n' });
    await m.e.type(line); await step('a sentence', {}, line);
    await m.e.key('Mod+B', [12, 18]); await step('a bold word', { '': line });
    await m.e.key('Mod+I', [26, 27]); await step('an italic one', {}, line.replace('Friday', '**Friday**').replace('7', '*7*'));
    await backAndForth('the marks', {}, {}, {}, { [line]: '' }, { '# Trip to Oslo\n': '# Trip to Oslo' });
    await go(line); await m.e.type(' Call me.'); await step('goes on');
    await m.e.key('Enter', m.end());
    await m.e.paste({ text: 'Bring:\n• coat\n• hat\n• gloves', html: '<p>Bring:</p><ul><li>coat</li><li>hat</li><li>gloves</li></ul>' });
    const mail = 'Bring:\n- coat\n- hat\n- gloves';
    await step('a list from mail', { [line]: `${line} Call me.\n${mail}` });
    await backAndForth('the list', {}, { [mail]: '' }, { [`${line} Call me.\n`]: `${line} Call me.` });
    await go('hat'); await m.e.key('Enter', [3, 3]); await m.e.type('scarf'); await step('one more', { '- hat': '- hat\n- ' }, 'scarf');
    m.e.screen.command('Mod+Shift+ArrowUp'); await step('moved up', { '- hat\n- ': '- scarf\n- hat' });
    await backAndForth('the item', {}, { '- scarf\n- hat': '- hat\n- scarf' }, { '- scarf': '- ' }, { '- hat\n- ': '- hat' });
    await again();

    await go('gloves'); await m.e.key('Enter', [6, 6]); await m.e.key('Enter', [0, 0]); await step('out of the list', { '- gloves': '- gloves\n' });
    const empty = '|  |  |  |';
    await m.e.type('/table'); await m.e.key('Enter'); await step('a table', { '': [empty, empty, empty].join('\n') });
    for (const word of ['Day', 'Plan', 'Who', 'Fri', 'Fly']) { await m.e.type(word); await m.e.key('Tab'); }
    await m.e.type('Ann'); await step('its cells', { [[empty, empty, empty].join('\n')]: `| Day | Plan | Who |\n| Fri | Fly |  |\n${empty}` }, 'Ann');
    await m.e.key('Tab'); await m.e.type('Sat'); await m.e.key('Tab'); await m.e.type('Ski 10 km');
    await step('the next row', { '| Fri | Fly |  |': '| Fri | Fly | Ann |', [empty]: '| Sat |  |  |' }, 'Ski 10 km');
    await backAndForth('the cells', { '| Sat |  |  |': '| Sat | Ski 10 km |  |' },
      { '| Sat | Ski 10 km |  |': '| Sat |  |  |' }, { '| Sat |  |  |': empty }, { '| Fri | Fly | Ann |': '| Fri | Fly |  |' }, { '| Fri | Fly |  |': '| Fri |  |  |' });
    await go('Fly'); await m.e.press('Add row'); await step('one more row', { '| Sat | Ski 10 km |  |': `| Sat | Ski 10 km |  |\n${empty}` });
    await back('the row', { [empty]: null });
    const sheet = ['| Sat | Ski 10 km |  |', '| 1 | 2 |  |\n| 3 | 4 |  |'];
    await go('Sat'); await m.e.paste({ text: '1\t2\n3\t4', html: '<table><tr><td>1</td><td>2</td></tr><tr><td>3</td><td>4</td></tr></table>' }, 0, 3); await step('cells of a sheet', { [sheet[0]]: sheet[1] });
    await back('the cells of the sheet', { [sheet[1]]: sheet[0] });

    await m.e.press('Continue writing at the end'); await m.e.type('/code'); await m.e.key('Enter'); await step('a code block', { [sheet[0]]: `${sheet[0]}\n\`\`\`text\n` });
    await m.e.type('npm run'); await step('code', {}, 'npm run');
    await m.e.key('Enter'); await m.e.type(' build'); await step('its second line', { '```text\n': '```text\nnpm run' }, 'npm run\n build');
    await m.e.key('Escape'); await step('Escape puts it in', { 'npm run': 'npm run\n build' });
    await backAndForth('the code', {}, { 'npm run\n build': 'npm run' }, { 'npm run': '' }, { '```text\n': null });
    await m.e.press('Continue writing at the end'); await m.e.type('Read this: ');
    await m.e.paste({ text: 'https://oslo.example/map' });
    const map = 'Read this: [https://oslo.example/map](https://oslo.example/map)';
    await step('an address', { ' build': ` build\n${map}` });
    await m.e.type(' and this'); await m.e.key('Enter', m.end());
    await m.e.paste({ text: 'Museums\nThe Munch museum is open until 9.\nTickets', html: '<h2>Museums</h2><p>The <b>Munch</b> museum is open until <a href="https://m.example/">9</a>.</p><img src="https://m.example/a.png" alt="House"><blockquote><p>Tickets</p></blockquote>' });
    const site = '## Museums\nThe Munch museum is open until [9](https://m.example/).\n!House(https://m.example/a.png)\n>\n  Tickets';
    await step('a web page', { [map]: `${map} and this\n${site}` });
    await backAndForth('the web page', {}, { [site]: '' }, { [`${map} and this\n`]: `${map} and this` }, { [`${map} and this`]: map }, { [map]: 'Read this: ' });
    await again();

    await go('Museums'); await m.e.press('Heading 2'); await m.e.press('Text', -1); await step('a heading to text', { '## Museums': 'Museums' });
    await backAndForth('the kind', {}, { Museums: '## Museums' });
    const [bullets, boxes] = [['coat', 'scarf', 'hat', 'gloves'].map(word => `- ${word}`).join('\n'), ['coat', 'scarf', 'hat', 'gloves'].map(word => `[ ] ${word}`).join('\n')];
    await go('coat'); await m.e.press('Bulleted list'); await m.e.press('To-do list'); await step('a list to to-dos', { [bullets]: boxes });
    await backAndForth('the to-dos', {}, { [boxes]: bullets });
    await go('coat'); await m.e.key('Mod+Enter'); await step('ticked', { '[ ] coat': '[x] coat' });
    await backAndForth('the tick', {}, { '[x] coat': '[ ] coat' });
    const joined = [`${line} Call me.\nBring:`, `${line} Call me.Bring:`];
    const rest = ['[x] coat', '[ ] scarf', '[ ] hat', '[ ] gloves'].join('\n');
    for (const [text, tool, was, now] of [
      ['hat', 'Duplicate', '[ ] hat', '[ ] hat\n[ ] hat'],
      ['hat', 'Delete item', '[ ] hat\n[ ] gloves', '[ ] gloves'],
      ['Bring:', 'Move down', `Bring:\n${rest}`, `${rest}\nBring:`],
      ['Bring:', 'Duplicate block', 'Bring:', 'Bring:\nBring:'],
      ['Bring:', null, ...joined],
      ['gloves', null, '[ ] hat\n[ ] gloves', '[ ] hatgloves'],
    ]) {
      const what = `${tool ?? 'Backspace'} at ${text}`;
      await go(text);
      if (tool) { await m.e.press('Block actions'); await m.e.press(tool); } else await m.e.key('Backspace', [0, 0]);
      await step(what, { [was]: now });
      await back(what, { [now]: was });
    }
    await go('Bring:'); await m.e.key('Escape'); await m.e.press('Delete'); await step('a selected block deleted', { 'Bring:': null });
    await back('the block', { [`${line} Call me.`]: joined[0] });

    await m.e.press('Edit as Markdown'); await m.e.rest(300);
    const area = m.e.screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Markdown text')[0];
    m.e.screen.type(area, area.props.inputValue.replace('Call me.', 'Call me at 8.') + '\n\nLast line\n'); await m.e.settle();
    await m.e.press('Back to blocks');
    const written = { [`${line} Call me.`]: `${line} Call me at 8.`, '  Tickets': '  Tickets\nLast line' };
    await step('written in Markdown', written);
    await backAndForth('Markdown', {}, Object.fromEntries(Object.entries(written).map(([was, now]) => [now, was])));
    await again();
  });
}

test('what is typed in Markdown mode is in the document, whichever way one leaves', async () => {
  const back = async e => { await e.press('Back to blocks'); await e.rest(700); };
  const ways = {
    'its button': async e => (await e.rest(700), back(e)),
    'after Undo and Redo': async e => { await e.rest(700); await e.undo(); await e.rest(300); await e.redo(); await e.rest(300); await back(e); },
    'saved there': async (e, app) => {
      await e.rest(700);
      const saving = e.source.save();
      await e.rest(500);
      assert.equal((await saving).status, 'saved');
      assert.match(app.file.text, /Pay the hall/);
      await back(e);
    },
    'closed later': async (e, app) => { await e.rest(700); e.close(); await wait(600); return app.start(); },
    'closed at once': async (e, app) => { e.close(); await wait(600); return app.start(); },
    'cut off': async (e, app) => { await e.rest(700); e.kill(); return app.start(); },
  };
  for (const [i, [way, leave]] of Object.entries(ways).entries()) {
    const saveMode = i % 2 ? 'manual' : 'auto';
    const app = world('markdown', 'Meeting\n\n- Ask Ann\n- Tell Ben\n\n| Name | Pay |\n| --- | --- |\n| Ann | 10 |\n\nEnd\n', { saveMode });
    let e = await app.start();
    await e.into('Meeting'); await e.type(' on Monday', { by: 'whole' });
    await e.press('Edit as Markdown'); await e.rest(300);
    const area = () => e.byLabel('Markdown text');
    e.screen.type(area(), area().props.inputValue.replace('- Tell Ben', '- Tell Ben and *Cid*\n- Pay the hall')); await e.settle();
    e = (await leave(e, app)) ?? e;
    await e.rest(700);
    // What a run did not put in waits in Markdown mode, or as text, for the next one.
    if (area()) await back(e);
    assert.deepEqual(e.says(), ['Meeting on Monday', '- Ask Ann', '- Tell Ben and Cid', '- Pay the hall', '| Name | Pay |', '| Ann | 10 |', 'End'], `${way}, ${saveMode}`);
    e.close();
  }
});

for (const format of ['json', 'markdown']) test(`${format}: day after day, however a day ends, every word typed stands once`, async () => {
  await byChance(format, '1,2', async ({ draw, pick, steps }) => {
    const env = pick([undefined, phone]);
    const [saveMode, composes] = [pick(['auto', 'manual']), pick([true, false])];
    const first = [paragraph('Alpha one'), heading(2, 'Part'), list('task', [listItem('Gamma'), listItem('Delta', { checked: true })]), table(['Head', 'Pay'], [['Cell', 'Nine']]), codeBlock('let'), paragraph('Omega')];
    const app = world(format, createDocument({ blocks: first }), { saveMode });
    let e = await app.start({ env });
    const words = ['one', 'Part', 'Gamma', 'Delta', 'Head', 'Pay', 'Cell', 'Nine', 'let', 'Omega'];
    const word = () => { words.push(`k${words.length}k`); return words.at(-1); };
    steps.push(`${saveMode}, ${env ? 'phone' : 'desk'}, ${composes ? 'an input method' : 'letters'}`);
    const end = () => e.value().length;
    const open = async () => {
      const button = pick(e.screen.queryAll(n => n.tag === 'button' && /^Edit (paragraph|heading|item|to-do|row|header|code)/.test(labelOf(n))));
      steps.push(labelOf(button));
      e.screen.press(button);
      await e.settle();
    };
    const type = async () => {
      let at = pick([0, end()]);
      const text = at ? ` ${word()}` : `${word()} `;
      steps.push(`types "${text}" at ${at}`);
      for (const letter of text) {
        const was = e.value();
        e.screen.selectText(e.field(), at, at);
        e.screen.type(e.field(), was.slice(0, at) + letter + was.slice(at++), { composing: composes && letter !== ' ' });
        await e.settle();
      }
      // The keyboard is done with the word, or still holds it.
      if (composes && draw(2)) { e.screen.type(e.field(), e.value()); await e.settle(); }
    };
    const actions = {
      open, type, 'type more': type, 'type again': type, 'type on': type,
      Enter: async () => { const at = pick([0, end()]); await e.key('Enter', [at, at]); },
      bold: () => e.key('Mod+B', [0, end()]),
      paste: async () => {
        const [a, b] = [word(), word()];
        const event = { text: pick([` ${a} ${b}`, `${a}\n\n${b}`, `- ${a}\n- ${b}`]), selection: { start: end(), end: end() } };
        e.screen.paste(e.field(), event);
        await e.settle();
      },
      'Undo and Redo': async () => {
        const times = 1 + draw(4);
        for (const turn of [e.undo, e.redo]) for (let i = 0; i < times; i++) { await turn(); await e.rest(pick([0, 60])); }
      },
      save: () => e.save(),
      Escape: () => e.key('Escape'),
      close: async () => {
        await e.rest(pick([600, 2600]));
        if (e.field() && draw(2)) await e.key('Escape');
        e.close();
        await wait(1500);
        e = await app.start({ env });
        await e.rest(400);
      },
      'cut off': async () => { await e.rest(pick([600, 2600])); e.kill(); e = await app.start({ env }); await e.rest(400); },
      Tab: () => e.key(pick(['Tab', 'Shift+Tab'])),
      move: async () => { e.screen.command(pick(['Mod+Shift+ArrowUp', 'Mod+Shift+ArrowDown'])); await e.settle(); },
      leave: async () => { e.screen.blur(e.field()); await e.settle(); },
    };
    for (let i = 0; i < 40; i++) {
      const name = e.field() ? pick(Object.keys(actions)) : 'open';
      steps.push(name);
      await actions[name]();
      await e.rest(pick([0, 100, 600, 1700]));
      const lines = e.says().join('\n');
      for (const one of words) {
        const times = lines.split(one).length - 1;
        assert.ok(times === 1 || (times === 0 && e.value().includes(one)), `"${one}" stands ${times} times in\n${lines}\nand the field holds "${e.value()}"`);
      }
      assert.deepEqual(e.texts().filter(text => /not applied|could not|Not saved|kept aside|not kept/i.test(text)), [], 'nothing is handed back');
    }
    e.close();
  });
});

const start = () => createDocument({ blocks: [
  paragraph('Alpha one', { id: 'a' }), heading(2, 'Part', { id: 'h' }), list('bullet', [listItem('Gamma', { id: 'g' }), listItem('Delta', { id: 'd' })], { id: 'l' }),
  table(['Head', 'Pay'], [['Cell', 'Nine']], { id: 't' }), codeBlock('let', { id: 'c' }), paragraph('Omega', { id: 'o' }),
] });
const times = (text, word) => text.split(new RegExp(`${word}(?!\\d)`)).length - 1;

/** A page that holds its document and gives it back late, as a copy, or gives the last one only. */
async function lateDocument(format) {
  const screen = await renderPage(linked => `import { useLocal, useRef, useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
function Held() {
  const { data } = useView<any>();
  const doc = useLocal<any>(JSON.parse(data.first));
  const told = useLocal<string>(data.first);
  const late = useRef<string[]>([]);
  const nav = useJinshuNav();
  const give = (next?: string) => next && doc.set(JSON.parse(next));
  return <view>
    <button data-testid="undo" onClick={() => nav.undo()}><text>{nav.state.canUndo ? 'back' : '-'}</text></button>
    <button data-testid="redo" onClick={() => nav.redo()}><text>{nav.state.canRedo ? 'on' : '-'}</text></button>
    <button data-testid="next" onClick={() => give(late.current.shift())}><text>Next</text></button>
    <button data-testid="last" onClick={() => give(late.current.splice(0).at(-1))}><text>Last</text></button>
    <text data-testid="told">{told.value}</text>
    <JinshuEditor nav={nav} doc={doc.value} format={data.format} confirmLeave={false}
      onChange={next => { late.current.push(JSON.stringify(next)); told.set(JSON.stringify(next)); }} />
  </view>;
}
export function render() { return <page><Held /></page>; }`, { env: desk, data: { first: JSON.stringify(start()), format } });
  await screen.settle();
  const press = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  return {
    screen, press,
    can: id => screen.getByTestId(id).children[0].text !== '-',
    lines: () => linesOf(JSON.parse(screen.getByTestId('told').text)).join('\n'),
    rest: async ms => { screen.advance(ms); await Promise.all([wait(ms), screen.settle()]); await screen.settle(); },
    field: () => screen.queryAll(n => n.tag === 'textarea' && !/selected$|^Between/.test(labelOf(n)))[0],
    isTold: () => screen.nodes.some(n => n.text === 'Copy the text'),
  };
}

for (const format of ['json', 'markdown']) {
  test(`${format}: a page that gives its document back late, and as a copy, keeps every word once, and Undo and Redo go all the way`, async () => {
    await byChance(format, '1,2', async ({ draw, pick, steps }) => {
      const { screen, press, can, lines, rest, field, isTold } = await lateDocument(format);
      const [first, words] = [lines(), []];
      const actions = {
        async open() {
          const button = pick(screen.queryAll(n => n.tag === 'button' && /^Edit (paragraph|heading|item|row|header|code)/.test(labelOf(n))));
          steps.push(labelOf(button));
          screen.press(button);
          await screen.settle();
        },
        async type() {
          const word = `w${words.length}`;
          words.push(word);
          let [text, at] = [field().props.inputValue, pick([0, field().props.inputValue.length])];
          steps.push(`types ${word} at ${at}`);
          for (const letter of at ? ` ${word}` : `${word} `) {
            screen.selectText(field(), at, at);
            text = text.slice(0, at) + letter + text.slice(at++);
            screen.type(field(), text);
            await screen.settle();
            if (draw(6) === 0) await press('next');
            if (draw(9) === 0) await rest(600);
          }
        },
        async Enter() {
          if (labelOf(field()) === 'Code') return;
          const end = field().props.inputValue.length;
          screen.selectText(field(), end, end);
          screen.key(field(), 'Enter', { selection: { start: end, end } });
          await screen.settle();
        },
        async move() { screen.command('Mod+Shift+ArrowUp'); await screen.settle(); },
        async Escape() { screen.key(field(), 'Escape'); await screen.settle(); },
        next: () => press('next'),
        last: () => press('last'),
      };
      for (let i = 0; i < 25; i++) {
        const name = field() ? pick(['open', 'type', 'type', 'type', 'type', 'Enter', 'move', 'Escape', 'next', 'next', 'next', 'last']) : 'open';
        steps.push(name);
        await actions[name]();
        await rest(pick([0, 100, 700]));
        for (const word of words) assert.ok(times(lines(), word) === 1 || (times(lines(), word) === 0 && times(field()?.props.inputValue ?? '', word) === 1), `"${word}" stands ${times(lines(), word)} times in\n${lines()}`);
        assert.ok(!isTold(), 'nothing is handed back');
      }
      if (field()) await actions.Escape();
      await rest(700);
      const all = lines();
      for (const [turn, end] of [['undo', first], ['redo', all]]) {
        for (let i = 0; can(turn); i++) {
          assert.ok(i < 80, `${turn} comes to an end`);
          await press('last');
          await press(turn);
          await rest(50);
        }
        assert.equal(lines(), end, `every ${turn}`);
      }
    });
  });

  test(`${format}: two windows and an agent write at once, and every word is in the document once, or handed back`, async () => {
    await byChance(format, '2,9', async ({ draw, pick, steps }) => {
      const few = [paragraph('Alpha one'), list('bullet', [listItem('Gamma')]), table(['Head'], [['Cell']])];
      const one = await open(format, createDocument({ blocks: few }), { saveMode: pick(['manual', 'auto']) });
      const { source } = one;
      const pages = [one, await pageOn(source, { format, env: phone })];
      const settle = async () => { for (const e of [...pages, ...pages]) await e.settle(); };
      const agent = source.agent({ id: 'helper', label: 'Helper' });
      const words = [];
      const word = () => { words.push(`w${words.length}`); return words.at(-1); };
      const suggested = new Map();
      const agentWrites = async () => {
        const base = agent.read().revision;
        const name = word();
        const told = pick([
          () => ({ op: 'insert', at: { end: 'doc' }, blocks: [heading(2, name), paragraph('Body')] }),
          () => ({ op: 'insert', at: { before: one.doc().blocks[0].id }, blocks: [paragraph(name)] }),
          () => {
            const block = pick(one.doc().blocks.filter(b => b.type === 'paragraph' && plainText(b.runs)));
            const text = plainText(block.runs);
            return { op: 'edit', id: block.id, find: text, replace: `${text} ${name}` };
          },
        ])();
        const answer = await agent.apply([told], { base, mode: 'direct' });
        steps.push(`agent: ${told.op} ${name}, ${answer.status}`);
        assert.ok(['applied', 'suggested'].includes(answer.status), JSON.stringify(answer.problems));
        if (answer.suggestionId) suggested.set(name, answer.suggestionId);
        await settle();
      };
      const personWrites = async at => {
        const e = pages[at];
        const act = e.field() ? pick(['open', 'type', 'type', 'type', 'type', 'Enter', 'Escape', 'save', 'paste']) : 'open';
        steps.push(`window ${at}: ${act}`);
        const { length } = e.value();
        if (act === 'open') {
          const buttons = e.screen.queryAll(n => n.tag === 'button' && /^Edit (paragraph|heading|item|row|header|code)/.test(labelOf(n)));
          // Often the same few places, so that the windows meet.
          const button = pick(draw(3) ? buttons.slice(0, 2) : buttons);
          steps.push(labelOf(button));
          e.screen.press(button);
          await e.settle();
        } else if (act === 'type') {
          const place = pick([0, length]);
          await e.type(place ? ` ${word()}` : `${word()} `, { at: place, by: pick(['whole', 'letters']) });
          steps.push(`${words.at(-1)} at ${place}`);
        } else if (act === 'Enter') await e.key('Enter', [length, length]);
        else if (act === 'Escape') await e.key('Escape');
        else if (act === 'save') { const saving = source.save(); await settle(); await saving; } else {
          const [a, b] = [word(), word()];
          await e.paste({ text: pick([` ${a} ${b}`, `${a}\n\n${b}`, `- ${a}\n- ${b}`]) });
        }
      };
      for (let i = 0; i < 25; i++) {
        await (draw(5) === 0 ? agentWrites() : personWrites(draw(2)));
        const ms = pick([0, 0, 50, 300, 900]);
        for (const e of pages) await e.rest(ms);
      }
      for (const e of pages) if (e.field()) await e.key('Escape');
      for (const e of pages) await e.rest(1500);
      await settle();
      const lines = one.says().join('\n');
      const handed = JSON.stringify([source.getState().waiting, ...pages.map(e => e.texts()).filter(texts => texts.includes('Copy the text'))]);
      // The agent's newer suggestion for a place withdraws its older one.
      const isWithdrawn = async name => suggested.has(name) && !times(handed, name) && (await agent.waitForReview(suggested.get(name))).outcome === 'withdrawn';
      for (const name of words) if (!await isWithdrawn(name)) assert.ok(times(lines, name) === 1 || (times(lines, name) === 0 && times(handed, name) > 0), `"${name}" stands ${times(lines, name)} times in\n${lines}\nand handed back: ${handed}`);
      for (const e of pages) e.close();
    });
  });

  test(`${format}: what is done to list items keeps their words, order and ticks, one Undo takes it back, and the file says the same`, async () => {
    await byChance(format, '1,6', async ({ draw, pick, steps }) => {
      let made = 0;
      const word = () => `W${++made}`;
      const lists = depth => {
        const style = pick(['bullet', 'ordered', 'task']);
        return list(style, Array.from({ length: 1 + draw(3) }, () => listItem(word(), {
          ...(style === 'task' && draw(2) ? { checked: true } : {}),
          ...(depth < 2 && draw(3) === 0 ? { blocks: [...(draw(4) === 0 ? [paragraph(word())] : []), lists(depth + 1)] } : {}),
        })), style === 'ordered' && draw(3) === 0 ? { start: 3 } : {});
      };
      const e = await open(format, createDocument({ blocks: [heading(2, word()), lists(0), paragraph(word()), lists(0), paragraph(word())] }));
      const wordsOf = lines => lines.map(line => line.replace(/^\s*(?:\[.\]|\d+\.|-|#+)?\s*/, '')).join('');
      const ticked = lines => lines.filter(line => /^\s*\[x\]/.test(line)).map(line => wordsOf([line]));
      for (let i = 0; i < 25; i++) {
        const items = e.says().filter(line => /^\s*(?:-|\[.\]|\d+\.) \S/.test(line)).map(line => wordsOf([line]));
        const target = pick(items);
        if (!target) break;
        await e.into(target);
        const [was, end] = [e.says(), e.value().length];
        const added = [];
        const say = (...texts) => { added.push(...texts); return texts; };
        let boxes = [];
        const act = pick(['Tab', 'Shift+Tab', 'Tab', 'Shift+Tab', 'paste', 'paste', 'paste HTML', 'Enter', 'Enter at the end', 'Backspace', 'up', 'down', 'tick', 'type']);
        steps.push(`${act} at "${target}"`);
        if (act === 'paste') {
          const [a, b, c] = say(word(), word(), word());
          const [text, ticks = []] = pick([
            [`- ${a}\n- ${b}\n- ${c}`], [`1. ${a}\n2. ${b}\n3. ${c}`], [`- [x] ${a}\n- [ ] ${b}\n- [x] ${c}`, [a, c]],
            [`${a}\n\n${b}\n\n${c}`], [`${a}\n\n- [x] ${b}\n- [ ] ${c}`, [b]], [`- ${a}\n  - [x] ${b}\n- ${c}`, [b]],
          ]);
          boxes = ticks;
          await e.paste({ text }, pick([0, 1, end, end]));
        } else if (act === 'paste HTML') {
          const [a, b, c] = say(word(), word(), word());
          const [tag, one] = pick([['ul', 'li'], ['ol', 'li'], ['div', 'p']]);
          await e.paste({ text: `${a}\n${b}\n${c}`, html: `<${tag}>${[a, b, c].map(text => `<${one}>${text}</${one}>`).join('')}</${tag}>` }, pick([0, 1, end, end]));
        } else if (act === 'type') {
          await e.type(say(word())[0], { by: 'whole' });
          e.screen.blur(e.field());
          // Typed on without a pause, it would be one step with the next.
          await e.rest(600);
        } else if (act === 'up' || act === 'down') {
          e.screen.command(`Mod+Shift+Arrow${act === 'up' ? 'Up' : 'Down'}`);
          await e.settle();
        } else await e.key(...{ Enter: ['Enter', [1, 1]], 'Enter at the end': ['Enter', [end, end]], Backspace: ['Backspace', [0, 0]], tick: ['Mod+Enter'] }[act] ?? [act, [end, end]]);

        const now = e.says();
        // An item moved out takes the kind of the list it joins; every other keeps its own.
        const kinds = lines => lines.filter(line => wordsOf([line]) !== target).map(line => line.trim().replace(/^\d+\./, '1.')).sort();
        const letters = text => [...text].sort().join('');
        const shown = `\nbefore\n${was.join('\n')}\nnow\n${now.join('\n')}`;
        assert.equal(letters(wordsOf(now)), letters(wordsOf(was) + added.join('')), `the words${shown}`);
        if (added.length === 0 && act !== 'up' && act !== 'down') assert.equal(wordsOf(now), wordsOf(was), `the order${shown}`);
        if (/Tab/.test(act)) assert.deepEqual(kinds(now), kinds(was), `the kinds${shown}`);
        if (act !== 'tick') for (const text of [...ticked(was).filter(text => text !== target), ...boxes]) assert.ok(ticked(now).some(line => line.includes(text)), `the tick of ${text}${shown}`);
        if (JSON.stringify(now) !== JSON.stringify(was) && draw(2)) {
          steps.push('Undo');
          await e.undo();
          assert.deepEqual(e.says(), was, 'Undo');
          if (draw(2)) {
            steps.push('Redo');
            await e.redo();
            assert.deepEqual(e.says(), now, 'Redo');
          }
        }
        if (draw(4) === 0) {
          steps.push('save');
          assert.equal((await e.save()).status, 'saved');
          // Markdown has no empty line.
          const said = lines => lines.filter(line => wordsOf([line]) !== '');
          assert.deepEqual(said(linesOf(e.stored())), said(e.says()), 'the file');
        }
      }
      e.close();
    });
  });

  test(`${format}: signs typed letter by letter stay in the field as typed, while the table changes around it`, async () => {
    const pieces = ['a', ' ', '*', '**', '_', '5 * 3', '$5', '$', '[x]', '(y)', '`', 'C:\\dir', '\\', '|', '<b>', '&amp;', '~~', '==', '++', 'https://x.dev/a_b', 'word', '#', '1.', '- ', '中文', '，', '!', '![', '^', '😀', '"', "'s", '--', '[^1]', '<!-- x', '@'];
    await byChance(format, '1', async ({ draw, pick, steps }) => {
      for (const place of ['Cell', 'Alpha one', 'Gamma']) {
        const e = await open(format, start());
        await e.into(place);
        let typed = e.value();
        for (let i = 0; i < 14; i++) {
          const [piece, at] = [pick(pieces), pick([typed.length, typed.length, draw(typed.length + 1)])];
          steps.push(`${place}: ${JSON.stringify(piece)} at ${at}`);
          await e.type(piece, { at });
          typed = typed.slice(0, at) + piece + typed.slice(at);
          await e.rest(pick([0, 0, 100, 600, 1500]));
          if (draw(4) === 0) {
            const { id, rows } = e.doc().blocks.find(block => block.type === 'table');
            const field = { cell: [rows[1].id, 1] };
            e.source.apply([{ op: 'text', target: { blockId: id, field }, from: 0, to: plainText(rows[1].cells[1].runs).length, insert: [{ text: `${i}` }] }], { by: 'person' });
            await e.settle();
          }
          assert.equal(e.value(), typed);
        }
        assert.ok(!e.texts().includes('Copy the text'), 'nothing is handed back');
        e.close();
      }
    });
  });

  test(`${format}: words typed on in a place another window wrote in are in the document or handed back`, async () => {
    for (const place of ['Cell', 'Alpha one', 'Part', 'Gamma']) {
      const one = await open(format, start());
      const two = await pageOn(one.source, { format });
      const rest = async () => { for (const e of [one, two]) await e.rest(900); };
      await two.into(place); await two.type(' beta', { by: 'whole' }); await rest();
      await one.into(place); await one.type(' alpha', { by: 'whole' }); await one.key('Escape'); await rest();
      await two.type(' gamma'); await rest();
      await two.key('Escape'); await rest();
      assert.ok(one.says().some(line => line.includes(`${place} alpha`)), place);
      assert.ok(one.says().some(line => line.includes(`${place} beta gamma`)) || two.texts().includes(`${place} beta gamma`), `${place}: ${two.texts().join(' | ')}`);
      one.close(); two.close();
    }
  });
}

test('a block copied or cut in a Markdown document comes back with what only its file says', async () => {
  for (const [block, held] of [['```js filename=West.js\nprint()\n```', 'West.js'], ['| city |\n| --- |\n| East | Paris |', 'Paris']]) for (const how of ['copy', 'cut']) {
    const e = await open('markdown', `${block}\n\nGap\n\nEnd\n`);
    await e.into('Gap'); await e.key('Escape');
    e.screen.key(e.held(), 'ArrowUp'); await e.settle();
    e.screen[how](e.held()); await e.settle();
    await e.into('End'); await e.key('Escape');
    await e.paste(e.screen.clipboard.at(-1));
    assert.equal((await e.save()).status, 'saved');
    assert.equal(e.file.text.split(held).length - 1, how === 'copy' ? 2 : 1, `${how}: ${e.file.text}`);
    e.close();
  }
});

for (const format of ['json', 'markdown']) test(`${format}: letters told together before the page draws again all stay, also beside another window`, async () => {
  const one = await open(format, createDocument({ blocks: [paragraph('Meet'), mathBlock('a')] }));
  const two = await pageOn(one.source, { format });
  // As a phone's keyboard or a fast hand does: the handler of one drawing hears several inputs.
  const together = (e, field, ...values) => {
    const { onInput } = field.props;
    for (const value of values) e.screen.host.__lingxiaDispatch(onInput, value, e.screen.now);
  };
  await one.into('Meet');
  together(one, one.field(), 'Meet A', 'Meet An', 'Meet Ann');
  await one.settle();
  assert.equal(one.value(), 'Meet Ann');
  together(one, one.field(), 'Meet An', 'Meet A', 'Meet At');
  await one.settle();
  assert.equal(one.value(), 'Meet At');
  await one.key('Escape');
  await one.rest(900);
  await one.into('Meet At');
  await two.into('Meet At');
  await two.type(' ten', { by: 'whole' });
  await two.key('Escape');
  await two.rest(900);
  const shown = one.value();
  together(one, one.field(), `So ${shown}`, `So, ${shown}`);
  await one.key('Escape');
  await one.rest(900);
  assert.equal(one.says()[0], 'So, Meet At ten');
  one.screen.press(openerOf(one.screen, one.doc().blocks[1].id));
  await one.settle();
  together(one, one.field(), 'a+', 'a+b');
  await one.key('Escape');
  await one.rest(900);
  assert.equal(one.doc().blocks[1].latex, 'a+b');
  assert.deepEqual(one.source.getState().waiting, []);
  one.close(); two.close();
});
