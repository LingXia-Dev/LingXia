import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, listTag, List, prepare, prepareWindows, commit, discard, dispatch, useLocal, useId, useView, reset } from '../src/internal.js';
import { escapeOverlay } from '../src/runtime/overlay.js';
import { interest, ownedPopovers, closeOrphans } from '../src/runtime/toplayer.js';
import { page } from '../src/runtime/state.js';
import { hasLocalUpdates } from '../src/runtime/hooks.js';
import { takeActionErrors, takeHandlerFailure } from '../src/runtime/actions.js';
import { compileUtilities } from '../compiler/tailwind.mjs';
import { configureClasses } from '../src/style/classes.js';
import { decode } from './support/wire.mjs';
import { Fragment } from '../src/runtime/nodes.js';

const render = (view, env = {}) => { const out = decode(prepare(view, { env })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('an open dialog is a top-layer box with a backdrop, a modal role and auto margins', () => {
  reset();
  let close = 0;
  const view = () => h('page', {}, h('view', { style: { flexDirection: 'row' } },
    h('dialog', { open: true, onOpenChange: () => close++, closedBy: 'any', 'aria-label': 'Delete?', 'data-testid': 'd', style: { marginTop: 'auto' } }, h('text', {}, 'Sure?'))));
  const nodes = render(view, { keyboard: { height: 300 } });
  const panel = byId(nodes, 'd'), backdrop = byId(nodes, 'd-backdrop');
  const layer = nodes.find(node => node.children.includes(panel));
  assert.equal(layer.props.topLayer, 1);
  assert.equal(layer.props.position, 'absolute');
  assert.equal(layer.props.insetBottom, 300, 'it rises with the keyboard');
  assert.equal(panel.props.role, 'dialog');
  assert.equal(panel.props.ariaLabel, 'Delete?');
  assert.equal(panel.props.marginBottom, 'auto');
  assert.equal(backdrop.props.ariaHidden, 1);
  dispatch(backdrop.props.onClick);
  assert.equal(close, 1, 'closedBy="any" closes on a backdrop tap');
  assert.equal(escapeOverlay(), true);
  assert.equal(close, 2, 'Escape is a close request');
});

test('a <dialog> is modal; a popover with role="dialog" is not unless aria-modal says so', () => {
  reset();
  const view = modal => () => h('page', {},
    h('dialog', { open: true, 'aria-label': 'Delete?', 'data-testid': 'd' }, h('text', {}, 'Sure?')),
    h('popover', { id: 'p', mode: 'auto', open: true, role: 'dialog', 'aria-label': 'Filters', 'aria-modal': modal, 'data-testid': 'p' }, h('text', {}, 'Filters')));
  let nodes = render(view(undefined));
  assert.equal(byId(nodes, 'd').props.modal, 1);
  assert.equal(byId(nodes, 'p').props.role, 'dialog');
  assert.equal(byId(nodes, 'p').props.modal, undefined, 'a popover dialog is non-modal');
  reset();
  nodes = render(view(true));
  assert.equal(byId(nodes, 'p').props.modal, 1, 'aria-modal makes it modal');
});

test('autoFocus={false} on a popover tells the core to leave focus where it is; a modal one must take it', () => {
  reset();
  const view = autoFocus => () => h('page', {},
    h('popover', { id: 'p', open: true, role: 'dialog', 'aria-label': 'Suggestions', autoFocus, 'data-testid': 'p' }, h('button', {}, 'Use')));
  assert.equal(byId(render(view(false)), 'p').props.noAutoFocus, 1);
  reset();
  assert.equal(byId(render(view(undefined)), 'p').props.noAutoFocus, undefined, 'unset, a dialog popover takes focus as before');
  const refused = (attrs, pattern) => { reset(); assert.throws(() => prepare(() => h('page', {}, h('popover', { id: 'q', open: true, ...attrs }))), pattern); };
  refused({ autoFocus: 'no' }, /autoFocus is a boolean/);
  refused({ role: 'dialog', 'aria-label': 'Rename', 'aria-modal': true, autoFocus: false }, /a modal popover keeps focus inside it/);
  refused({ role: 'menu', 'aria-label': 'Actions', autoFocus: false }, /a menu takes focus on opening/);
  refused({ mode: 'hint', autoFocus: false }, /a hint never takes focus/);
});

test('role="dialog" needs a popover view, aria-modal a dialog, and a <dialog> stays modal', () => {
  const refused = (props, pattern) => { reset(); assert.throws(() => prepare(() => h('page', {}, h(props.tag, props.attrs))), pattern); };
  refused({ tag: 'view', attrs: { role: 'dialog', 'aria-label': 'Panel' } }, /role="dialog" goes on a <popover>/);
  refused({ tag: 'popover', attrs: { id: 'p', 'aria-modal': true } }, /aria-modal belongs on a <popover role="dialog">/);
  refused({ tag: 'dialog', attrs: { open: true, 'aria-label': 'Delete?', 'aria-modal': false } }, /a <dialog> is always modal/);
});

test('a closed dialog renders nothing; closedBy="none" ignores Escape and the backdrop', () => {
  reset();
  let close = 0;
  const shown = { value: false };
  const view = () => h('page', {}, h('dialog', { open: shown.value, onOpenChange: () => close++, closedBy: 'none', 'aria-label': 'Busy', 'data-testid': 'd' }));
  assert.equal(byId(render(view), 'd'), undefined);
  shown.value = true;
  const nodes = render(view);
  dispatch(byId(nodes, 'd-backdrop').props.onClick);
  assert.equal(escapeOverlay(), false);
  assert.equal(close, 0);
  assert.throws(() => render(() => h('page', {}, h('dialog', { open: true }))), /VIEW_A11Y/);
});

test('a bound dialog closes itself on a close request; onCloseRequest hears the reason and may keep it', () => {
  reset();
  const heard = [];
  let keep = false;
  const view = () => {
    const open = useLocal(true);
    return h('page', {}, h('dialog', { bind: open, closedBy: 'any', 'aria-label': 'Filters', 'data-testid': 'd',
      onOpenChange: next => heard.push(next), onCloseRequest: event => { heard.push(event.reason); if (keep) event.preventDefault(); } }, h('text', {}, 'x')));
  };
  keep = true;
  dispatch(byId(render(view), 'd-backdrop').props.onClick);
  assert.ok(byId(render(view), 'd'), 'kept open');
  keep = false;
  assert.equal(escapeOverlay('back'), true);
  assert.equal(byId(render(view), 'd'), undefined, 'the bound local took false');
  assert.deepEqual(heard, ['backdrop', 'back', false]);
  assert.throws(() => render(() => h('page', {}, h('dialog', { 'aria-label': 'x' }))), /VIEW_PROP: a <dialog> takes open or bind/);
  assert.throws(() => render(() => h('page', {}, h('dialog', { open: true, bind: useLocal(true), 'aria-label': 'x' }))), /VIEW_PROP: bind on a <dialog> takes a mounted boolean useLocal cell, without open/);
  assert.throws(() => render(() => h('page', {}, h('dialog', { open: true, onClose() {}, 'aria-label': 'x' }))), /onClose is not a property of <dialog>/);
  assert.throws(() => render(() => h('page', {}, h('dialog', { open: true, closedBy: 'none', onCloseRequest() {}, 'aria-label': 'x' }))), /closedBy="none"> takes no close request/);
});

test('onOpenChange follows a popover whether it is bound, controlled or left to its invokers', () => {
  reset();
  const heard = [];
  let controlled = false;
  const view = () => {
    const bound = useLocal(false);
    return h('page', {},
      h('button', { popoverTarget: 'b', 'data-testid': 'open-b' }, 'B'),
      h('button', { popoverTarget: 'c', 'data-testid': 'open-c' }, 'C'),
      h('button', { popoverTarget: 'u', 'data-testid': 'open-u' }, 'U'),
      h('popover', { id: 'b', mode: 'manual', bind: bound, onOpenChange: next => heard.push(`b ${next}`), 'data-testid': 'b' }, h('text', {}, 'b')),
      h('popover', { id: 'c', mode: 'manual', open: controlled, onOpenChange: next => { heard.push(`c ${next}`); controlled = next; }, 'data-testid': 'c' }, h('text', {}, 'c')),
      h('popover', { id: 'u', mode: 'manual', onOpenChange: next => heard.push(`u ${next}`), 'data-testid': 'u' }, h('text', {}, 'u')));
  };
  for (const id of ['b', 'c', 'u']) {
    dispatch(byId(render(view), `open-${id}`).props.onClick);
    assert.ok(byId(render(view), id), `${id} opened`);
    dispatch(byId(render(view), `open-${id}`).props.onClick);
    assert.equal(byId(render(view), id), undefined, `${id} closed`);
  }
  assert.deepEqual(heard, ['b true', 'b false', 'c true', 'c false', 'u true', 'u false']);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'p', open: true, onToggle() {} }, h('text', {}, 'p')))), /onToggle is not a property of <popover>/);
});

