// A diagram without a pointer, and what comes closer on a small screen.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { alive, broad, drag, fileOf, keysOf, middleOf, open, seeded, tap } from '../testing/board.mjs';
import { layBoard, renderPage } from '../testing/harness.mjs';
import { createHuapingSource } from '../source/source.ts';
import { byId, shape } from '../testing/make.mjs';

const settled = () => new Promise(resolve => setTimeout(resolve, 120));
const isOn = (screen, tool) => screen.getByTestId(`board-tool-${tool}`).props.background === 'accent-soft';

test('Shift+Enter adds a step below, and Tab goes on downwards from there', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  keys.press('Shift+Enter');
  await screen.settle();
  const first = alive(source).filter(({ type }) => type === 'rectangle').at(-1);
  const login = byId(source.getState().drawing, 'login');
  assert.ok(first.y > login.y + login.height && Math.abs(first.x - login.x) < 1);
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  keys.press('Tab');
  await screen.settle();
  const second = alive(source).filter(({ type }) => type === 'rectangle').at(-1);
  assert.ok(second.y > first.y + first.height && Math.abs(second.x - first.x) < 1);
  source.close();
});

test('Space takes the hand and gives the tool back', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const keys = keysOf(screen);
  screen.press(screen.getByTestId('board-tool-pen'));
  keys.letter(' ');
  assert.ok(isOn(screen, 'hand'));
  await settled();
  keys.letter(' ');
  assert.ok(isOn(screen, 'pen'));
  source.close();
});

const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } };
const far = async () => {
  const words = { ...shape('word', 'text', 2000, 600, 60, 25), text: 'Far', originalText: 'Far', fontSize: 20 };
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, 200, 100), words]), version: '1' }) });
  await source.open();
  return source;
};

test('words too small to read come closer while they are typed, and the board goes back after', async () => {
  const source = await far();
  const screen = await open(source, phone);
  const before = middleOf(screen, 'a');
  screen.press(screen.getByTestId('board-word'));
  await screen.settle();
  screen.press(screen.getByTestId('board-selection-text'));
  await screen.settle();
  assert.ok(screen.getByTestId('board-text').props.fontSize >= 11.9);
  screen.press(screen.getByTestId('board-done'));
  await screen.settle();
  assert.deepEqual(middleOf(screen, 'a').map(Math.round), before.map(Math.round));
  source.close();
});

test('on a phone a finger on empty paper moves the board', async () => {
  const source = await seeded();
  const screen = await open(source, phone);
  const [x, y] = middleOf(screen, 'login');
  drag(screen, [200, 600], [200, 520], { pointerType: 'touch', width: 390 });
  await screen.settle();
  const [nextX, nextY] = middleOf(screen, 'login');
  assert.ok(Math.abs(nextX - x) < 1 && nextY < y - 30);
  assert.equal(source.getState().selectedIds.length, 0);
  source.close();
});

test('a picture pressed twice is cropped, Escape puts it back, and a press outside keeps the cut', async () => {
  const crop = { x: 0, y: 0, width: 400, height: 200, naturalWidth: 400, naturalHeight: 400 };
  const picture = { ...shape('pic', 'image', 0, 0, 400, 200), fileId: 'file', status: 'saved', scale: [1, 1], crop };
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: fileOf([picture]), version: '1' }) });
  await source.open();
  const screen = await open(source, broad);
  const keys = keysOf(screen);
  const now = () => byId(source.getState().drawing, 'pic');
  const [x, y] = middleOf(screen, 'pic');
  const cut = async () => {
    tap(screen, [x, y], 2);
    await screen.settle();
    drag(screen, [x + 200, y], [x + 100, y]);
    await screen.settle();
  };
  await cut();
  assert.deepEqual([now().width, now().crop.width], [300, 300]);
  keys.press('Escape');
  await screen.settle();
  assert.deepEqual([now().x, now().width, now().crop], [0, 400, crop]);
  await cut();
  tap(screen, [x, y + 330]);
  drag(screen, [x, y], [x + 40, y]);
  await screen.settle();
  assert.deepEqual([now().crop.width, Math.round(now().x)], [300, 40], 'the picture moves again');
  await cut();
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  keys.press('Escape');
  await screen.settle();
  assert.deepEqual([now().crop.width, Math.round(now().x)], [300, 40], 'Escape leaves alone what came before the cropping');
  source.close();
});

/** A board with one picture on it, and how the picture stands. */
const pictureBoards = {
  async 'of a source'(picture) {
    const source = createHuapingSource({ key: 'flow', load: async () => ({ text: fileOf([picture]), version: '1' }) });
    await source.open();
    return { screen: await open(source, broad), now: () => byId(source.getState().drawing, 'pic') };
  },
  async 'that the page holds'(picture) {
    const screen = await renderPage(
      linked => `import { useLocal } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
const plan = ${JSON.stringify(fileOf([picture]))};
export function render() {
  const last = useLocal(plan);
  return <page><HuapingEditor defaultDrawing={plan} onChange={drawing => last.set(JSON.stringify(drawing))} label="Flow" data-testid="board" className="grow" /><text data-testid="last">{last.value}</text></page>;
}`,
      { env: broad },
    );
    await screen.settle();
    layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
    return { screen, now: () => byId(JSON.parse(screen.getByTestId('last').text), 'pic') };
  },
};
for (const [where, board] of Object.entries(pictureBoards))
  for (const by of ['Escape', 'Undo'])
    test(`a picture cropped there and back is as before the cropping: ${by} touches nothing else by mistake, on a board ${where}`, async () => {
      const crop = { x: 0, y: 0, width: 400, height: 200, naturalWidth: 400, naturalHeight: 400 };
      const { screen, now } = await board({ ...shape('pic', 'image', 0, 0, 400, 200), fileId: 'file', status: 'saved', scale: [1, 1], crop });
      const keys = keysOf(screen);
      const look = () => [Math.round(now().x), Math.round(now().width), Math.round(now().crop.width)];
      const [x, y] = middleOf(screen, 'pic');
      const does = async (from, to) => {
        drag(screen, [x + from, y], [x + to, y]);
        await screen.settle();
      };
      await does(0, 40);
      assert.deepEqual(look(), [40, 400, 400]);
      tap(screen, [x + 40, y], 2);
      await screen.settle();
      await does(240, 140);
      assert.deepEqual(look(), [40, 300, 300], 'it is cropped');
      await does(140, 240);
      assert.deepEqual(look(), [40, 400, 400], 'and back');
      if (by === 'Undo') {
        screen.press(screen.getByTestId('board-undo'));
        await screen.settle();
        assert.deepEqual(look(), [0, 400, 400], 'the move is what there is to take back');
      }
      keys.press('Escape');
      await screen.settle();
      assert.deepEqual(look(), [by === 'Undo' ? 0 : 40, 400, 400], 'Escape leaves what came before the cropping');
      if (by === 'Undo') {
        screen.press(screen.getByTestId('board-redo'));
        await screen.settle();
        assert.deepEqual(look(), [40, 400, 400], 'and what there is to bring back');
      }
    });
