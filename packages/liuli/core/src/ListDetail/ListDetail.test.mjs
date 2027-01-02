import { scrollPanes } from '../testing/paneScroll.mjs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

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

function assertHiddenPane({ props }) {
  assert.notEqual(props.display, 'none');
  assert.deepEqual([props.position, props.opacity, props.inert, props.ariaHidden, props.pointerEvents], ['absolute', 0, 1, 1, 'none']);
}

test('Orders, phone: a row opens its record over the list, which stays mounted; the back button returns', async () => {
  const screen = await renderExample('ListDetail/ListDetail', 'Orders', phone);
  assertHiddenPane(panes(screen, 'orders')[1]);
  screen.press(screen.getByTestId('order-ord-101'));
  assertHiddenPane(panes(screen, 'orders')[0]);
  const heading = screen.queryAll(n => n.tag === 'text' && n.props.role === 'heading')[0];
  assert.equal(textOf(heading), 'Order #101');
  const back = screen.getByTestId('orders-back');
  assert.equal(back.props.ariaLabel, 'Orders', 'named for where it leads');
  screen.press(back);
  assertHiddenPane(panes(screen, 'orders')[1]);
  assert.notEqual(panes(screen, 'orders')[0].props.display, 'none');
  assert.notEqual(panes(screen, 'orders')[0].props.inert, 1);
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
  assertHiddenPane(panes(screen, 'workspace')[0]);
  assert.equal(toggle().props.ariaLabel, 'Show Mail', 'named for what it will do');
  assert.ok(inside(toggle(), screen.getByTestId('workspace-detail')), 'where the list stood');
  assert.equal(textOf(screen.getByTestId('workspace-title')), 'Inbox', 'the detail keeps its record');
  screen.press(toggle());
  assert.notEqual(panes(screen, 'workspace')[0].props.display, 'none');
  assert.notEqual(panes(screen, 'workspace')[0].props.inert, 1);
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

const records = `
  import { useElement, useEnv, useLocal } from '@lingxia/view';
  import { ListDetail } from '@liulidesign/core/ListDetail';

  function Pane({ name }) {
    const count = useLocal(0);
    const draft = useLocal('');
    const field = useElement();
    const button = useElement();
    return <view>
      {name !== 'actions' && <view className="h-400" />}
      <button ref={button} data-testid={name} onClick={() => count.set(count.value + 1)}>{count.value}</button>
      <input ref={field} data-testid={name + '-draft'} aria-label={name} bind={draft} />
      <text data-testid={name + '-size'}>{useEnv().sizeClass}</text>
    </view>;
  }

  export function render() {
    const selected = useLocal(null);
    return <page>
      <ListDetail bind={selected} listLabel="Rows" collapsible resizable data-testid="rows">
        <ListDetail.List>
          <Pane name="list" />
          <button data-testid="first" onClick={() => selected.set('a')}>First</button>
          <button data-testid="second" onClick={() => selected.set('b')}>Second</button>
        </ListDetail.List>
        <ListDetail.Detail placeholder={<scroll><Pane name="empty" /></scroll>} actions={<Pane name="actions" />}>
          <Pane name="detail" />
        </ListDetail.Detail>
      </ListDetail>
    </page>;
  }`;

function paneState(screen, name) {
  const button = screen.getByTestId(name);
  const field = screen.getByTestId(name + '-draft');
  assert.equal(textOf(screen.getByTestId(name + '-size')), 'compact');
  assert.ok(button.props.elementId && field.props.elementId);
  return { count: textOf(button), draft: field.props.inputValue, button: button.props.elementId, field: field.props.elementId };
}

test('List and selected detail keep edits and element ids through width, folds and collapse', async () => {
  const screen = await renderPage(records, wide);
  const press = id => screen.press(screen.getByTestId(id));
  press('first');
  for (const name of ['list', 'detail', 'actions']) {
    press(name);
    screen.type(screen.getByTestId(name + '-draft'), name + ' draft');
  }
  const state = () => ['list', 'detail', 'actions'].map(name => paneState(screen, name));
  const before = state();
  const checkScroll = scrollPanes(screen, 42, 137);
  const scrolls = () => screen.queryAll(n => n.tag === 'scroll').map(n => n.key);
  assert.deepEqual(scrolls(), ['', 'a']);
  const flat = { env: { ...wide.env, hinge: null } };
  const half = { env: { ...wide.env, hinge: { x: 0, y: 370, width: 1024, height: 16, orientation: 'horizontal', posture: 'half-opened' } } };
  for (const next of [phone, wide, fold('rtl'), flat, half, flat]) {
    screen.rerender(next);
    checkScroll();
    assert.deepEqual(state(), before);
    assert.deepEqual(scrolls(), ['', 'a']);
    assert.equal(screen.getByTestId('rows-detail').props.stateStyles?.starting, undefined);
  }
  for (const hidden of [true, false]) {
    press('rows-sidebar');
    checkScroll();
    assert.deepEqual(state(), before);
    assert.deepEqual(scrolls(), ['', 'a']);
    assert.equal(screen.queryAll(n => n.testId === 'rows-handle').length, hidden ? 0 : 1);
  }
  press('rows-sidebar');
  for (const next of [phone, wide]) {
    screen.rerender(next);
    assertHiddenPane(panes(screen, 'rows')[0]);
    checkScroll();
    assert.deepEqual(state(), before);
  }
  press('rows-sidebar');
  press('second');
  assert.deepEqual(scrolls(), ['', 'b']);
  assert.deepEqual(paneState(screen, 'list'), before[0]);
  const fresh = paneState(screen, 'detail');
  assert.deepEqual([fresh.count, fresh.draft], ['0', '']);
  assert.notEqual(fresh.field, before[1].field);
  assert.notEqual(fresh.button, before[1].button);
});

test('Only choosing a row and going Back slide the panes, and a phone hides the placeholder', async () => {
  const screen = await renderPage(records, phone);
  const noDetail = () => {
    assert.equal(screen.queryAll(n => ['detail', 'actions', 'rows-back'].includes(n.testId)).length, 0);
    assertHiddenPane(panes(screen, 'rows')[1]);
  };
  noDetail();
  screen.press(screen.getByTestId('list'));
  screen.type(screen.getByTestId('list-draft'), 'remember');
  const list = paneState(screen, 'list');
  screen.press(screen.getByTestId('first'));
  const selected = screen.getByTestId('rows-detail');
  assert.ok(selected.props.stateStyles.starting);
  assert.ok(selected.props.stateStyles.exit);
  assert.deepEqual(paneState(screen, 'list'), list);
  screen.rerender(wide);
  const widened = screen.getByTestId('rows-detail');
  assert.equal(widened.key, selected.key);
  assert.equal(widened.props.stateStyles?.exit, undefined);
  screen.rerender(phone);
  assert.equal(screen.getByTestId('rows-detail').props.stateStyles?.starting, undefined);
  screen.requestLeave('back');
  noDetail();
  assert.notEqual(screen.getByTestId('rows-detail').key, selected.key);
  assert.ok(screen.getByTestId('rows-list').props.stateStyles.starting);
  assert.deepEqual(paneState(screen, 'list'), list);
  screen.rerender(wide);
  assert.ok(screen.getByTestId('empty'));
  screen.rerender(phone);
  noDetail();
  assert.equal(screen.getByTestId('rows-list').props.stateStyles?.starting, undefined);
  assert.deepEqual(paneState(screen, 'list'), list);
});

test('The placeholder mounts when the empty detail appears and unmounts when a record opens', async () => {
  const screen = await renderPage(records, phone);
  const absent = () => assert.equal(screen.queryAll(node => node.testId === 'empty').length, 0);
  absent();
  screen.rerender(wide);
  screen.type(screen.getByTestId('empty-draft'), 'discard');
  screen.press(screen.getByTestId('first'));
  absent();
  screen.rerender(phone);
  absent();
  screen.requestLeave('back');
  absent();
  screen.rerender(wide);
  assert.equal(paneState(screen, 'empty').draft, '');
});

test('With no selection the list and placeholder keep edits and offsets while hidden and across widths', async () => {
  const screen = await renderPage(records, wide);
  for (const name of ['list', 'empty']) {
    screen.press(screen.getByTestId(name));
    screen.type(screen.getByTestId(name + '-draft'), name + ' draft');
  }
  const state = () => ['list', 'empty'].map(name => paneState(screen, name));
  const before = state();
  const checkScroll = scrollPanes(screen, 67, 103);
  for (const collapsed of [false, true]) {
    if (collapsed) screen.press(screen.getByTestId('rows-sidebar'));
    for (const next of [phone, wide, fold('ltr'), { env: { ...wide.env, hinge: null } }]) {
      screen.rerender(next);
      checkScroll();
      assert.deepEqual(state(), before);
      const [list, detail] = panes(screen, 'rows');
      assert.equal(list.props.inert === 1, collapsed && next !== phone);
      assert.equal(detail.props.ariaHidden === 1, next === phone);
      assert.equal(detail.props.inert === 1, next === phone);
    }
  }
});