test('popoverTarget toggles an uncontrolled popover anchored to its invoker; light dismiss closes it', () => {
  reset();
  let toggled = [];
  const view = () => h('page', {},
    h('button', { popoverTarget: 'menu', 'data-testid': 'more', 'aria-label': 'More' }),
    h('popover', { id: 'menu', mode: 'auto', role: 'menu', onOpenChange: open => toggled.push(open), 'data-testid': 'menu' },
      h('button', { role: 'menuitem', 'data-testid': 'rename', onClick: () => toggled.push('rename') }, 'Rename')));
  let nodes = render(view);
  assert.equal(byId(nodes, 'menu'), undefined);
  assert.equal(byId(nodes, 'more').props.ariaExpanded, 0);
  dispatch(byId(nodes, 'more').props.onClick);
  assert.equal(hasLocalUpdates(), true, 'an uncontrolled toggle re-renders');
  nodes = render(view);
  const menu = byId(nodes, 'menu');
  assert.equal(menu.props.role, 'menu');
  assert.equal(menu.props.anchorTo, '--lx-popover-menu');
  assert.equal(byId(nodes, 'more').props.anchorName, '--lx-popover-menu');
  assert.equal(menu.props.position, 'absolute');
  assert.equal(byId(nodes, 'more').props.ariaExpanded, 1);
  dispatch(byId(nodes, 'rename').props.onClick);
  assert.deepEqual(toggled, [true, 'rename', false], 'a menuitem closes its menu after its click');
  nodes = render(view);
  assert.equal(byId(nodes, 'menu'), undefined);
  dispatch(byId(nodes, 'more').props.onClick);
  nodes = render(view);
  dispatch(byId(nodes, 'menu-backdrop').props.onClick);
  assert.equal(byId(render(view), 'menu'), undefined, 'a tap outside closes an auto popover');
});

test('a link inside text is a popover invoker too', () => {
  reset();
  const view = () => h('page', {},
    h('text', {}, 'Due ', h('link', { popoverTarget: 'when', 'data-testid': 'more' }, 'Sunday')),
    h('popover', { id: 'when', mode: 'auto', 'data-testid': 'when' }, h('text', {}, 'Sunday 18:00')));
  let nodes = render(view);
  assert.equal(byId(nodes, 'more').props.ariaExpanded, 0);
  dispatch(byId(nodes, 'more').props.onClick);
  nodes = render(view);
  assert.equal(byId(nodes, 'when').props.anchorTo, '--lx-popover-when');
  assert.equal(byId(nodes, 'more').props.anchorName, '--lx-popover-when');
  assert.equal(byId(nodes, 'more').props.ariaExpanded, 1);
});

test('a link inside text is a hint trigger too', () => {
  reset();
  const view = () => h('page', {},
    h('text', {}, 'Due ', h('link', { interestFor: 'when', 'data-testid': 'more' }, 'Sunday')),
    h('popover', { id: 'when', mode: 'hint', role: 'tooltip', 'data-testid': 'when' }, h('text', {}, 'Sunday 18:00')));
  assert.equal(byId(render(view), 'more').props.interestFor, 'when');
  assert.equal(interest('when', 0, true), true);
  const nodes = render(view);
  assert.equal(byId(nodes, 'more').props.anchorName, '--lx-popover-when');
  assert.equal(byId(nodes, 'more').props.ariaDescribedBy, 'when');
});

test('a trigger mid-sentence keeps its popover out of the paragraph', () => {
  reset();
  function When() {
    return h(Fragment, null, h('link', { popoverTarget: 'when', 'data-testid': 'more' }, 'Sunday'),
      h('popover', { id: 'when', mode: 'auto', 'data-testid': 'when' }, h('text', {}, 'Sunday 18:00')));
  }
  const view = () => h('page', {}, h('text', { 'data-testid': 'p' }, 'Due ', h(When), ' at noon'), h('text', {}, 'after'));
  let nodes = render(view);
  const runs = () => nodes.filter(node => node.parent?.testId === 'p').map(node => node.text);
  assert.deepEqual(runs(), ['Due ', 'Sunday', ' at noon']);
  assert.equal(byId(nodes, 'when'), undefined);
  dispatch(byId(nodes, 'more').props.onClick);
  nodes = render(view);
  assert.deepEqual(runs(), ['Due ', 'Sunday', ' at noon'], 'the open panel takes no inline space');
  const layer = byId(nodes, 'when').parent;
  assert.equal(layer.parent.tag, 'page');
  assert.match(layer.key, /^lx-lifted:/);
  assert.equal(byId(nodes, 'when').props.anchorTo, '--lx-popover-when');
  assert.equal(byId(nodes, 'more').props.anchorName, '--lx-popover-when');
  // The sibling after the paragraph keeps its name while the panel sits before it.
  assert.equal(nodes.find(node => node.text === 'after').props.childSlot, '1');
  // Inside text a fragment holds runs and top-layer parts only; a root paragraph has no place for them.
  function Boxed() { return h(Fragment, null, h('span', {}, 'a'), h('view', {})); }
  assert.throws(() => render(() => h('page', {}, h('text', {}, h(Boxed)))), /VIEW_TEXT: a component inside <text> returns a <view> beside its text/);
  assert.throws(() => render(() => h('text', {}, h(When))), /VIEW_ROOT: a <text> page root/);
});

test('a popover its invoker opened is owned; closing it as an orphan tells the page once', () => {
  reset();
  const toggled = [], shown = { value: true };
  const view = () => h('page', {},
    shown.value && h('button', { popoverTarget: 'menu', 'data-testid': 'more' }, 'More'),
    h('popover', { id: 'menu', mode: 'manual', onOpenChange: open => toggled.push(open), 'data-testid': 'menu' }, h('text', {}, 'Menu')),
    h('popover', { id: 'note', mode: 'manual', open: true, 'data-testid': 'note' }, h('text', {}, 'Note')));
  let nodes = render(view);
  assert.deepEqual(ownedPopovers(), [], 'one opened from code has no owner');
  dispatch(byId(nodes, 'more').props.onClick);
  render(view);
  assert.deepEqual(ownedPopovers(), ['menu']);
  // The invoker unmounts: the prepared frame still draws the popover, with no anchor name left.
  shown.value = false;
  nodes = decode(prepare(view, { env: {} }));
  assert.ok(byId(nodes, 'menu'));
  assert.equal(nodes.some(node => node.props.anchorName === '--lx-popover-menu'), false);
  assert.deepEqual(ownedPopovers(), ['menu'], 'read from the prepared frame');
  closeOrphans(['menu']);
  closeOrphans(['menu']);
  nodes = render(view);
  assert.equal(byId(nodes, 'menu'), undefined);
  assert.ok(byId(nodes, 'note'));
  assert.deepEqual(toggled, [true, false]);
});

test('an element two open popovers name carries both anchor names', () => {
  reset();
  const view = () => h('page', {},
    h('view', { id: 'field', 'data-testid': 'field' }, h('text', {}, 'Field')),
    h('popover', { id: 'list', mode: 'manual', anchor: 'field', open: true, 'data-testid': 'list' }, h('text', {}, 'List')),
    h('popover', { id: 'hint', mode: 'manual', anchor: 'field', open: true, 'data-testid': 'hint' }, h('text', {}, 'Hint')));
  const nodes = render(view);
  assert.equal(byId(nodes, 'field').props.anchorName, '--lx-popover-list\n--lx-popover-hint');
  assert.equal(byId(nodes, 'list').props.anchorTo, '--lx-popover-list');
  assert.equal(byId(nodes, 'hint').props.anchorTo, '--lx-popover-hint');
});

test('a popover anchored to an editor part names the editor and asks the core for its caret or selection', () => {
  reset();
  const view = () => h('page', {},
    h('textarea', { id: 'body', value: 'hi', 'aria-label': 'Body', 'data-testid': 'body' }),
    h('popover', { id: 'mentions', mode: 'manual', anchor: 'body:caret', open: true, 'data-testid': 'mentions' }, h('text', {}, '@')),
    h('popover', { id: 'bubble', mode: 'manual', anchor: 'body:selection', open: true, 'data-testid': 'bubble' }, h('text', {}, 'B')));
  const nodes = render(view);
  assert.equal(byId(nodes, 'body').props.anchorName, '--lx-popover-mentions\n--lx-popover-bubble');
  assert.equal(byId(nodes, 'mentions').props.anchorTo, '--lx-popover-mentions:caret');
  assert.equal(byId(nodes, 'bubble').props.anchorTo, '--lx-popover-bubble:selection');
});

test('a popover that names its anchor is placed against that element however it opens, and is owned by it', () => {
  reset();
  const open = { value: false };
  const view = () => h('page', {},
    h('view', { id: 'field', 'data-testid': 'field' }, h('text', {}, 'Field')),
    h('button', { popoverTarget: 'list', 'data-testid': 'more' }, 'More'),
    h('popover', { id: 'list', mode: 'manual', anchor: 'field', open: open.value, 'data-testid': 'list' }, h('text', {}, 'List')));
  let nodes = render(view);
  assert.equal(byId(nodes, 'field').props.anchorName, undefined, 'closed: nothing is anchored');
  open.value = true;
  nodes = render(view);
  assert.equal(byId(nodes, 'list').props.anchorTo, '--lx-popover-list');
  assert.equal(byId(nodes, 'field').props.anchorName, '--lx-popover-list');
  assert.equal(byId(nodes, 'more').props.anchorName, undefined, 'the named element anchors it, not a button that targets it');
  assert.deepEqual(ownedPopovers(), ['list']);
  assert.throws(() => prepare(() => h('page', {}, h('popover', { id: 'p', mode: 'manual', anchor: 'two words' })), { env: {} }), /VIEW_ID: anchor names an element id/);
  assert.throws(() => prepare(() => h('page', {}, h('view', { anchor: 'field' })), { env: {} }), /VIEW_PROP: anchor is not a property of <view>/);
});

