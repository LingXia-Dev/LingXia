import { test } from 'node:test';
import assert from 'node:assert/strict';
import { configureActions, describe, h, dispatch, takeActionRequests, receiveActionResponse, takeActionErrors } from '../src/internal.js';
import { rendered } from './support/wire.mjs';

const link = to => () => h('text', {}, h('link', { to }, 'go'));

test('a link with to asks Logic to navigate and reports a refusal', async () => {
  configureActions({ __names: [], __modes: {} });
  const to = { page: 'detail', params: { id: 7 } };
  const { props } = rendered(link(to)).children[0];
  assert.equal(dispatch(props.onClick), true);
  const frame = JSON.parse(takeActionRequests()[0]);
  assert.equal(frame.method, 'nav.go');
  assert.deepEqual(frame.params, to);

  receiveActionResponse({ v: 2, kind: 'res', id: frame.id, ok: false, error: { code: 'E_NOT_FOUND', message: 'page name: detail' } });
  for (let i = 0; i < 4; i++) await Promise.resolve();
  assert.match(takeActionErrors()[0] ?? "", /detail/);
});

test('a malformed to fails at render', () => {
  const throwsOn = (to, pattern) => assert.throws(() => describe(link(to), {}), pattern);
  throwsOn({ page: 'a', tab: 'b' }, /exactly one/);
  throwsOn({ back: 0 }, /positive integer/);
  throwsOn({ url: '' }, /non-empty string/);
  assert.throws(() => describe(() => h('text', {}, h('link', { to: { tab: 'home' }, onClick() {} }, 'x')), {}), /not two/);
  describe(link({ app: 'other', page: 'home' }), {});
});

test('a <button to> with role="menuitem" navigates and closes its menu; it takes no other role and no action of its own', async () => {
  const { prepare, commit, reset } = await import('../src/internal.js');
  const { decode } = await import('./support/wire.mjs');
  reset();
  configureActions({ __names: [], __modes: {} });
  const toggled = [];
  const view = () => h('page', {},
    h('button', { popoverTarget: 'menu', 'data-testid': 'more', 'aria-label': 'More' }),
    h('popover', { id: 'menu', mode: 'auto', role: 'menu', onOpenChange: open => toggled.push(open), 'data-testid': 'menu' },
      h('button', { to: { page: 'settings' }, role: 'menuitem', 'data-testid': 'settings' }, h('text', {}, 'Settings'))));
  const render = () => { const nodes = decode(prepare(view, {})); commit(); return nodes; };
  let nodes = render();
  dispatch(nodes.find(node => node.testId === 'more').props.onClick);
  nodes = render();
  const row = nodes.find(node => node.testId === 'settings');
  assert.equal(row.props.role, 'menuitem');
  assert.equal(row.props.link, 1, 'the flag tells the core it is a link, whatever its role');
  dispatch(row.props.onClick);
  assert.equal(JSON.parse(takeActionRequests()[0]).method, 'nav.go');
  assert.deepEqual(toggled, [true, false], 'the menu closed');
  const refused = props => assert.throws(() => describe(() => h('page', {}, h('button', { to: { page: 'a' }, ...props }, 'A')), {}), /VIEW_PROP/);
  for (const props of [{ role: 'tab' }, { onClick() {} }, { popoverTarget: 'menu' }, { repeat: true }, { drag: 'y' }, { onPointer() {} }, { 'aria-checked': true }])
    refused(props);
  // A link keeps its state and its hint; a disabled one is still a link.
  const kept = decode(prepare(() => h('page', {}, h('button', { to: { page: 'a' }, 'aria-current': 'page', interestFor: 'tip', disabled: true, 'data-testid': 'a' }, 'A'),
    h('popover', { id: 'tip', mode: 'hint' }, h('text', {}, 'Tip'))), {}));
  commit();
  const a = kept.find(node => node.testId === 'a');
  assert.equal(a.props.link, 1);
  assert.equal(a.props.onClick, undefined, 'disabled stops the press');
  assert.throws(() => describe(() => h('text', {}, h('link', { to: { page: 'a' }, role: 'menuitem' }, 'A')), {}), /VIEW_PROP/);
  assert.throws(() => describe(() => h('button', { to: { page: 'a' } }, h('view', {}, h('button', { to: { page: 'b' } }, 'B'))), {}), /VIEW_LINK: a <button to> cannot sit inside another/);
});
