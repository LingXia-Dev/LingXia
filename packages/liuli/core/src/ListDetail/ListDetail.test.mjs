import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wide = { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } };
const fold = (direction) => ({
  env: {
    sizeClass: 'regular',
    direction,
    viewport: { width: 728, height: 868 },
    hinge: { x: 336, y: 0, width: 12, height: 868, orientation: 'vertical', posture: 'flat' },
  },
});
const phone = { env: { sizeClass: 'compact', viewport: { width: 393, height: 852 } } };
const panes = (screen, id) => [screen.queryAll(n => n.testId === `${id}-list`)[0], screen.queryAll(n => n.testId === `${id}-detail`)[0]];

test('Orders, wide: the list and the placeholder side by side, each a named group; a row opens its record', async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Orders', wide);
  const [list, detail] = panes(screen, 'orders');
  assert.deepEqual([list.props.width, list.props.role, list.props.ariaLabel], [360, 'group', 'Orders']);
  assert.ok(textOf(detail).includes('Choose an order'));
  assert.equal(screen.queryAll(n => n.testId === 'orders-actions').length, 0, 'no actions while nothing is chosen');
  screen.press(screen.getByTestId('order-ord-102'));
  assert.ok(textOf(screen.getByTestId('order-detail')).includes('Warehouse pickup'));
  assert.equal(panes(screen, 'orders')[1].props.ariaLabel, 'Order #102');
  assert.ok(screen.getByTestId('orders-actions'), 'the record\'s actions, outside its scroll');
});

test('Each pane scrolls on its own; the detail\'s scroll starts over for each new choice', async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Orders', wide);
  screen.press(screen.getByTestId('order-ord-101'));
  const scrolls = () => screen.queryAll(n => n.tag === 'scroll');
  assert.equal(scrolls().length, 2);
  const first = scrolls()[1];
  screen.press(screen.getByTestId('order-ord-103'));
  assert.notEqual(scrolls()[1], first, 'a new scroll for a new record');
});

test('At a fold the list takes the start leaf, in either direction, and the detail starts past the crease', async () => {
  for (const [direction, width] of [['ltr', 336], ['rtl', 728 - 336 - 12]]) {
    const screen = await renderExample('ListDetail/ListDetail', 'Orders', fold(direction));
    const [list, detail] = panes(screen, 'orders');
    assert.equal(list.props.width, width, direction);
    assert.equal(detail.props.marginInlineStart, 12, direction);
  }
});

test('Orders, phone: a row opens its record over the list, which stays mounted; the back button returns', async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Orders', phone);
  assert.equal(panes(screen, 'orders')[1], undefined);
  screen.press(screen.getByTestId('order-ord-101'));
  assert.equal(panes(screen, 'orders')[0].props.display, 'none');
  const heading = screen.queryAll(n => n.tag === 'text' && n.props.role === 'heading')[0];
  assert.equal(textOf(heading), 'Order #101');
  const back = screen.getByTestId('orders-back');
  assert.equal(back.props.ariaLabel, 'Orders', 'named for where it leads');
  screen.press(back);
  assert.equal(panes(screen, 'orders')[1], undefined);
  assert.notEqual(panes(screen, 'orders')[0].props.display, 'none');
});

test('Workspace: `value` with `onChange` drives it, and the detail is capped for prose', async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Workspace', wide);
  assert.equal(textOf(screen.getByTestId('workspace-title')), 'Inbox');
  const inner = screen.getByTestId('workspace-title').parent;
  assert.equal(inner.props.maxWidth, 784);
  assert.equal(screen.getByTestId('workspace-list').props.width, 200);
});

const inside = (node, pane) => { for (let at = node; at; at = at.parent) if (at === pane) return true; return false; };

test('Workspace: the sidebar button hides the list from the list itself, and brings it back from the detail; a phone has none', async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Workspace', wide);
  const toggle = () => screen.getByTestId('workspace-sidebar');
  assert.equal(toggle().props.ariaLabel, 'Hide Mail');
  assert.ok(inside(toggle(), screen.getByTestId('workspace-list')), 'on the list it hides');
  screen.press(toggle());
  assert.equal(panes(screen, 'workspace')[0].props.display, 'none');
  assert.equal(toggle().props.ariaLabel, 'Show Mail', 'named for what it will do');
  assert.ok(inside(toggle(), screen.getByTestId('workspace-detail')), 'where the list stood');
  assert.equal(textOf(screen.getByTestId('workspace-title')), 'Inbox', 'the detail keeps its record');
  screen.press(toggle());
  assert.notEqual(panes(screen, 'workspace')[0].props.display, 'none');
  const small = await renderExample('ListDetail/ListDetail', 'Workspace', phone);
  assert.equal(small.queryAll(n => n.testId === 'workspace-sidebar').length, 0);
});

test("Workspace: the list's edge drags its width between its bounds, leaves the detail its room, and steps with the keys", async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Workspace', wide);
  screen.layout(screen.getByTestId('workspace'), { width: 600, height: 360 });
  const handle = () => screen.getByTestId('workspace-handle');
  const list = () => screen.getByTestId('workspace-list');
  assert.equal(list().props.width, 200);
  assert.equal(handle().props.ariaLabel, 'Resize Mail');
  assert.equal(handle().props.cursor, 'col-resize');
  const at = { width: 12, height: 360, y: 100 };
  screen.pointer(handle(), { ...at, phase: 'down', x: 6, pointerType: 'mouse' });
  screen.pointer(handle(), { ...at, phase: 'move', x: 66, pointerType: 'mouse' });
  assert.equal(list().props.width, 260, 'a drag toward the detail widens the list');
  screen.pointer(handle(), { ...at, phase: 'move', x: 600, pointerType: 'mouse' });
  assert.equal(list().props.width, 280, 'the detail keeps 320 pt of the 600');
  screen.pointer(handle(), { ...at, phase: 'up', x: -300, pointerType: 'mouse' });
  assert.equal(list().props.width, 160, 'no narrower than its bound');
  screen.adjust(handle(), 'increment');
  assert.equal(list().props.width, 176, 'a key steps it by 16 pt');
  screen.press(screen.getByTestId('workspace-sidebar'));
  assert.equal(screen.queryAll(node => node.testId === 'workspace-handle').length, 0, 'a hidden list has no edge');
});

test('Side by side the panes show the floor of their page; on a phone, where one slides over the other, both are opaque', async () => {
  const grounds = async at => {
    const screen = await renderExample('ListDetail/ListDetail', 'Orders', at);
    const list = panes(screen, 'orders')[0].props.background;
    screen.press(screen.getByTestId('order-ord-101'));
    return [list, panes(screen, 'orders')[1].props.background];
  };
  assert.deepEqual(await grounds(wide), [undefined, undefined]);
  assert.deepEqual(await grounds(phone), ['canvas', 'canvas']);
});
