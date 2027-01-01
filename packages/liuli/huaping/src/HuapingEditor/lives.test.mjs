// Boards on a real page, whose messages come late or never: what a person typed is on its way, stored, or asked about.
import { after, before, it } from 'node:test';
import assert from 'node:assert/strict';
import { parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { createHuapingSources } from '../source/index.ts';
import { broad, middleOf, press, tap } from '../testing/board.mjs';
import { layBoard, renderPage } from '../testing/harness.mjs';
import { begin, dice, slowly } from '../testing/world.mjs';

const { timeout } = AbortSignal;
// A source waits a hundredth of the time.
before(() => { AbortSignal.timeout = ms => timeout.call(AbortSignal, Math.ceil(ms / 100)); });
after(() => { AbortSignal.timeout = timeout; });

const wordsIn = drawing => drawing.elements.filter(({ isDeleted }) => !isDeleted).flatMap(({ originalText }) => originalText?.match(/w\d+/g) ?? []);

/** One page for all lives, which each have two drawings of their own: to build it takes longer than a life. */
async function pageOf() {
  const page = { sources: null, way: null };
  page.screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const key = useLocal('');
  return <page>
    <input value={key.value} onChange={key.set} aria-label="Drawing" data-testid="key" />
    {key.value && <HuapingEditor channel={actions.sync} drawingKey={key.value} data-testid="board" className="grow" />}
  </page>;
}`,
    { env: broad, channels: { sync: (params, channel) => page.sources.serve(params, slowly(channel, page.way)) } },
  );
  return page;
}
let page;

async function life(seed) {
  const random = dice(seed);
  begin(seed);
  const pick = list => list[Math.floor(random() * list.length)];
  const [a, b] = [`a${seed}`, `b${seed}`];
  const store = new Map([a, b].map(key => [key, { text: serializeDrawing(sketch().shape(`s${key}`, 'rectangle', [0, 0, 240, 120], { text: 'Old' }).drawing()), version: '1' }]));
  const saveMode = pick(['manual', 'manual', 'auto']);
  const sources = createHuapingSources(key => ({
    saveMode,
    load: async () => ({ ...store.get(key) }),
    save: async ({ text }) => { const { version } = store.get(key); store.set(key, { text, version: String(Number(version) + 1) }); return { status: 'saved', version: store.get(key).version }; },
  }));
  const way = { isSlow: false, lines: new Set() };
  page ??= await pageOf();
  Object.assign(page, { sources, way });
  const { screen } = page;
  const story = [saveMode];
  const where = () => `seed ${seed}\n${story.join(', ')}`;
  const isThere = id => screen.queryAll(node => node.testId === id).length > 0;
  const says = words => screen.queryAll(node => node.text === words).length > 0;
  const settle = () => screen.settle();
  /** A board that just came gets its size. */
  const lay = async () => { await settle(); if (isThere('board')) layBoard(screen, 'board', broad.viewport.width, broad.viewport.height); };
  let shown = '';
  const show = async key => { screen.type(screen.getByTestId('key'), (shown = key)); await lay(); };
  await show(a);
  let made = 0;
  const typed = { [a]: new Set(), [b]: new Set() };
  const inFile = key => new Set(wordsIn(parseDrawing(store.get(key).text).drawing));
  const inLogic = key => { const source = sources.peek(key); return new Set([...(source ? wordsIn(source.getState().drawing) : []), ...inFile(key)]); };
  const missing = (key, there) => [...typed[key]].filter(words => !there.has(words));

  const look = () => {
    if (!shown || !isThere('board')) return;
    if (says('Saved')) assert.deepEqual(missing(shown, inFile(shown)), [], `not stored, though the page says so: ${where()}`);
  };
  const steps = {
    open() { if (shown && isThere(`board-s${shown}`) && !isThere('board-text')) tap(screen, middleOf(screen, `s${shown}`), 2); },
    type() {
      if (!isThere('board-text')) return;
      const field = screen.getByTestId('board-text');
      const words = `w${made++}`;
      typed[shown].add(words);
      screen.type(field, `${field.props.inputValue} ${words}`);
    },
    /** All of it is taken out, to type it anew. */
    empty() {
      if (!isThere('board-text')) return;
      const field = screen.getByTestId('board-text');
      for (const words of field.props.inputValue.match(/w\d+/g) ?? []) typed[shown].delete(words);
      screen.type(field, '');
    },
    blur() { if (isThere('board-text')) screen.key(screen.getByTestId('board-text'), pick(['Mod+Enter', 'Escape'])); },
    save() {
      if (!isThere('board-save')) return;
      const button = screen.getByTestId('board-save');
      if (button.props.onClick) screen.press(button);
    },
    async sourceSave() {
      const key = shown;
      const source = key && sources.peek(key);
      if (!source) return;
      // Of a page that is cut off, or was, nobody can know.
      const all = way.lines.size ? [...typed[key]] : [];
      const isOpen = isThere('board-text');
      const saving = source.save();
      way.isSlow = false;
      for (const line of way.lines) line.release();
      await settle();
      const { status } = await saving;
      assert.equal(isThere('board-text'), isOpen, `a save closes no field: ${where()}`);
      if (status === 'saved' && all.length) { const there = inFile(key); for (const words of all) if (!lost.has(words)) assert.ok(there.has(words), `"${words}" is not in what was saved: ${where()}`); }
    },
    async show() {
      const next = pick([a, b, '']);
      // Whatever has not come by then is held back for good.
      if (next !== shown) for (const words of missing(shown || a, inLogic(shown || a))) lost.add(words);
      story.push(next || 'none');
      await show(next);
    },
    async back() {
      // Without a board there is nobody to ask.
      if (!shown) return;
      screen.requestLeave('back');
      await settle();
      screen.advance(500);
      await settle();
      if (!says('Discard and leave') && !says('Keep draft and leave')) for (const key of [a, b]) assert.deepEqual(missing(key, inLogic(key)), [], `left without a question: ${where()}`);
      else press(screen, pick(says('Save and leave') ? ['Save and leave', says('Keep draft and leave') ? 'Keep draft and leave' : 'Discard and leave'] : [says('Keep draft and leave') ? 'Keep draft and leave' : 'Discard and leave']));
    },
    slow() { way.isSlow = true; },
    fast() { way.isSlow = false; for (const line of way.lines) line.release(); },
    cut() { for (const words of missing(shown || a, inLogic(shown || a))) lost.add(words); for (const line of [...way.lines]) line.cut(); },
    wait() { screen.advance(pick([100, 2_000, 5_000])); },
  };
  /** On a page whose way was cut. */
  const lost = new Set();
  const names = ['open', 'open', 'type', 'type', 'type', 'empty', 'blur', 'save', 'save', 'sourceSave', 'show', 'show', 'back', 'slow', 'slow', 'fast', 'cut', 'wait'];
  for (let i = 0; i < 30; i++) {
    const step = pick(names);
    story.push(step);
    await steps[step]();
    look();
    await settle();
    look();
  }
  steps.fast();
  for (const key of [a, b, a, b]) {
    await show(key);
    for (let i = 0; i < 4; i++) { screen.advance(5_000); await settle(); }
  }
  for (const key of [a, b]) {
    const saving = (await sources.open(key)).save();
    await settle();
    assert.equal((await saving).status, 'saved', where());
    assert.deepEqual(missing(key, inFile(key)), [], `gone from "${key}": ${where()}`);
  }
}

it('what is typed on a page is stored when that is said, and is never lost on the way', async () => {
  const [from, count] = [Number(process.env.FROM ?? 1), Number(process.env.LIVES ?? 40)];
  for (let seed = from; seed < from + count; seed++) await life(seed);
});
