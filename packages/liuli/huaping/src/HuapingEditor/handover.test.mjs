// What goes from the board to Logic arrives, and once, whatever happens to the line, the board or Logic meanwhile.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setLx } from '@lingxia/logic/testing';
import { DEFAULT_STYLE, newShape } from '../edit/create.ts';
import { emptyDrawing, serializeDrawing } from '../schema/index.ts';
import { createHuapingSources } from '../source/sources.ts';
import { alive, broad, drag, keysOf, middleOf, press, tap } from '../testing/board.mjs';
import { layBoard, renderPage } from '../testing/harness.mjs';
import { byId, flow, shape } from '../testing/make.mjs';
import { slowly } from '../testing/world.mjs';

const shows = (screen, testId) => screen.queryAll(node => node.testId === testId).length > 0;
const PHOTO = [{ path: 'lx://temp/photo.png', name: 'photo.png', type: 'image/png', size: 10 }];
const dropPhoto = screen => screen.drop(screen.queryAll(node => Boolean(node.props?.onDrop))[0], PHOTO, {});
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

/** An app with one stored drawing, whose Logic may start anew, and pages with a board that can be taken off and put back. */
function app(t, drawing = flow()) {
  setLx({ media: { imageInfo: async () => ({ width: 40, height: 20, type: 'image/png' }) }, fs: { file: path => ({ bytes: async () => new TextEncoder().encode(path), base64: async () => btoa(path) }) } });
  t.after(() => setLx({}));
  const way = { isSlow: false, lines: new Set() };
  const kept = new Map();
  const file = { text: serializeDrawing(drawing), version: '1' };
  const start = () => createHuapingSources(() => ({
    storage: { get: async key => structuredClone(kept.get(key)), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) },
    load: async () => ({ ...file }),
    save: async ({ text }) => Object.assign(file, { text, version: `${file.version}+`, status: 'saved' }),
  }));
  let sources = start();
  const cut = () => { for (const line of [...way.lines]) line.cut(); };
  return {
    way, cut,
    source: () => sources.open('k'),
    restart() {
      sources = start();
      cut();
    },
    async page() {
      const screen = await renderPage(
        linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const isOff = useLocal(false);
  return <page><button data-testid="toggle" onClick={() => isOff.set(!isOff.value)}><text>Toggle</text></button>{!isOff.value && <HuapingEditor channel={actions.sync} drawingKey="k" data-testid="board" className="grow" />}</page>;
}`,
        { env: broad, channels: { sync: (params, channel) => sources.serve(params, slowly(channel, way)) } },
      );
      await screen.settle();
      layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
      return screen;
    },
  };
}
async function again(screen) {
  await screen.settle();
  if (screen.queryAll(node => node.text === 'Connect again').length) press(screen, 'Connect again');
  await screen.settle();
  await pause(60);
  await screen.settle();
}

for (const isCut of [false, true])
  test(`a photo dropped while ${isCut ? 'the line breaks' : 'Logic does not answer'} goes in after the board was taken off and is back`, async t => {
    const { way, cut, source, page } = app(t);
    const screen = await page();
    way.isSlow = true;
    screen.press(screen.getByTestId('board-tool-ellipse'));
    drag(screen, [400, 450], [440, 500]);
    dropPhoto(screen);
    if (isCut) cut();
    screen.press(screen.getByTestId('toggle'));
    await screen.settle();
    cut();
    way.isSlow = false;
    await screen.settle();
    screen.press(screen.getByTestId('toggle'));
    await screen.settle();
    layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
    await again(screen);
    const count = async type => alive(await source()).filter(element => element.type === type).length;
    assert.deepEqual([await count('ellipse'), await count('image')], [flow().elements.filter(({ type }) => type === 'ellipse').length + 1, 1]);
    await (await source()).close({ force: true });
  });

const ACTS = {
  'a photo': screen => dropPhoto(screen),
  'a shape': screen => {
    screen.press(screen.getByTestId('board-tool-ellipse'));
    drag(screen, [400, 450], [440, 500]);
  },
  'new words': async screen => {
    screen.press(screen.getByTestId('board-tool-text'));
    tap(screen, [500, 520]);
    await screen.settle();
    screen.type(screen.getByTestId('board-text'), 'Some words');
    screen.key(screen.getByTestId('board-text'), 'Escape');
  },
  'a move': (screen, [x, y]) => drag(screen, [x - 50, y - 20], [x, y + 60]),
  'a deletion': async (screen, [x, y]) => {
    tap(screen, [x - 50, y - 20]);
    await screen.settle();
    screen.key(screen.getByTestId('board-keys'), 'Backspace');
  },
};
for (const [what, act] of Object.entries(ACTS))
  test(`${what} that Logic kept before it was gone is there once when it is back, and nobody is told that it was refused`, async t => {
    const { way, source, restart, page } = app(t);
    const screen = await page();
    way.drops = () => true;
    await act(screen, middleOf(screen, 'login'));
    await screen.settle();
    await pause(700);
    await screen.settle();
    const looks = drawing => drawing.elements.filter(({ isDeleted }) => !isDeleted).map(({ id, type, x, y, originalText }) => [id, type, x, y, originalText]);
    const held = looks((await source()).getState().drawing);
    assert.notDeepEqual(held, looks(flow()));
    restart();
    way.drops = undefined;
    await again(screen);
    assert.deepEqual(looks((await source()).getState().drawing), held);
    assert.ok(!shows(screen, 'board-problem'));
    await (await source()).close({ force: true });
  });

/** More shapes than one message holds the ids of, and more than a clipboard takes. */
const many = count => ({ ...emptyDrawing(), elements: Array.from({ length: count }, (_, i) => ({ ...newShape('rectangle', { x: (i % 60) * 200, y: Math.floor(i / 60) * 120, width: 160, height: 80 }, DEFAULT_STYLE), id: `id${i}`.padEnd(21, 'x'), customData: { note: 'x'.repeat(700) } })) });

test('three thousand shapes are cut and pasted, though the clipboard and one message to Logic are too small for them', async t => {
  const { source, page, cut } = app(t, many(3_000));
  const screen = await page();
  keysOf(screen).selectAll();
  await screen.settle();
  keysOf(screen).cut();
  await screen.settle();
  assert.equal(alive(await source()).length, 0);
  const [{ text }] = screen.clipboard;
  cut();
  const other = await page();
  keysOf(other).paste({ text, files: [] });
  await other.settle();
  assert.equal(alive(await source()).length, 3_000);
  await (await source()).close({ force: true });
});

test('what is too large for the clipboard stays on the board when Logic does not get it', async t => {
  const photo = id => ({ ...shape(id, 'image', 0, 0, 90, 60), fileId: `file-${id}`, status: 'saved', scale: [1, 1], crop: null });
  const { way, cut, source, page } = app(t, { ...emptyDrawing(), elements: [photo('a')], files: { 'file-a': { id: 'file-a', mimeType: 'image/png', dataURL: `data:image/png;base64,${'A'.repeat(2_800_000)}`, created: 1 } } });
  const screen = await page();
  way.isSlow = true;
  keysOf(screen).selectAll();
  keysOf(screen).cut();
  await screen.settle();
  cut();
  way.isSlow = false;
  await screen.settle();
  assert.ok(byId((await source()).getState().drawing, 'a'));
  await again(screen);
  assert.ok(byId((await source()).getState().drawing, 'a'));
  await (await source()).close({ force: true });
});