test('an invoker in a list row anchors the popover it opens and announces it open', () => {
  reset();
  const view = () => h('page', {},
    h('popover', { id: 'menu', mode: 'auto', 'data-testid': 'menu' }, h('text', {}, 'menu')),
    h(listTag, { count: 3, height: () => 40, row: i => h('button', { popoverTarget: 'menu', 'data-testid': `more-${i}`, 'aria-label': 'More' }) }));
  let nodes = render(view);
  assert.equal(byId(nodes, 'more-0').props.ariaExpanded, 0);
  dispatch(byId(nodes, 'more-0').props.onClick);
  nodes = render(view);
  assert.equal(byId(nodes, 'menu').props.anchorTo, '--lx-popover-menu');
  assert.equal(byId(nodes, 'more-0').props.anchorName, '--lx-popover-menu', 'the invoker in the row carries the anchor it opened');
  assert.equal(byId(nodes, 'more-0').props.ariaExpanded, 1);
});

test('a popover placed by its classes lays out clear of the bars; its backdrop still covers them', () => {
  reset();
  const view = () => h('page', {},
    h('popover', { id: 'note', mode: 'auto', open: true, 'data-testid': 'note' }, h('text', {}, 'note')));
  const nodes = render(view, { insets: { top: 56, right: 0, bottom: 49, left: 0 }, keyboard: { height: 0 } });
  const note = byId(nodes, 'note');
  assert.equal(note.props.anchorTo, undefined);
  const layer = note.parent;
  assert.equal(layer.props.paddingTop, 56);
  assert.equal(layer.props.paddingBottom, 49);
  const backdrop = byId(nodes, 'note-backdrop');
  assert.equal(backdrop.props.position, 'absolute', 'absolutely placed, the padding does not inset it');
});

test('a controlled popover follows open; opening one auto popover closes the others', () => {
  reset();
  const calls = [];
  const view = () => {
    const a = useLocal(false), b = useLocal(false);
    return h('page', {},
      h('button', { popoverTarget: 'a', 'data-testid': 'open-a' }, 'A'),
      h('button', { popoverTarget: 'b', 'data-testid': 'open-b' }, 'B'),
      h('popover', { id: 'a', mode: 'auto', open: a.value, onOpenChange: next => { calls.push(['a', next]); a.set(next); }, 'data-testid': 'a' }),
      h('popover', { id: 'b', mode: 'manual', open: b.value, onOpenChange: next => { calls.push(['b', next]); b.set(next); }, 'data-testid': 'b' }));
  };
  let nodes = render(view);
  dispatch(byId(nodes, 'open-a').props.onClick);
  nodes = render(view);
  assert.ok(byId(nodes, 'a'));
  dispatch(byId(nodes, 'open-b').props.onClick);
  nodes = render(view);
  assert.ok(byId(nodes, 'b'));
  assert.ok(byId(nodes, 'a'), 'a manual popover does not close auto ones');
  assert.equal(byId(nodes, 'b-backdrop'), undefined, 'a manual popover has no light dismiss');
  assert.equal(nodes.find(node => node.children.includes(byId(nodes, 'b'))).props.topLayer, 2, 'nor a close request');
  assert.equal(escapeOverlay(), true, 'Escape skips the manual popover and closes the auto one');
  assert.deepEqual(calls, [['a', true], ['b', true], ['a', false]]);
});

test('popover ids are unique, invokers name one, and past the budget an overlay stays closed', () => {
  reset();
  assert.throws(() => render(() => h('page', {}, h('button', { popoverTarget: 'x' }, 'X'))), /VIEW_ID: popoverTarget "x"/);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'x', mode: 'auto' }), h('popover', { id: 'x', mode: 'auto' }))), /VIEW_ID/);
  assert.throws(() => render(() => h('page', {}, h('view', { open: true }))), /open is not a property of <view>/);
  assert.throws(() => render(() => h('page', {}, h('button', { role: 'menuitem' }, 'X'))), /inside a popover/);
  reset();
  const many = () => h('page', {}, ...Array.from({ length: 17 }, (_, i) => h('dialog', { key: `d${i}`, open: true, 'aria-label': `d${i}`, 'data-testid': `d${i}` })));
  const nodes = render(many);
  assert.equal(nodes.filter(node => node.props.role === 'dialog').length, 16);
  assert.match(takeActionErrors().join(), /VIEW_BUDGET/);
});

test('backdrop: styles a dialog backdrop and nothing else', async () => {
  reset();
  configureClasses(await compileUtilities(new Set(['backdrop:bg-text/40', 'bg-surface', '[position-area:top_span-inline-start]'])));
  const menu = render(() => h('page', {}, h('popover', { id: 'm', mode: 'auto', open: true, 'data-testid': 'm', className: '[position-area:top_span-inline-start]' })));
  assert.equal(byId(menu, 'm').props.anchorArea, 'top span-inline-start');
  const nodes = render(() => h('page', {}, h('dialog', { open: true, 'aria-label': 'x', 'data-testid': 'd', className: 'bg-surface backdrop:bg-text/40' })));
  assert.notEqual(byId(nodes, 'd-backdrop').props.backgroundColor, 'scrim');
  assert.throws(() => render(() => h('page', {}, h('view', { className: 'backdrop:bg-text/40' }))), /VIEW_STYLE: backdrop:/);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'h', mode: 'manual', open: true, className: 'backdrop:bg-text/40' }))), /VIEW_STYLE: backdrop:/, 'a manual popover has no backdrop');
  configureClasses([]);
});

test('a dialog backdrop fades in and leaves with its dialog, on the dialog\'s timing unless backdrop: retimes it', async () => {
  reset();
  configureClasses(await compileUtilities(new Set(['transition', 'duration-300', 'ease-in', 'exit:opacity-0',
    'backdrop:exit:opacity-50', 'exit:backdrop:opacity-50', 'backdrop:starting:opacity-20', 'backdrop:duration-500', 'backdrop:exit:p-2'])));
  const backdropOf = className => byId(render(() => h('page', {}, h('dialog', { open: true, 'aria-label': 'x', 'data-testid': 'd', className }))), 'd-backdrop').props;
  const timing = props => { const { durationMs, easing } = props.transition; return [durationMs, easing]; };
  const plain = backdropOf(undefined);
  assert.deepEqual([plain.stateStyles?.starting, plain.stateStyles?.exit], [undefined, undefined], 'a dialog that comes and goes at once takes its backdrop with it');
  assert.deepEqual(timing(plain), [200, [0, 0, 0.58, 1]]);
  const timed = backdropOf('transition duration-300 ease-in exit:opacity-0');
  assert.deepEqual(timing(timed), [300, [0.4, 0, 1, 1]], 'the dialog\'s duration and easing');
  assert.deepEqual([timed.stateStyles?.starting, timed.stateStyles?.exit], [undefined, { opacity: 0 }], 'it fades out with a dialog that fades out');
  assert.deepEqual(backdropOf('exit:opacity-0').stateStyles?.exit, { opacity: 0 }, 'on the default timing when the dialog sets none');
  const own = backdropOf('transition duration-300 ease-in backdrop:starting:opacity-20 backdrop:exit:opacity-50 backdrop:duration-500');
  assert.deepEqual(timing(own), [500, [0.4, 0, 1, 1]], 'backdrop:duration-* wins; the easing stays the dialog\'s');
  assert.deepEqual([own.stateStyles?.starting, own.stateStyles?.exit], [{ opacity: 0.2 }, { opacity: 0.5 }]);
  assert.deepEqual(backdropOf('exit:backdrop:opacity-50').stateStyles?.exit, { opacity: 0.5 }, 'either order of the variants');
  assert.throws(() => backdropOf('backdrop:exit:p-2'), /VIEW_STYLE: backdrop:exit: supports paint properties only/);
  configureClasses([]);
});

