import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, useLocal, reset, hasLocalUpdates } from '../src/internal.js';
import { decode } from './support/wire.mjs';
import { compileUtilities } from '../compiler/tailwind.mjs';
import { configureClasses } from '../src/style/classes.js';

const render = (view, env = {}) => { const out = decode(prepare(view, { env })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
const event = (phase, index = 0, velocity = 0) => JSON.stringify({ phase, index, velocity });

test('drag sends its axis, points and bound index; its events reach the callbacks and the cell', () => {
  reset();
  const seen = [];
  let cell;
  const view = () => {
    cell = useLocal(1);
    return h('page', {}, h('view', { drag: 'y', dragSnapPoints: [0, '50%', 240], snapBind: cell, 'aria-label': 'Panel', 'data-testid': 'p',
      onDragStart: () => seen.push('start'), onDragEnd: ({ index, velocity }) => seen.push({ index, velocity }) }));
  };
  const panel = byId(render(view), 'p');
  assert.deepEqual(panel.props.drag, { axis: 'y', points: [0, '50%', 240], index: 1 });
  const handle = panel.props.onDragEvent;
  assert.equal(dispatch(handle, event('start')), true);
  assert.equal(dispatch(handle, event('end', 2, 812.5)), true);
  assert.deepEqual(seen, ['start', { index: 2, velocity: 812.5 }]);
  assert.equal(cell.value, 1, 'the cell follows the settle, not the release');
  dispatch(handle, event('settle', 2));
  assert.equal(cell.value, 2);
  assert.equal(byId(render(view), 'p').props.drag.index, 2);
  dispatch(byId(render(view), 'p').props.onDragEvent, event('settle', 9));
  assert.equal(cell.value, 2, 'an index past the points is ignored');
});

test('a dialog closed by its page reopens at the detent it opened at', () => {
  reset();
  let cell, open = true;
  const view = () => {
    cell = useLocal(1);
    return h('page', {}, h('dialog', { open, drag: 'y', dragSnapPoints: [0, '50%', '100%'], snapBind: cell,
      'aria-label': 'Sheet', 'data-testid': 'sheet' }));
  };
  dispatch(byId(render(view), 'sheet').props.onDragEvent, event('settle', 0));
  assert.equal(byId(render(view), 'sheet').props.drag.index, 0);
  open = false;
  render(view);
  assert.equal(hasLocalUpdates(), true, 'the close schedules the reset');
  render(view);
  assert.equal(cell.value, 1);
  open = true;
  assert.equal(byId(render(view), 'sheet').props.drag.index, 1);
});

test('drag props are checked where they are written', () => {
  reset();
  const panel = props => () => h('page', {}, h('view', { 'aria-label': 'Panel', ...props }));
  assert.throws(() => render(panel({ drag: 'z' })), /VIEW_PROP: drag is "x" or "y"/);
  assert.throws(() => render(panel({ drag: 'x', dragSnapPoints: [] })), /dragSnapPoints/);
  assert.throws(() => render(panel({ drag: 'x', dragSnapPoints: Array(9).fill(0) })), /1\.\.8/);
  assert.throws(() => render(panel({ drag: 'x', dragSnapPoints: ['50px'] })), /dragSnapPoints/);
  assert.throws(() => render(panel({ dragSnapPoints: [0] })), /belongs to an element with drag/);
  assert.throws(() => render(() => h('page', {}, h('view', { drag: 'x' }))), /VIEW_A11Y/);
  assert.throws(() => render(() => { const at = useLocal(3); return h('page', {}, h('view', { drag: 'x', dragSnapPoints: [0, 10], snapBind: at, 'aria-label': 'P' })); }),
    /out of range/);
  assert.throws(() => render(panel({ drag: 'x', snapBind: { value: 0 } })), /mounted number useLocal cell/);
});

test('a dialog that settles hidden closes; closedBy="none" keeps it; its backdrop fades with it', () => {
  reset();
  let closes = 0;
  const sheet = closedBy => () => h('page', {}, h('dialog', { open: true, onOpenChange: () => closes++, closedBy, drag: 'y',
    dragSnapPoints: [0, '100%'], 'aria-label': 'Filters', 'data-testid': 'sheet' }));
  const nodes = render(sheet('any'));
  assert.equal(byId(nodes, 'sheet-backdrop').props.dragScrim, 1);
  dispatch(byId(nodes, 'sheet').props.onDragEvent, JSON.stringify({ phase: 'settle', index: 1, velocity: 0, hidden: false }));
  assert.equal(closes, 0, 'only a hidden settle closes');
  dispatch(byId(render(sheet('any')), 'sheet').props.onDragEvent, JSON.stringify({ phase: 'settle', index: 1, velocity: 0, hidden: true }));
  assert.equal(closes, 1);
  dispatch(byId(render(sheet('none')), 'sheet').props.onDragEvent, JSON.stringify({ phase: 'settle', index: 1, velocity: 0, hidden: true }));
  assert.equal(closes, 1);
  assert.equal(byId(render(() => h('page', {}, h('dialog', { open: true, 'aria-label': 'Plain', 'data-testid': 'p' }))), 'p-backdrop').props.dragScrim, undefined);
});

test('a swipe row names the controls behind it; they carry their ids', () => {
  reset();
  const cell = { gridColumn: '1', gridRow: '1' };
  const nodes = render(() => h('page', {}, h('view', { style: { display: 'grid' } },
    h('button', { style: cell, id: 'del-1', 'data-testid': 'del', onClick: () => {} }, 'Delete'),
    h('button', { style: cell, 'data-testid': 'row', drag: 'x', dragSnapPoints: [0, -88], 'aria-actions': 'del-1', onClick: () => {} }, 'Groceries'))));
  assert.equal(byId(nodes, 'del').props.elementId, 'del-1');
  assert.equal(byId(nodes, 'row').props.ariaActions, 'del-1');
  assert.throws(() => render(() => h('page', {}, h('button', { 'aria-actions': 'x', onClick: () => {} }, 'Row'))), /aria-actions belongs to an element with drag or onPointer/);
  const surface = render(() => h('page', {}, h('view', { 'data-testid': 'card', 'aria-label': 'Card', 'aria-actions': 'next', onPointer: () => {} })));
  assert.equal(byId(surface, 'card').props.ariaActions, 'next');
  assert.throws(() => render(() => h('page', {}, h('button', { drag: 'x', dragSnapPoints: [0, 1], 'aria-actions': '  ', onClick: () => {} }, 'Row'))), /1\.\.8 element ids/);
  assert.throws(() => render(() => h('page', {}, h('button', { id: '', onClick: () => {} }, 'Row'))), /VIEW_ID/);
});

test('bind on a snapping scroll sends its snap index and takes the one it settles on', () => {
  reset();
  let cell;
  const view = () => { cell = useLocal(1); return h('page', {}, h('scroll', { 'data-testid': 's', snapBind: cell })); };
  const scroll = byId(render(view), 's');
  assert.equal(scroll.props.snapIndex, 1);
  assert.equal(dispatch(scroll.props.onSnapChange, '2'), true);
  assert.equal(cell.value, 2);
  dispatch(byId(render(view), 's').props.onSnapChange, '-1');
  assert.equal(cell.value, 2, 'a negative index is ignored');
  assert.throws(() => render(() => h('page', {}, h('scroll', { snapBind: { value: 0 } }))), /snap index/);
});

test('bare duration-*/ease-* time only a drag release: class changes keep Tailwind\'s no-transition', async () => {
  reset();
  configureClasses(await compileUtilities(new Set(['duration-500', 'ease-spring-bouncy', 'transition-transform', 'duration-200']), ''));
  const view = () => h('page', {},
    h('view', { drag: 'y', 'aria-label': 'Bare', 'data-testid': 'bare', className: 'duration-500 ease-spring-bouncy' }),
    h('view', { drag: 'y', 'aria-label': 'Ease', 'data-testid': 'ease', className: 'ease-spring-bouncy' }),
    h('view', { drag: 'y', 'aria-label': 'Own', 'data-testid': 'own', className: 'transition-transform duration-200' }),
    h('view', { 'data-testid': 'plain', className: 'duration-500' }));
  const nodes = render(view);
  const drag = id => byId(nodes, id).props.drag;
  assert.deepEqual(drag('bare').release, { durationMs: 500, easing: { spring: 0.25 } });
  assert.equal(byId(nodes, 'bare').props.transition, undefined, 'no transition record for class changes');
  assert.deepEqual(drag('ease').release, { durationMs: 300, easing: { spring: 0.25 } });
  assert.equal(drag('own').release, undefined, 'a transition-* class times the release itself');
  assert.equal(byId(nodes, 'plain').props.transition, undefined);
  assert.equal(byId(nodes, 'plain').props.drag, undefined);
});

test('snapIndex with onSnapIndexChange drives a snapping scroll and a drag detent from the page state', () => {
  reset();
  const heard = [];
  const scrollView = at => () => h('page', {}, h('scroll', { snapIndex: at, onSnapIndexChange: index => heard.push(['scroll', index]), 'data-testid': 's' }));
  const scroll = byId(render(scrollView(1)), 's');
  assert.equal(scroll.props.snapIndex, 1);
  assert.equal(dispatch(scroll.props.onSnapChange, '2'), true);
  dispatch(scroll.props.onSnapChange, '-1');
  assert.deepEqual(heard, [['scroll', 2]]);
  assert.equal(byId(render(scrollView(2)), 's').props.snapIndex, 2);

  const sheet = at => () => h('page', {}, h('view', { drag: 'y', dragSnapPoints: [0, 200], snapIndex: at, 'aria-label': 'Sheet', 'data-testid': 'd',
    onSnapIndexChange: index => heard.push(['drag', index]) }));
  const panel = byId(render(sheet(1)), 'd');
  assert.equal(panel.props.drag.index, 1);
  dispatch(panel.props.onDragEvent, event('settle', 0));
  dispatch(panel.props.onDragEvent, event('settle', 1));
  assert.deepEqual(heard.slice(1), [['drag', 0]]);

  for (const [props, pattern] of [
    [{ snapIndex: -1, onSnapIndexChange: () => {} }, /snapIndex is a snap point index/],
    [{ snapIndex: 0, snapBind: { value: 0 } }, /snapBind and snapIndex both set the snap index/],
    [{ onSnapIndexChange: () => {} }, /onSnapIndexChange reports the snap index you pass in snapIndex/],
    [{ snapIndex: 0 }, /snapIndex controls the position, so it needs onSnapIndexChange/],
  ]) assert.throws(() => render(() => h('page', {}, h('scroll', props))), pattern);
});

test('a controlled settle the page refuses springs back once; one it takes stays', () => {
  for (const [name, view, sent, settle] of [
    ['scroll', (at, heard) => () => h('page', {}, h('scroll', { snapIndex: at, onSnapIndexChange: heard, 'data-testid': 'e' })),
      node => node.props.snapIndex, (node, index) => dispatch(node.props.onSnapChange, String(index))],
    ['drag', (at, heard) => () => h('page', {}, h('view', { drag: 'y', dragSnapPoints: [0, 200, 400], snapIndex: at, 'aria-label': 'Sheet', 'data-testid': 'e', onSnapIndexChange: heard })),
      node => node.props.drag.index, (node, index) => dispatch(node.props.onDragEvent, event('settle', index))],
  ]) {
    reset();
    const heard = [];
    // Refused: the page keeps 0. One frame echoes the settled 2, the next sends 0, which springs back.
    let node = byId(render(view(0, index => heard.push(index))), 'e');
    assert.equal(sent(node), 0, name);
    settle(node, 2);
    assert.deepEqual(heard, [2], name);
    assert.equal(hasLocalUpdates(), true, `${name}: the refusal renders`);
    node = byId(render(view(0, index => heard.push(index))), 'e');
    assert.equal(sent(node), 2, `${name}: echo`);
    assert.equal(hasLocalUpdates(), true, `${name}: the echo asks for one more frame`);
    node = byId(render(view(0, index => heard.push(index))), 'e');
    assert.equal(sent(node), 0, `${name}: back to the page's index`);
    assert.equal(hasLocalUpdates(), false, `${name}: once per settle`);
    assert.equal(sent(byId(render(view(0, index => heard.push(index))), 'e')), 0, name);
    // Taken: the page moves to 1; no echo, no extra frame.
    settle(node, 1);
    node = byId(render(view(1, index => heard.push(index))), 'e');
    assert.equal(sent(node), 1, `${name}: taken`);
    assert.equal(hasLocalUpdates(), false, `${name}: no extra frame`);
    // A settle where the page already is asks for nothing.
    settle(node, 1);
    assert.equal(hasLocalUpdates(), false, name);
  }
});

test('a controlled settle waits for Logic: taken late stays put, refused or unanswered springs back once', async () => {
  const { configureActions, createView, takeActionRequests, receiveActionResponse } = await import('../src/internal.js');
  const { overlayTimer, takeOverlayTimers } = await import('../src/runtime/overlay.js');
  const { CEILING_MS } = await import('../src/runtime/snap.js');
  const shapes = [
    ['scroll', (at, heard) => () => h('page', {}, h('scroll', { snapIndex: at, onSnapIndexChange: heard, 'data-testid': 'e' })),
      node => node.props.snapIndex, (node, index) => dispatch(node.props.onSnapChange, String(index))],
    ['drag', (at, heard) => () => h('page', {}, h('view', { drag: 'y', dragSnapPoints: [0, 200, 400], snapIndex: at, 'aria-label': 'Sheet', 'data-testid': 'e', onSnapIndexChange: heard })),
      node => node.props.drag.index, (node, index) => dispatch(node.props.onDragEvent, event('settle', index))],
  ];
  for (const [name, view, sent, settle] of shapes) {
    const setup = () => {
      reset();
      configureActions({ __names: ['setAt'], __modes: { setAt: 'call' } });
      const { actions } = createView({}, {});
      const state = { data: Object.freeze({ at: 0 }) };
      const heard = index => { actions.setAt(index).catch(() => {}); };
      state.frame = () => { const node = byId(decode(prepare(view(state.data.at, heard), { env: {}, data: state.data })), 'e'); commit(); return node; };
      state.request = () => JSON.parse(takeActionRequests().at(-1)).id;
      return state;
    };
    const sentFrames = (state, n) => Array.from({ length: n }, () => sent(state.frame()));

    // Taken after three frames: the element holds 2 throughout and never visits 0.
    for (const wait of [0, 150]) {
      const s = setup();
      settle(s.frame(), 2);
      const id = s.request();
      assert.deepEqual(sentFrames(s, 3), [2, 2, 2], `${name}: holds while the action is out`);
      assert.equal(hasLocalUpdates(), false, `${name}: no polling while it waits`);
      if (wait) await new Promise(resolve => setTimeout(resolve, wait));
      s.data = Object.freeze({ at: 2 });
      receiveActionResponse({ v: 2, kind: 'res', id, ok: true });
      assert.equal(hasLocalUpdates(), true, `${name}: the reply renders`);
      assert.deepEqual(sentFrames(s, 2), [2, 2], `${name}: taken after ${wait} ms`);
      assert.equal(hasLocalUpdates(), false, name);
    }
    // The reply lands before its data: still waiting until the snapshot says 2.
    {
      const s = setup();
      settle(s.frame(), 2);
      const id = s.request();
      receiveActionResponse({ v: 2, kind: 'res', id, ok: true });
      assert.deepEqual(sentFrames(s, 2), [2, 2], `${name}: waits for the snapshot`);
      s.data = Object.freeze({ at: 2 });
      assert.deepEqual(sentFrames(s, 1), [2], `${name}: the snapshot takes it`);
    }
    // An unrelated snapshot while the action is out, then the reply, then its data: no visit to 0.
    {
      const s = setup();
      settle(s.frame(), 2);
      const id = s.request();
      sentFrames(s, 1);
      s.data = Object.freeze({ at: 0, tick: 1 });
      assert.deepEqual(sentFrames(s, 1), [2], `${name}: an unrelated snapshot does not decide`);
      receiveActionResponse({ v: 2, kind: 'res', id, ok: true });
      assert.deepEqual(sentFrames(s, 1), [2], `${name}: the reply waits for its own snapshot`);
      s.data = Object.freeze({ at: 2, tick: 1 });
      assert.deepEqual(sentFrames(s, 2), [2, 2], `${name}: taken`);
    }
    // Rejected: back to the page's index once the reply lands.
    {
      const s = setup();
      settle(s.frame(), 2);
      const id = s.request();
      assert.deepEqual(sentFrames(s, 1), [2], name);
      receiveActionResponse({ v: 2, kind: 'res', id, ok: false, error: { code: 'E_X', message: 'no' } });
      assert.deepEqual(sentFrames(s, 2), [0, 0], `${name}: a rejection springs back once`);
      assert.equal(hasLocalUpdates(), false, name);
    }
    // Rejected before any frame echoed the settled index: the first frame already carries the
    // page's index, with no follow-up frame to lose.
    {
      const s = setup();
      settle(s.frame(), 2);
      const id = s.request();
      receiveActionResponse({ v: 2, kind: 'res', id, ok: false, error: { code: 'E_X', message: 'no' } });
      assert.deepEqual(sentFrames(s, 2), [0, 0], `${name}: an early rejection sends the page's index`);
      assert.equal(hasLocalUpdates(), false, name);
    }
    // Resolved with a snapshot that keeps 0: refused.
    {
      const s = setup();
      settle(s.frame(), 2);
      const id = s.request();
      sentFrames(s, 1);
      s.data = Object.freeze({ at: 0, other: 1 });
      receiveActionResponse({ v: 2, kind: 'res', id, ok: true });
      assert.deepEqual(sentFrames(s, 2), [0, 0], `${name}: a kept index springs back`);
    }
    // Never answered: the ceiling closes the window.
    {
      const s = setup();
      takeOverlayTimers();
      settle(s.frame(), 2);
      s.request();
      const [[token, ms]] = JSON.parse(takeOverlayTimers());
      assert.equal(ms, CEILING_MS, name);
      assert.deepEqual(sentFrames(s, 2), [2, 2], name);
      await new Promise(resolve => setTimeout(resolve, CEILING_MS));
      assert.equal(overlayTimer(token), true, `${name}: the ceiling repaints`);
      assert.deepEqual(sentFrames(s, 2), [0, 0], `${name}: a hung action springs back once`);
      assert.equal(overlayTimer(token), false, name);
    }
    // A second swipe during the window replaces the first settle.
    {
      const s = setup();
      settle(s.frame(), 2);
      const first = s.request();
      assert.deepEqual(sentFrames(s, 1), [2], name);
      settle(s.frame(), 1);
      const second = s.request();
      receiveActionResponse({ v: 2, kind: 'res', id: first, ok: false, error: { code: 'E_X', message: 'stale' } });
      assert.deepEqual(sentFrames(s, 2), [1, 1], `${name}: the older reply does not decide the newer settle`);
      s.data = Object.freeze({ at: 1 });
      receiveActionResponse({ v: 2, kind: 'res', id: second, ok: true });
      assert.deepEqual(sentFrames(s, 2), [1, 1], `${name}: the newer settle is taken`);
    }
  }
});
