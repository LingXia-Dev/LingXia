// A board on a page, and hands and keys for it.
import assert from 'node:assert/strict';
import { layBoard, renderPage } from './harness.mjs';
import { createHuapingSource } from '../source/source.ts';
import { flow } from './make.mjs';

export const wide = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1000, height: 700 } };
/** Room for the style panel beside the drawing. */
export const broad = { ...wide, viewport: { width: 1280, height: 700 } };
export const at = { width: 1000, height: 700 };
export const named = (screen, label) => screen.queryAll(node => node.props.ariaLabel === label);
export const one = (screen, label) => {
  const [hit] = named(screen, label);
  assert.ok(hit, `nothing named "${label}"`);
  return hit;
};
export const surface = screen => screen.getByTestId('board-surface');
export const alive = source => source.getState().drawing.elements.filter(({ isDeleted }) => !isDeleted);
export const texts = drawings => drawings.flatMap(({ texts: words }) => words);

export function drag(screen, from, to, keys = {}) {
  const send = (phase, [x, y], more = {}) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...keys, ...more });
  send('down', from);
  send('move', [(from[0] + to[0]) / 2, (from[1] + to[1]) / 2]);
  send('move', to);
  send('up', to, { taps: 0 });
}
export const tap = (screen, [x, y], taps = 1, keys = {}) => {
  screen.pointer(surface(screen), { phase: 'down', x, y, pointerType: 'mouse', ...at, ...keys });
  screen.pointer(surface(screen), { phase: 'up', x, y, pointerType: 'mouse', taps, ...at, ...keys });
};
/** Opens the board's menu at a place on it and presses one of its entries. */
export async function fromMenu(screen, [x, y], entry) {
  screen.pointer(surface(screen), { phase: 'hover', x, y, pointerType: 'mouse', ...at });
  screen.fire(surface(screen).parent, 'onContextMenu', JSON.stringify({ pageX: x, pageY: y, pointer: 'mouse' }));
  await screen.settle();
  screen.press(screen.getByTestId(`board-menu-${entry}`));
  await screen.settle();
}
/** The middle of an element on screen, from the box a screen reader gets. */
export const middleOf = (screen, id) => {
  const { props, parent } = screen.getByTestId(`board-${id}`);
  const [dx, dy] = parent.props.transform.translate;
  return [props.insetLeft + props.width / 2 + dx, props.insetTop + props.height / 2 + dy];
};

/** The editor of `source`; `props` is more of what the page gives it, as it is written there. */
export async function open(source, env = wide, actions = {}, props = '') {
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  return <page><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" label="Flow" data-testid="board" className="grow" ${props} /></page>;
}
`,
    { env, actions, channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  layBoard(screen, 'board', env.viewport?.width ?? at.width, at.height);
  return screen;
}
export const fileOf = elements => JSON.stringify({ type: 'excalidraw', version: 2, elements });
/** `lx.storage` for as long as a test. */
export const device = () => {
  const kept = new Map();
  return { kept, get: async key => structuredClone(kept.get(key) ?? null), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) };
};
export async function seeded(options = {}) {
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: fileOf(flow().elements), version: '1' }), ...options });
  await source.open();
  return source;
}
export const press = (screen, label) => {
  let node = screen.getByText(label);
  while (node.tag !== 'button') node = node.parent;
  screen.press(node);
};

export const keysOf = screen => {
  const field = () => screen.getByTestId('board-keys');
  return {
    press: key => {
      screen.key(field(), key);
      screen.advance(1);
    },
    letter: letter => screen.type(field(), letter),
    undo: () => screen.undo(field()),
    redo: () => screen.redo(field()),
    copy: () => screen.copy(field()),
    cut: () => screen.cut(field()),
    selectAll: () => screen.selectAll(field()),
    paste: clipboard => screen.paste(field(), clipboard),
  };
};

/** Saves while the page can answer: a save asks it for the words being typed. */
export async function saved(screen, source) {
  const saving = source.save();
  await screen.settle();
  const result = await saving;
  await screen.settle();
  return result;
}