test('a menu item that opens a submenu keeps its menu; a choice in the submenu closes both; Escape closes the innermost', () => {
  reset();
  const log = [];
  // The submenu sits beside its menu in the tree, as a kit portals it.
  const view = () => h('page', {},
    h('button', { popoverTarget: 'menu', 'data-testid': 'more' }, 'More'),
    h('popover', { id: 'menu', mode: 'auto', role: 'menu', 'aria-label': 'Actions', onOpenChange: open => log.push(`menu=${open}`), 'data-testid': 'menu' },
      h('button', { role: 'menuitem', 'data-testid': 'rename' }, 'Rename'),
      h('button', { role: 'menuitem', popoverTarget: 'move', 'data-testid': 'move-to' }, 'Move to'),
      h('button', { role: 'menuitem', popoverTarget: 'share', 'data-testid': 'share-with' }, 'Share with')),
    h('popover', { id: 'move', mode: 'auto', role: 'menu', 'aria-label': 'Move to', onOpenChange: open => log.push(`move=${open}`), 'data-testid': 'move' },
      h('button', { role: 'menuitem', 'data-testid': 'inbox', onClick: () => log.push('inbox') }, 'Inbox'),
      h('button', { role: 'menuitem', popoverTarget: 'deeper', 'data-testid': 'archive' }, 'Archive')),
    h('popover', { id: 'deeper', mode: 'auto', role: 'menu', 'aria-label': 'Archive', 'data-testid': 'deeper' },
      h('button', { role: 'menuitem', 'data-testid': 'year' }, '2026')),
    h('popover', { id: 'share', mode: 'auto', role: 'menu', 'aria-label': 'Share with', 'data-testid': 'share' },
      h('button', { role: 'menuitem', 'data-testid': 'team' }, 'Team')));
  const press = id => { dispatch(byId(render(view), id).props.onClick); return render(view); };
  let nodes = press('more');
  nodes = press('move-to');
  assert.ok(byId(nodes, 'menu'), 'the menu stays under its submenu');
  assert.ok(byId(nodes, 'move'));
  assert.equal(byId(nodes, 'move-to').props.ariaExpanded, 1);
  assert.equal(byId(nodes, 'move').props.anchorTo, '--lx-popover-move');
  assert.equal(byId(nodes, 'move-to').props.anchorName, '--lx-popover-move');
  assert.ok(byId(nodes, 'menu-backdrop'));
  assert.equal(byId(nodes, 'move-backdrop'), undefined, 'a submenu leaves its menu\'s items pressable');
  // Another item of the menu swaps the submenu.
  nodes = press('share-with');
  assert.ok(byId(nodes, 'menu') && byId(nodes, 'share'));
  assert.equal(byId(nodes, 'move'), undefined);
  nodes = press('move-to');
  nodes = press('archive');
  assert.ok(byId(nodes, 'menu') && byId(nodes, 'move') && byId(nodes, 'deeper'), 'three levels stay open');
  assert.equal(escapeOverlay(), true);
  nodes = render(view);
  assert.ok(byId(nodes, 'move') && !byId(nodes, 'deeper'), 'Escape closes the innermost');
  assert.equal(escapeOverlay(), true);
  nodes = render(view);
  assert.ok(byId(nodes, 'menu') && !byId(nodes, 'move'));
  nodes = press('move-to');
  log.length = 0;
  nodes = press('inbox');
  assert.deepEqual(log, ['inbox', 'move=false', 'menu=false'], 'a choice closes the chain, innermost first');
  assert.ok(!byId(nodes, 'menu') && !byId(nodes, 'move'));
  // A press outside reaches the menu's backdrop and takes the submenu with it.
  press('more');
  nodes = press('move-to');
  log.length = 0;
  nodes = press('menu-backdrop');
  assert.deepEqual(log, ['move=false', 'menu=false']);
  assert.ok(!byId(nodes, 'menu') && !byId(nodes, 'move'));
  // Pressing the item again closes only its submenu.
  press('more');
  press('move-to');
  nodes = press('move-to');
  assert.ok(byId(nodes, 'menu') && !byId(nodes, 'move'));
  assert.equal(byId(nodes, 'move-to').props.ariaExpanded, 0);
});

test('a menu item with keepOpen runs its click and leaves its menu open', () => {
  reset();
  const calls = [];
  const view = () => h('page', {},
    h('button', { popoverTarget: 'menu', 'data-testid': 'more' }, 'More'),
    h('popover', { id: 'menu', mode: 'auto', role: 'menu', 'aria-label': 'View', onOpenChange: open => calls.push(open), 'data-testid': 'menu' },
      h('button', { role: 'menuitem', keepOpen: true, 'data-testid': 'zoom', onClick: () => calls.push('zoom') }, 'Zoom in'),
      h('button', { role: 'menuitem', keepOpen: false, 'data-testid': 'reset', onClick: () => calls.push('reset') }, 'Reset')));
  dispatch(byId(render(view), 'more').props.onClick);
  let nodes = render(view);
  dispatch(byId(nodes, 'zoom').props.onClick);
  nodes = render(view);
  assert.ok(byId(nodes, 'menu'), 'the menu stays');
  dispatch(byId(nodes, 'zoom').props.onClick);
  dispatch(byId(render(view), 'reset').props.onClick);
  assert.equal(byId(render(view), 'menu'), undefined, 'an item without it still closes the menu');
  assert.deepEqual(calls, [true, 'zoom', 'zoom', 'reset', false]);
  assert.throws(() => render(() => h('page', {}, h('button', { keepOpen: true }, 'X'))), /VIEW_PROP: keepOpen/);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'm', mode: 'auto', open: true }, h('button', { role: 'menuitem', keepOpen: 1 }, 'X')))), /VIEW_PROP: keepOpen/);
});

test('onCloseRequest hears each close request with its reason and keeps the popover open with preventDefault', () => {
  reset();
  const calls = [];
  let keep = true, late;
  const view = () => h('page', {},
    h('button', { popoverTarget: 'form', 'data-testid': 'edit' }, 'Edit'),
    h('popover', { id: 'form', mode: 'auto', onOpenChange: open => calls.push(open), onCloseRequest: event => { calls.push(event.reason); late = event; if (keep) event.preventDefault(); }, 'data-testid': 'form' }, h('text', {}, 'Draft')));
  dispatch(byId(render(view), 'edit').props.onClick);
  render(view);
  assert.equal(escapeOverlay('back'), true, 'a refused request is still taken');
  assert.ok(byId(render(view), 'form'), 'preventDefault keeps it open');
  dispatch(byId(render(view), 'form-backdrop').props.onClick);
  assert.ok(byId(render(view), 'form'), 'a press outside asks too, and is refused the same way');
  assert.equal(late.defaultPrevented, true);
  keep = false;
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  late.preventDefault();
  delete globalThis.__lingxiaWarn;
  assert.match(warnings[0], /VIEW_HANDLER: preventDefault\(\) in onCloseRequest came after it returned/);
  assert.equal(escapeOverlay(), true);
  assert.equal(byId(render(view), 'form'), undefined, 'not prevented, it closes');
  assert.deepEqual(calls, [true, 'back', 'outside', 'escape', false]);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'p', mode: 'manual', onCloseRequest: () => {} }))), /VIEW_PROP: onCloseRequest/);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'p', mode: 'auto', onCloseRequest: true }))), /VIEW_PROP: onCloseRequest/);
  assert.throws(() => render(() => h('page', {}, h('view', { onCloseRequest: () => {} }))), /onCloseRequest is not a property of <view>/);
});

test('an onCloseRequest that returns a boolean fails the handler: it returns nothing', () => {
  reset();
  const view = () => h('page', {},
    h('popover', { id: 'p', mode: 'auto', open: true, onCloseRequest: () => false, 'data-testid': 'p' }, h('text', {}, 'X')));
  render(view);
  escapeOverlay();
  assert.match(takeHandlerFailure(), /VIEW_HANDLER: onCloseRequest returned false; it returns nothing: call event\.preventDefault\(\) to keep it open/);
});

test('a manual popover takes close requests only with closedBy="closerequest", and says so on its layer', () => {
  reset();
  const heard = [];
  const view = () => h('page', {},
    h('popover', { id: 'm', mode: 'manual', open: true, 'data-testid': 'm' }, h('text', {}, 'm')),
    h('popover', { id: 'c', mode: 'manual', open: true, closedBy: 'closerequest', onCloseRequest: event => heard.push(event.reason), onOpenChange: next => heard.push(next), 'data-testid': 'c' }, h('text', {}, 'c')));
  const nodes = render(view);
  const layer = id => nodes.find(node => node.children.includes(byId(nodes, id))).props.topLayer;
  assert.equal(layer('m'), 2, 'the core sends it no close request');
  assert.equal(layer('c'), 1);
  assert.equal(escapeOverlay(), true);
  assert.deepEqual(heard, ['escape', false]);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 't', mode: 'manual', closedBy: 'closerequest', closeAfterMs: 3000 }))), /a toast \(closeAfterMs\) never takes Escape or back/);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'a', mode: 'auto', closedBy: 'none' }))), /closedBy on a popover is "closerequest" or "none", on mode="manual"/);
});

test('a hint may sit inside a pressable control and opens from its trigger there; a dialog or an auto or manual popover may not, open or closed', () => {
  const controls = {
    button: children => h('button', { onClick() {}, 'aria-label': 'Session', 'data-testid': 'row' }, ...children),
    checkbox: children => h('checkbox', { value: false, onChange() {}, 'data-testid': 'row' }, h('view', {}, ...children)),
    switch: children => h('switch', { value: false, onChange() {}, 'data-testid': 'row' }, h('view', {}, ...children)),
  };
  const hint = () => h('popover', { id: 'full', mode: 'hint', 'data-testid': 'full' }, h('text', {}, '5 December 2026, 09:30'));
  const trigger = () => h('text', { interestFor: 'full', 'aria-label': '5 December 2026, 09:30', 'data-testid': 'when' }, '2h ago');
  for (const [tag, control] of Object.entries(controls)) {
    reset();
    const view = () => h('page', {}, control([h('text', {}, 'Session'), trigger(), hint()]));
    assert.equal(byId(render(view), 'full'), undefined, `${tag}: closed until interest`);
    assert.equal(interest('full', 0, true), true, tag);
    const nodes = render(view);
    const panel = byId(nodes, 'full');
    assert.ok(panel, `${tag}: the hint opens inside the control`);
    assert.equal(nodes.find(node => node.children.includes(panel)).props.topLayer, 1, `${tag}: in the top layer`);
    assert.equal(byId(nodes, 'when').props.anchorName, '--lx-popover-full', `${tag}: against its trigger`);
    assert.equal(panel.props.ariaHidden, 1, `${tag}: a hover-only trigger's hint is not read`);
    const refused = [
      [() => h('dialog', { open: true, 'aria-label': 'Delete?' }), 'VIEW_BUTTON: a <dialog> cannot sit inside a pressable control; put it beside the control'],
      [() => h('dialog', { open: false, 'aria-label': 'Delete?' }), 'VIEW_BUTTON: a <dialog> cannot sit inside a pressable control; put it beside the control'],
      [() => h('popover', { id: 'menu' }), 'VIEW_BUTTON: a <popover mode="auto"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)'],
      [() => h('popover', { id: 'menu', mode: 'auto', open: true }), 'VIEW_BUTTON: a <popover mode="auto"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)'],
      [() => h('popover', { id: 'toast', mode: 'manual' }), 'VIEW_BUTTON: a <popover mode="manual"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)'],
    ];
    for (const [overlay, message] of refused) {
      reset();
      assert.throws(() => render(() => h('page', {}, control([h('text', {}, 'Session'), overlay()]))), error => error.message.split('\n')[0] === message, `${tag}: ${message}`);
    }
    reset();
    assert.throws(() => render(() => h('page', {}, control([h('popover', { id: 'full', mode: 'hint', open: true }, h('scroll', {}))]))),
      /VIEW_BUTTON: a <scroll> cannot sit inside a pressable control; put it beside the control/, `${tag}: a hint inside a control is still inside it`);
  }
});

