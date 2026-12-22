import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset } from '../src/internal.js';
import { publishHost } from '../src/host.js';
import { openPicker, hasPicker, takePickerResults } from '../src/runtime/picker.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, {})); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('leaving the page closes its picker, light-dismiss popovers and hints, and keeps dialogs and manual popovers', () => {
  reset(); publishHost(() => h('view', {}));
  const toggled = [];
  const hint = { open: true };
  let dialogClosed = 0;
  const view = () => h('page', {},
    h('button', { popoverTarget: 'menu', 'data-testid': 'more', 'aria-label': 'More' }),
    h('popover', { id: 'menu', mode: 'auto', role: 'menu', onOpenChange: open => toggled.push(`menu ${open}`), 'data-testid': 'menu' },
      h('button', { role: 'menuitem', popoverTarget: 'sub', 'data-testid': 'share' }, 'Share')),
    h('popover', { id: 'sub', mode: 'auto', role: 'menu', onOpenChange: open => toggled.push(`sub ${open}`), 'data-testid': 'sub' }, h('text', {}, 'Mail')),
    // Controlled: it closes through its onToggle, as a press elsewhere closes it.
    h('popover', { id: 'tip', mode: 'hint', role: 'tooltip', open: hint.open, onOpenChange: open => { hint.open = open; toggled.push(`tip ${open}`); }, 'data-testid': 'tip' }, h('text', {}, 'Tip')),
    h('popover', { id: 'note', mode: 'manual', open: true, 'data-testid': 'note' }, h('text', {}, 'Saved')),
    h('dialog', { open: true, onOpenChange: () => dialogClosed++, closedBy: 'any', 'aria-label': 'Delete?', 'data-testid': 'confirm' }, h('text', {}, 'Sure?')));
  let nodes = render(view);
  dispatch(byId(nodes, 'more').props.onClick);
  nodes = render(view);
  dispatch(byId(nodes, 'share').props.onClick);
  // Opening the menu closed the hint; it shows again over it, as a hovered trigger's would.
  hint.open = true;
  nodes = render(view);
  assert.ok(['menu', 'sub', 'tip', 'note', 'confirm'].every(id => byId(nodes, id)), 'all open before the page is left');
  assert.equal(openPicker({ identity: '/i:0:0', kind: 'select', options: [{ value: 'a', label: 'A' }], selected: 0 }), true);
  toggled.length = 0;

  assert.equal(globalThis.__lingxiaPageLeft(), true);
  assert.equal(hasPicker(), false);
  assert.equal(takePickerResults(), '[]', 'the select keeps its value: no choice is reported');
  assert.deepEqual(toggled, ['tip false', 'sub false', 'menu false']);
  nodes = render(view);
  assert.deepEqual(['menu', 'sub', 'tip'].map(id => byId(nodes, id)), [undefined, undefined, undefined]);
  assert.ok(byId(nodes, 'note') && byId(nodes, 'confirm'), 'a manual popover and a dialog stay');
  assert.equal(dialogClosed, 0);

  assert.equal(globalThis.__lingxiaPageLeft(), false, 'nothing left to close');
});