test('interestFor shows a hint on the core\'s word; a hint closes other hints, an auto popover closes hints', () => {
  reset();
  const view = () => h('page', {},
    h('button', { interestFor: 'tip', 'data-testid': 'info', 'aria-label': 'About' }),
    h('button', { interestFor: 'other', 'data-testid': 'more-info', 'aria-label': 'More' }),
    h('button', { popoverTarget: 'menu', 'data-testid': 'menu-button' }, 'Menu'),
    h('popover', { id: 'tip', mode: 'hint', role: 'tooltip', 'data-testid': 'tip' }, h('text', {}, 'Storage you have left')),
    h('popover', { id: 'other', mode: 'hint', role: 'tooltip', 'data-testid': 'other' }, h('text', {}, 'More')),
    h('popover', { id: 'menu', mode: 'auto', 'data-testid': 'menu' }));
  let nodes = render(view);
  const info = byId(nodes, 'info');
  assert.equal(info.props.interestFor, 'tip');
  assert.equal(info.props.ariaExpanded, undefined, 'a hint trigger is not a disclosure');
  assert.equal(interest('tip', 0, true), true);
  nodes = render(view);
  assert.ok(byId(nodes, 'tip'));
  assert.equal(byId(nodes, 'tip-backdrop'), undefined, 'a hint takes no taps');
  assert.equal(byId(nodes, 'tip').props.anchorTo, '--lx-popover-tip');
  assert.equal(byId(nodes, 'info').props.anchorName, '--lx-popover-tip');
  assert.equal(byId(nodes, 'info').props.ariaDescribedBy, 'tip', 'the shown hint describes its trigger');
  assert.equal(interest('other', 0, true), true);
  nodes = render(view);
  assert.equal(byId(nodes, 'tip'), undefined, 'a new hint closes the previous one');
  dispatch(byId(nodes, 'menu-button').props.onClick);
  nodes = render(view);
  assert.ok(byId(nodes, 'menu'));
  assert.equal(byId(nodes, 'other'), undefined, 'an auto popover closes hints');
  assert.equal(interest('tip', 0, true), true);
  nodes = render(view);
  assert.ok(byId(nodes, 'menu'), 'a hint leaves auto popovers open');
  assert.equal(escapeOverlay(), true);
  assert.equal(byId(render(view), 'tip'), undefined, 'Escape closes the newest, the hint');
  assert.equal(interest('tip', 0, false), false, 'already hidden');
  assert.throws(() => render(() => h('page', {}, h('button', { interestFor: 'nope' }, 'X'))), /VIEW_ID: interestFor "nope"/);
});

test('a text or view trigger opens its hint by interest alone: no description, and the hint stays out of accessibility', () => {
  reset();
  const view = () => h('page', {},
    h('text', { interestFor: 'full', 'aria-label': '5 December 2026, 09:30', 'data-testid': 'when' }, '2h ago'),
    h('button', { interestFor: 'full', 'aria-label': 'Details', 'data-testid': 'details' }),
    h('popover', { id: 'full', mode: 'hint', 'data-testid': 'full' }, h('text', {}, '5 December 2026, 09:30')));
  render(view);
  assert.equal(interest('full', 0, true), true);
  let nodes = render(view);
  assert.equal(byId(nodes, 'when').props.anchorName, '--lx-popover-full', 'it still anchors the hint');
  assert.equal(byId(nodes, 'when').props.ariaDescribedBy, undefined);
  assert.equal(byId(nodes, 'full').props.ariaHidden, 1);
  // The same hint opened by a control describes it and is read.
  assert.equal(interest('full', 0, false), true);
  render(view);
  assert.equal(interest('full', 1, true), true);
  nodes = render(view);
  assert.equal(byId(nodes, 'details').props.ariaDescribedBy, 'full');
  assert.equal(byId(nodes, 'full').props.ariaHidden, undefined);
});

test('openDelayMs and closeDelayMs time a hint, and only a hint; its triggers carry them while it is closed', () => {
  reset();
  const layerOf = props => {
    const nodes = render(() => h('page', {}, h('button', { interestFor: 'tip', 'aria-label': 'Info', 'data-testid': 'info' }),
      h('popover', { id: 'tip', 'data-testid': 'tip', ...props }, h('text', {}, 'tip'))));
    return byId(nodes, 'info').props;
  };
  assert.deepEqual(layerOf({ mode: 'hint', openDelayMs: 0, closeDelayMs: 10000 }).interestDelay, { open: 0, close: 10000 });
  assert.deepEqual(layerOf({ mode: 'hint', closeDelayMs: 600 }).interestDelay, { close: 600 });
  assert.equal(layerOf({ mode: 'hint' }).interestDelay, undefined, 'the core keeps its defaults');
  for (const props of [{ mode: 'auto', openDelayMs: 100 }, { mode: 'manual', closeDelayMs: 100 }, { openDelayMs: 100 },
    { mode: 'hint', openDelayMs: -1 }, { mode: 'hint', closeDelayMs: 10001 }, { mode: 'hint', openDelayMs: 1.5 }])
    assert.throws(() => layerOf(props), /VIEW_PROP: (openDelayMs|closeDelayMs) takes 0..10000 ms on a <popover mode="hint">/);
});

test('closeAfterMs rides a manual popover\'s layer and its expiry closes it as a light dismiss does', async () => {
  reset();
  const { closeAfterExpired } = await import('../src/runtime/toplayer.js');
  const calls = [];
  const view = () => {
    const shown = useLocal(true);
    return h('page', {}, h('popover', { id: 'toast', mode: 'manual', open: shown.value, closeAfterMs: 4000,
      onOpenChange: next => { calls.push(next); shown.set(next); }, 'data-testid': 'toast' }, h('text', {}, 'Saved')));
  };
  let nodes = render(view);
  const layer = nodes.find(node => node.children.includes(byId(nodes, 'toast')));
  assert.equal(layer.props.closeAfterMs, 4000);
  assert.equal(closeAfterExpired('other'), false);
  assert.equal(closeAfterExpired('toast'), true);
  assert.deepEqual(calls, [false]);
  nodes = render(view);
  assert.equal(byId(nodes, 'toast'), undefined);
  assert.equal(closeAfterExpired('toast'), false, 'a closed popover expires no more');
  for (const bad of [
    () => h('popover', { id: 't', mode: 'auto', closeAfterMs: 1000 }),
    () => h('popover', { id: 't', mode: 'manual', closeAfterMs: 0 }),
    () => h('popover', { id: 't', mode: 'manual', closeAfterMs: 60001 }),
    () => h('popover', { id: 't', mode: 'manual', closeAfterMs: 1.5 }),
    () => h('view', { closeAfterMs: 1000 }),
  ]) assert.throws(() => render(() => h('page', {}, bad())), /VIEW_PROP/);
});


test('on a tab page a dialog is raised over the bars: its box, insets and vh are the device safe area; a popover stays below them', async () => {
  reset();
  configureClasses(await compileUtilities(new Set(['mt-auto', 'mb-0', 'w-full', 'pb-5', 'max-h-[90vh]'])));
  // The page's insets hold the navigation and tab bars; the safe area only the device's.
  const tabPage = { insets: { top: 103, right: 0, bottom: 98, left: 0 }, safeArea: { top: 59, right: 0, bottom: 34, left: 0 },
    keyboard: { height: 0 }, viewport: { width: 393, height: 852 } };
  const sheet = 'mt-auto mb-0 w-full pb-5 max-h-[90vh]';
  let nodes = render(() => h('page', {}, h('dialog', { open: true, 'aria-label': 'Sheet', 'data-testid': 'p', className: sheet }, h('view', { 'data-testid': 'body', className: 'max-h-[90vh]' }))), tabPage);
  const p = byId(nodes, 'p');
  assert.equal(p.parent.props.paddingTop, 59, 'clear of the status bar, not the navigation bar');
  assert.deepEqual(p.props.paddingBottom, [23, 5, 34], 'its content clears the home indicator, not the tab bar');
  assert.equal(p.props.maxHeight, 0.9 * (852 - 59 - 34), 'vh is the window inside the safe area');
  assert.equal(byId(nodes, 'body').props.maxHeight, 0.9 * (852 - 59 - 34), 'and so inside the dialog');
  nodes = render(() => h('page', {}, h('popover', { id: 'n', mode: 'auto', open: true, 'data-testid': 'n' }, h('text', {}, 'x'))), tabPage);
  assert.deepEqual([byId(nodes, 'n').parent.props.paddingTop, byId(nodes, 'n').parent.props.paddingBottom], [103, 98], 'a popover keeps clear of the bars');
  nodes = render(() => h('page', {}, h('view', { 'data-testid': 'page-box', className: 'max-h-[90vh]' })), tabPage);
  assert.equal(byId(nodes, 'page-box').props.maxHeight, 0.9 * (852 - 103 - 98), 'the page itself keeps its insets');
});

test('a panel docked to an edge runs to it and pads its content by the inset; elsewhere the layer clears the bars', async () => {
  reset();
  configureClasses(await compileUtilities(new Set(['mt-auto', 'mb-0', 'mt-0', 'w-full', 'h-full', 'max-w-[640px]', 'px-5', 'pb-5', 'ms-0', 'me-auto', 'absolute', 'inset-0', 'm-0', 'w-[60px]', 'backdrop:bg-scrim'])));
  const space = [23, 5, 0];
  const at = (className, env, tag = 'dialog') => {
    const panel = () => tag === 'dialog'
      ? h('dialog', { open: true, 'aria-label': 'Sheet', 'data-testid': 'p', className }, h('text', {}, 'x'))
      : h('popover', { id: 'm', mode: 'manual', open: true, 'data-testid': 'p', className }, h('text', {}, 'x'));
    reset();
    const nodes = render(() => h('page', {}, panel()), env);
    const p = byId(nodes, 'p');
    const layer = nodes.find(node => node.children.includes(p));
    const pad = props => ['Top', 'Right', 'Bottom', 'Left'].map(side => JSON.stringify(props[`padding${side}`] ?? null)).join(' ');
    return { layer: pad(layer.props), panel: pad(p.props), raw: p.props };
  };
  const phone = { insets: { top: 47, right: 0, bottom: 34, left: 0 }, keyboard: { height: 0 }, viewport: { width: 390, height: 844 } };
  const sheet = 'mt-auto mb-0 w-full max-w-[640px] px-5 pb-5';

  // Bottom sheet: the bottom bleeds, its content clears the home indicator; the top stays clear.
  let got = at(sheet, phone);
  assert.equal(got.layer, '47 null null null', 'a phone-wide sheet touches the sides too, which have no inset');
  assert.deepEqual(got.raw.paddingBottom, [space[0], space[1], 34]);
  // A centered dialog keeps clear of every bar, its own padding untouched.
  assert.equal(at(undefined, phone).layer, '47 0 34 0');
  assert.equal(at(undefined, phone).panel, 'null null null null');
  // Over an open keyboard the sheet sits on the keyboard: nothing to clear there.
  got = at(sheet, { ...phone, keyboard: { height: 300 } });
  assert.deepEqual(got.raw.paddingBottom, space);
  // Landscape: a 640 px sheet does not reach the side bars, which the layer clears; a full-width one pads past them.
  const landscape = { insets: { top: 0, right: 44, bottom: 21, left: 44 }, keyboard: { height: 0 }, viewport: { width: 844, height: 390 } };
  got = at(sheet, landscape);
  assert.equal(got.layer, '0 44 null 44');
  assert.deepEqual([got.raw.paddingLeft, got.raw.paddingRight, got.raw.paddingBottom], [space, space, [space[0], space[1], 21]]);
  got = at(sheet, { ...landscape, viewport: { width: 600, height: 390 } });
  assert.equal(got.layer, '0 null null null');
  assert.deepEqual([got.raw.paddingLeft, got.raw.paddingRight], [[space[0], space[1], 44], [space[0], space[1], 44]]);
  // A start drawer, full height: start, top and bottom bleed; the far side clears its bar. In RTL start is the right.
  got = at('ms-0 me-auto h-full px-5', landscape);
  assert.equal(got.layer, 'null 44 null null');
  assert.deepEqual(got.raw.paddingLeft, [space[0], space[1], 44]);
  assert.equal(got.raw.paddingTop, undefined, 'no top inset in landscape, nothing added');
  got = at('ms-0 me-auto h-full px-5', { ...landscape, direction: 'rtl' });
  assert.equal(got.layer, 'null null null 44');
  assert.deepEqual(got.raw.paddingRight, [space[0], space[1], 44]);
  got = at('ms-0 me-auto h-full px-5', phone);
  assert.deepEqual([got.raw.paddingTop, got.raw.paddingBottom], [47, 34]);
  // Top-docked: the status bar's inset pads it, the bottom stays clear.
  got = at('mt-0 w-full', phone);
  assert.equal(got.layer, 'null null 34 null');
  assert.equal(got.raw.paddingTop, 47);
  // A small box set in a corner is not docked: it stays clear of the bars.
  got = at('mt-0 ms-0 w-[60px]', phone, 'popover');
  assert.equal(got.layer, '47 0 34 0');
  assert.equal(got.panel, 'null null null null');
  // A full-bleed container is docked on every side and padded on each, so a sheet at its foot
  // stops above the home indicator: a sheet that runs to the edge is the panel itself.
  got = at('absolute inset-0 m-0', phone, 'popover');
  assert.equal(got.layer, 'null null null null');
  assert.deepEqual([got.raw.paddingTop, got.raw.paddingBottom], [47, 34]);
  // A docked menu as a light-dismiss popover sheet: it runs to the edge over its own scrim.
  reset();
  const nodes = render(() => h('page', {}, h('popover', { id: 'menu', mode: 'auto', open: true, role: 'menu', 'aria-label': 'Row',
    'data-testid': 'menu', className: `${sheet} backdrop:bg-scrim` }, h('text', {}, 'x'))), phone);
  const menu = byId(nodes, 'menu'), backdrop = byId(nodes, 'menu-backdrop');
  assert.deepEqual(menu.props.paddingBottom, [space[0], space[1], 34]);
  assert.equal(menu.parent.props.paddingBottom, undefined, 'the layer leaves the bottom to the sheet');
  assert.equal(backdrop.props.background, 'scrim');
  assert.deepEqual([backdrop.props.insetTop, backdrop.props.insetBottom], [0, 0], 'the scrim covers the whole layer');
  const plain = byId(render(() => h('page', {}, h('popover', { id: 'n', mode: 'auto', open: true, 'data-testid': 'n' }, h('text', {}, 'x'))), phone), 'n-backdrop');
  assert.equal(plain.props.background, '#00000000', 'without backdrop: a popover\'s backdrop stays clear');
  configureClasses([]);
});

test('on a dual-screen device a dialog keeps to one screen: the start one across a vertical hinge, the lower half across a horizontal one', async () => {
  configureClasses(await compileUtilities(new Set(['mt-auto', 'mb-0', 'w-full', 'h-full', 'max-w-160', 'px-5', 'pb-5', 'w-[90vw]'])));
  const open = (env, className = 'mt-auto mb-0 w-full max-w-160 px-5 pb-5', tag = 'dialog') => {
    reset();
    const nodes = render(() => h('page', {}, tag === 'dialog'
      ? h('dialog', { open: true, 'aria-label': 'Sheet', 'data-testid': 'p', className }, h('view', { 'data-testid': 'body', className: 'w-[90vw]' }))
      : h('popover', { id: 'm', mode: 'manual', open: true, 'data-testid': 'p', className }, h('text', {}, 'x'))), env);
    const p = byId(nodes, 'p');
    const layer = nodes.find(node => node.children.includes(p));
    return { p, layer, body: byId(nodes, 'body'), backdrop: byId(nodes, 'p-backdrop') };
  };
  // A Duo, flat: two 540 dp screens either side of a 28 dp hinge.
  const duo = { insets: { top: 0, right: 0, bottom: 0, left: 0 }, keyboard: { height: 0 }, viewport: { width: 1108, height: 720 },
    hinge: { x: 540, y: 0, width: 28, height: 720, orientation: 'vertical', posture: 'flat' } };

  let { p, layer, body, backdrop } = open(duo);
  assert.equal(layer.props.paddingRight, 1108 - 540, 'the layer stops at the hinge: the sheet is on the start screen');
  assert.equal(layer.props.paddingLeft, 0);
  assert.deepEqual([backdrop.props.insetLeft, backdrop.props.insetRight], [0, 0], 'the scrim still covers both screens');
  assert.equal(body.props.width, 0.9 * 540, 'vw inside it is that screen\'s width');
  assert.equal(p.props.marginTop, 'auto', 'its own placement is untouched: still a bottom sheet');

  ({ layer } = open({ ...duo, direction: 'rtl' }));
  assert.deepEqual([layer.props.paddingLeft, layer.props.paddingRight], [540 + 28, 0], 'right to left, the start screen is the right one');

  ({ layer, p } = open(duo, 'w-full h-full'));
  assert.equal(layer.props.paddingRight, 1108 - 540, 'a dialog that spans its layer still stops at the hinge');
  assert.equal(p.props.paddingRight, undefined, 'and is not padded across it');

  // Half-opened like a laptop: the hinge runs across, 24 dp at y 380.
  const tabletop = { ...duo, viewport: { width: 868, height: 784 },
    hinge: { x: 0, y: 380, width: 868, height: 24, orientation: 'horizontal', posture: 'half-opened' } };
  ({ layer } = open(tabletop));
  assert.equal(layer.props.paddingTop, 380 + 24, 'across a horizontal hinge it sits on the lower half');

  ({ layer } = open(duo, undefined, 'popover'));
  assert.equal(layer.props.paddingRight ?? 0, 0, 'a popover stays where its classes put it');
});

test('a popover opened on the first frame at an anchor not on the page closes, and the page hears it before any commit', () => {
  reset();
  let shown;
  const view = () => {
    const open = useLocal(true);
    shown = open.value;
    return h('page', {}, h('popover', { id: 'tip', mode: 'manual', anchor: 'nowhere', open: open.value, onOpenChange: next => open.set(next) }, h('text', {}, 'Tip')));
  };
  prepare(view, { env: {} });
  assert.deepEqual(ownedPopovers(), ['tip']);
  closeOrphans(['tip']);
  prepare(view, { env: {} });
  assert.equal(shown, false, 'the render after the close sees the state its handler set');
  assert.deepEqual(ownedPopovers(), []);
  commit();
  prepare(view, { env: {} });
  assert.equal(shown, false);
});

test('a trigger reused from the last render keeps its hint: interestFor counts toward the top layer', () => {
  reset();
  let bump = null;
  const Trigger = ({ hint }) => h('button', { interestFor: hint, 'aria-label': hint });
  const Hint = ({ n }) => h(Fragment, {}, h(Trigger, { hint: `h${n}` }), h('popover', { id: `h${n}`, mode: 'hint' }, h('text', {}, `tip ${n}`)));
  const view = () => {
    const count = useLocal(0);
    bump = () => count.set(count.value + 1);
    return h('page', {}, h(Hint, { n: 1 }), h(Hint, { n: 2 }), h('text', {}, String(count.value)));
  };
  render(view);
  bump();
  render(view);
  assert.equal(interest('h2', 0, true), true);
});

test('spotlight dims the page from a backdrop with a hole around the popover\'s anchor; presses on the rest do nothing', async () => {
  reset();
  configureClasses(await compileUtilities(new Set(['backdrop:bg-text/40'])));
  const tour = (props = {}) => () => h('page', {}, h('button', { id: 'new', 'data-testid': 'new' }, 'New'),
    h('popover', { id: 'tip', mode: 'manual', anchor: 'new', open: true, spotlight: 8, 'data-testid': 'tip', ...props }, h('text', {}, 'Make a note')));
  const nodes = render(tour());
  const backdrop = byId(nodes, 'tip-backdrop');
  assert.equal(backdrop.props.spotlight, 8);
  assert.equal(backdrop.props.background, 'scrim', 'dimmed by default');
  assert.equal(byId(nodes, 'tip').props.anchorTo, '--lx-popover-tip');
  assert.equal(dispatch(backdrop.props.onClick), true);
  assert.ok(byId(render(tour()), 'tip'), 'a press on the dimmed page leaves a manual popover open');
  assert.notEqual(byId(render(tour({ className: 'backdrop:bg-text/40' })), 'tip-backdrop').props.background, 'scrim', 'backdrop: styles it');
  assert.equal(byId(render(() => h('page', {}, h('popover', { id: 'p', mode: 'manual', open: true, 'data-testid': 'p' }))), 'p-backdrop'), undefined,
    'a manual popover without spotlight has no backdrop');
  assert.throws(() => render(tour({ spotlight: 65 })), /VIEW_PROP: spotlight/);
  assert.throws(() => render(tour({ mode: 'hint' })), /VIEW_PROP: a hint never dims/);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'p', mode: 'manual', open: true, spotlight: 4 }))), /give it anchor/);
  configureClasses([]);
});

test('a popover drags between its snap points; settled off screen, an auto one asks to close and a manual one stays', () => {
  reset();
  const seen = [];
  const sheet = mode => () => h('page', {}, h('popover', { id: 's', mode, open: true, onOpenChange: open => seen.push(open), drag: 'y', dragSnapPoints: [0, '50%', '100%'],
    onSnapIndexChange: index => seen.push(index), snapIndex: 0, 'aria-label': 'Places', 'data-testid': 's' }));
  const hidden = JSON.stringify({ phase: 'settle', index: 2, velocity: 0, hidden: true });
  const manual = render(sheet('manual'));
  assert.deepEqual(byId(manual, 's').props.drag, { axis: 'y', points: [0, '50%', '100%'], index: 0 });
  assert.equal(byId(manual, 's-backdrop'), undefined, 'no scrim and nothing over the page');
  dispatch(byId(manual, 's').props.onDragEvent, hidden);
  assert.deepEqual(seen, [2], 'a manual one only hears where it settled');
  seen.length = 0;
  const auto = render(sheet('auto'));
  assert.equal(byId(auto, 's-backdrop').props.dragScrim, 1, 'its backdrop fades with it');
  dispatch(byId(auto, 's').props.onDragEvent, hidden);
  assert.deepEqual(seen, [2, false]);
  assert.throws(() => render(() => h('page', {}, h('popover', { id: 'h', mode: 'hint', drag: 'y', 'aria-label': 'H' }))), /drag belongs on a popover/);
});

test('a streamed List keeps one hint per built row through window passes, a discarded one and a scroll back', () => {
  reset();
  // A chat transcript: each row's timestamp carries a hint, the last row grows as an answer streams.
  let items = Object.freeze(['a', 'b', 'c', 'd', 'e'].map(key => Object.freeze({ key, text: key })));
  const Row = ({ item }) => {
    const id = useId();
    return h('view', {}, h('text', { interestFor: id, 'aria-label': `sent ${item.key}`, 'data-testid': `t-${item.key}` }, item.text),
      h('popover', { id, mode: 'hint' }, h('text', {}, 'just now')));
  };
  const view = () => h(List, { items, getKey: item => item.key, anchor: 'end', renderItem: item => h('view', {}, h(Row, { item })) });
  const at = (start, end) => ({ 'root/component:@lingxia/view#List': { start, end, leading: start * 64, trailing: (items.length - end) * 64 } });
  const hints = () => [...page.committed.topLayer.popovers.values()].filter(entry => entry.kind === 'hint').length;
  const stream = more => { items = Object.freeze([...items.slice(0, -1), Object.freeze({ ...items.at(-1), text: items.at(-1).text + more })]); };
  prepare(view, {}, at(3, 5)); commit();
  assert.equal(hints(), 2);
  // Native widens the window and then thinks better of it: the committed layer is untouched.
  prepareWindows(at(1, 5)); discard();
  assert.equal(hints(), 2, 'a discarded window pass leaves the committed layer as it was');
  prepareWindows(at(1, 5)); commit();
  assert.equal(hints(), 4);
  // The answer streams; native moves the window down and back up between renders.
  for (const more of [' and', ' more', ' text']) {
    stream(more);
    prepare(view, {}, at(1, 5)); commit();
    prepareWindows(at(3, 5)); commit();
    assert.equal(hints(), 2, 'rows that left the window took their hints with them');
    prepareWindows(at(0, 5)); commit();
    assert.equal(hints(), 5, 'rows that came back added theirs once');
  }
  // A row added and one removed, each followed by window passes over the committed page.
  items = Object.freeze([...items, Object.freeze({ key: 'f', text: 'f' })]);
  prepare(view, {}, at(3, 6)); commit();
  prepareWindows(at(0, 6)); commit();
  assert.equal(hints(), 6);
  items = Object.freeze(items.filter(item => item.key !== 'b'));
  prepare(view, {}, at(0, 5)); commit();
  prepareWindows(at(2, 5)); commit();
  prepareWindows(at(0, 5)); commit();
  assert.equal(hints(), 5);
  const target = page.committed.topLayer.interests.find(entry => entry.target !== undefined)?.target;
  assert.ok(page.committed.topLayer.popovers.has(target), 'each trigger still names a hint the layer holds');
});

test('a row that leaves the window takes the hints of a List nested in it, and brings them back once', () => {
  reset();
  // A transcript whose turns each hold their own short List of attachments, each with a hint.
  const turns = Object.freeze(['t0', 't1', 't2', 't3'].map(key => Object.freeze({ key })));
  const Attachment = ({ turn }) => {
    const id = useId();
    return h('view', {}, h('text', { interestFor: id, 'aria-label': `file of ${turn}` }, 'file'), h('popover', { id, mode: 'hint' }, h('text', {}, 'size')));
  };
  const Turn = ({ turn }) => h(List, { items: Object.freeze([Object.freeze({ key: `${turn.key}-a` })]), getKey: item => item.key,
    renderItem: () => h('view', {}, h(Attachment, { turn: turn.key })) });
  const view = () => h(List, { items: turns, getKey: turn => turn.key, renderItem: turn => h('view', {}, h(Turn, { turn })) });
  const outer = 'root/component:@lingxia/view#List';
  const at = (start, end) => ({ [outer]: { start, end, leading: start * 64, trailing: (turns.length - end) * 64 } });
  const hints = () => [...page.committed.topLayer.popovers.values()].filter(entry => entry.kind === 'hint').length;
  prepare(view, {}, at(0, 4)); commit();
  assert.equal(hints(), 4);
  prepareWindows(at(2, 4)); commit();
  assert.equal(hints(), 2, 'the turns that left took their attachments\' hints');
  prepareWindows(at(0, 4)); commit();
  assert.equal(hints(), 4, 'the turns that came back added theirs once');
});

const rootList = 'root/component:@lingxia/view#List';
const frozenRows = n => Object.freeze(Array.from({ length: n }, (_, i) => Object.freeze({ key: `r${i}` })));

test('a row holding a List whose rows read the View renders them again on new data', () => {
  reset();
  const turns = frozenRows(2);
  const Leaf = () => h('text', { 'data-testid': 'leaf' }, String(useView().data.n));
  const inner = Object.freeze([Object.freeze({ key: 'a' })]);
  const leafRow = () => h(Leaf, {});
  const key = i => i.key;
  const Turn = () => h(List, { items: inner, getKey: key, renderItem: leafRow });
  const turnRow = turn => h('view', {}, h(Turn, { turn }));
  const view = () => h(List, { items: turns, getKey: key, renderItem: turnRow });
  const at = { [rootList]: { start: 0, end: 2, leading: 0, trailing: 0 } };
  prepare(view, { data: { n: 1 } }, at); commit();
  const out = decode(prepare(view, { data: { n: 2 } }, at)); commit();
  const leaves = out.filter(n => n.testId === 'leaf').map(n => n.text);
  assert.deepEqual(leaves, ['2', '2']);
});

test('a hint opened in a row that reads only its item shows its panel on the next render', () => {
  reset();
  const items = frozenRows(2);
  const tipRow = item => h('view', {},
    h('text', { interestFor: `tip-${item.key}`, 'aria-label': item.key }, item.key),
    h('popover', { id: `tip-${item.key}`, mode: 'hint', 'data-testid': `tip-${item.key}` }, h('text', {}, 'tip')));
  const key = t => t.key;
  const view = () => h(List, { items, getKey: key, renderItem: tipRow });
  const at = { [rootList]: { start: 0, end: 2, leading: 0, trailing: 0 } };
  prepare(view, {}, at); commit();
  assert.equal(interest('tip-r0', 0, true), true);
  const out = decode(prepare(view, {}, at)); commit();
  assert.ok(out.some(n => n.testId === 'tip-r0'), 'the opened hint is drawn');
});

test('a row that left with its menu open comes back closed, beside the menu opened since', () => {
  reset();
  const items = frozenRows(10);
  const view = () => h(List, { items, getKey: t => t.key, renderItem: item => h('view', {},
    h('button', { popoverTarget: `m-${item.key}`, 'data-testid': `open-${item.key}` }, 'more'),
    h('popover', { id: `m-${item.key}`, 'data-testid': `m-${item.key}`, role: 'menu', 'aria-label': 'Menu' }, h('button', { role: 'menuitem', onClick() {} }, 'x'))) });
  const at = (start, end) => ({ [rootList]: { start, end, leading: start * 40, trailing: (10 - end) * 40 } });
  let out = decode(prepare(view, {}, at(0, 9))); commit();
  const tap = (o, id) => dispatch(o.find(n => n.testId === id).props.onClick);
  tap(out, 'open-r0');
  out = decode(prepare(view, {}, at(0, 9))); commit();
  assert.ok(out.some(n => n.testId === 'm-r0'), 'opened: ' + out.map(n => n.testId).filter(Boolean).join(' '));
  prepareWindows(at(5, 10)); commit();
  out = decode(prepare(view, {}, at(5, 10))); commit();
  tap(out, 'open-r8');
  out = decode(prepare(view, {}, at(5, 10))); commit();
  assert.ok(out.some(n => n.testId === 'm-r8'), 'r8 opened');
  prepareWindows(at(0, 9)); commit();
  out = decode(prepare(view, {}, at(0, 9))); commit();
  const open = ['m-r0', 'm-r8'].filter(id => out.some(n => n.testId === id));
  assert.deepEqual(open, ['m-r8'], 'one auto menu at a time');
});

test('a shared hint\'s triggers stay in tree order through a window pass', () => {
  reset();
  const items = frozenRows(6);
  const view = () => h(List, { items, getKey: t => t.key, renderItem: item => h('view', {},
    h('text', { interestFor: 'tip', 'aria-label': item.key }, item.key)), }, );
  const page2 = () => h('page', {}, view(), h('popover', { id: 'tip', mode: 'hint' }, h('text', {}, 'tip')));
  const at = (start, end) => ({ ['root/page/position:0/component:@lingxia/view#List']: { start, end, leading: start * 40, trailing: (6 - end) * 40 } });
  prepare(page2, {}, at(2, 5)); commit();
  prepareWindows(at(0, 4)); commit();
  const order = page.committed.topLayer.interests.filter(e => e.target === 'tip').map(e => /row\/key:"(r\d)"/.exec(e.identity)?.[1]);
  assert.deepEqual(order, ['r0', 'r1', 'r2', 'r3']);
});

test('a jump to the end committed before its window pass keeps the drawn rows\' hints, and the pass replaces them', () => {
  reset();
  const items = frozenRows(10);
  const tipRow = item => h('view', {}, h('text', { interestFor: `t-${item.key}`, 'aria-label': item.key }, item.key),
    h('popover', { id: `t-${item.key}`, mode: 'hint' }, h('text', {}, 'tip')));
  const key = t => t.key;
  const view = ({ data }) => h(List, { items, getKey: key, renderItem: tipRow, anchor: data.anchor });
  const at = { [rootList]: { start: 0, end: 4, leading: 0, trailing: 6 * 40 } };
  prepare(view, { data: { anchor: { index: 0, align: 'start' } } }, at); commit();
  const out = decode(prepare(view, { data: { anchor: 'end' } }, at)); commit();
  const drawn = out.filter(n => n.tag === 'text' && /^r\d$/.test(n.text)).length;
  const hints = [...page.committed.topLayer.popovers.values()].filter(e => e.kind === 'hint').length;
  assert.equal(hints, drawn, `${drawn} rows drawn`);
  prepareWindows({ [rootList]: { start: 6, end: 10, leading: 6 * 40, trailing: 0 } }); commit();
  const ids = [...page.committed.topLayer.popovers.keys()].sort();
  assert.deepEqual(ids, ['t-r6', 't-r7', 't-r8', 't-r9'], 'the window pass replaced them');
});

test('a discarded render that closed a menu leaves it anchored to its button', () => {
  reset();
  const view = ({ data }) => h('page', {},
    h('button', { popoverTarget: 'menu', 'data-testid': 'open' }, 'more'),
    h('popover', { id: 'menu', 'data-testid': 'menu', role: 'menu', 'aria-label': 'Menu', open: data.open, onOpenChange() {} }, h('button', { role: 'menuitem', onClick() {} }, 'x')));
  let out = decode(prepare(view, { data: { open: false } })); commit();
  dispatch(out.find(n => n.testId === 'open').props.onClick);
  out = decode(prepare(view, { data: { open: true } })); commit();
  const anchored = JSON.stringify(out.find(n => n.testId === 'menu').props);
  prepare(view, { data: { open: false } }); discard();
  out = decode(prepare(view, { data: { open: true } })); commit();
  assert.equal(JSON.stringify(out.find(n => n.testId === 'menu').props), anchored);
});

test('a row that read the View is not reused when the rows of a List inside it read nothing', () => {
  reset();
  const turns = frozenRows(2);
  const inner = Object.freeze([Object.freeze({ key: 'a' })]);
  const plain = () => h('text', {}, 'leaf');
  const key = i => i.key;
  const Turn = () => h('view', {}, h('text', { 'data-testid': 'n' }, String(useView().data.n)), h(List, { items: inner, getKey: key, renderItem: plain }));
  const turnRow = () => h(Turn, {});
  const view = () => h(List, { items: turns, getKey: key, renderItem: turnRow });
  const at = { [rootList]: { start: 0, end: 2, leading: 0, trailing: 0 } };
  prepare(view, { data: { n: 1 } }, at); commit();
  const out = decode(prepare(view, { data: { n: 2 } }, at)); commit();
  assert.deepEqual(out.filter(n => n.testId === 'n').map(n => n.text), ['2', '2']);
});

test('a hint\'s trigger after a List counts after the List\'s rows', () => {
  reset();
  const items = frozenRows(2);
  const tipRow = item => h('text', { interestFor: 'tip', 'aria-label': item.key }, item.key);
  const key = t => t.key;
  const view = () => h('page', {}, h(List, { items, getKey: key, renderItem: tipRow }), h('text', { interestFor: 'tip', 'aria-label': 'after' }, 'after'),
    h('popover', { id: 'tip', mode: 'hint' }, h('text', {}, 'tip')));
  prepare(view, {}, { ['root/page/position:0/component:@lingxia/view#List']: { start: 0, end: 2, leading: 0, trailing: 0 } }); commit();
  const last = page.committed.topLayer.interests.at(-1).identity;
  assert.match(last, /position:1/);
});

test('a popover moved out of a row in the render that jumps the list is one popover', () => {
  reset();
  const items = frozenRows(10);
  const key = t => t.key;
  const view = ({ data }) => {
    const row = item => h('view', {}, h('text', {}, item.key), !data.moved && item.key === 'r0' ? h('popover', { id: 'shared', mode: 'hint' }, h('text', {}, 's')) : null);
    return h('page', {}, data.moved ? h('popover', { id: 'shared', mode: 'hint' }, h('text', {}, 's')) : null,
      h(List, { items, getKey: key, renderItem: row, anchor: data.anchor }));
  };
  const at = { ['root/page/position:1/component:@lingxia/view#List']: { start: 0, end: 4, leading: 0, trailing: 6 * 40 } };
  prepare(view, { data: { anchor: { index: 0, align: 'start' } } }, at); commit();
  prepare(view, { data: { moved: true, anchor: 'end' } }, at); commit();
  assert.equal([...page.committed.topLayer.popovers.keys()].filter(id => id === 'shared').length, 1);
});
