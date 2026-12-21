import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, createView, useEnv, SizeClassScope, useBackHandler } from '../src/internal.js';
import { compileUtilities } from '../compiler/tailwind.mjs';
import { configureClasses } from '../src/style/classes.js';
import { decode } from './support/wire.mjs';

const render = (view, env = {}, viaCreateView = true) => {
  const input = viaCreateView ? createView({}, env, 0) : { env };
  const out = decode(prepare(view, input));
  commit();
  return out;
};
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('regular: variant follows env.sizeClass and nearest SizeClassScope', async () => {
  reset();
  configureClasses(await compileUtilities(['grid', 'grid-cols-1', 'regular:grid-cols-2']));

  function Probe({ testId }) {
    const env = useEnv();
    return h('view', { 'data-testid': testId, className: 'grid grid-cols-1 regular:grid-cols-2' },
      h('text', { 'data-testid': `${testId}-sc` }, env.sizeClass));
  }

  const view = () => h('page', {},
    h(Probe, { testId: 'outer' }),
    h(SizeClassScope, { value: 'compact' }, h(Probe, { testId: 'inner' })),
  );

  const regularNodes = render(view, { sizeClass: 'regular', viewport: { width: 800, height: 600 } });
  assert.equal(byId(regularNodes, 'outer-sc').text, 'regular');
  assert.equal(byId(regularNodes, 'inner-sc').text, 'compact');
  assert.equal(byId(regularNodes, 'outer').props.gridTemplateColumns, 'repeat(2, minmax(0, 1fr))');
  assert.equal(byId(regularNodes, 'inner').props.gridTemplateColumns, 'repeat(1, minmax(0, 1fr))');

  const compactNodes = render(view, { sizeClass: 'compact', viewport: { width: 393, height: 852 } });
  assert.equal(byId(compactNodes, 'outer-sc').text, 'compact');
  assert.equal(byId(compactNodes, 'outer').props.gridTemplateColumns, 'repeat(1, minmax(0, 1fr))');
});

test('a <dialog> opened inside a SizeClassScope takes the window\'s size class; a scope inside it still applies', async () => {
  reset();
  configureClasses(await compileUtilities(['flex-col', 'regular:flex-row']));

  function Actions({ testId }) {
    const env = useEnv();
    return h('view', { 'data-testid': testId, className: 'flex-col regular:flex-row' },
      h('text', { 'data-testid': `${testId}-sc` }, env.sizeClass));
  }

  const view = () => h('page', {},
    h(SizeClassScope, { value: 'compact' },
      h('view', {},
        h(Actions, { testId: 'opener' }),
        h('dialog', { open: true, 'aria-label': 'Confirm' },
          h(Actions, { testId: 'actions' }),
          h(SizeClassScope, { value: 'compact' }, h(Actions, { testId: 'inner' }))))),
  );

  const nodes = render(view, { sizeClass: 'regular', viewport: { width: 1280, height: 800 } });
  assert.equal(byId(nodes, 'opener-sc').text, 'compact');
  assert.equal(byId(nodes, 'actions-sc').text, 'regular');
  assert.equal(byId(nodes, 'actions').props.flexDirection, 'row');
  assert.equal(byId(nodes, 'inner-sc').text, 'compact');
  assert.equal(byId(nodes, 'inner').props.flexDirection, 'column');
});

test('SizeClassScope value="page" reads the page\'s size class under a compact scope; a scope inside it still applies', async () => {
  reset();
  configureClasses(await compileUtilities(['flex-col', 'regular:flex-row']));
  function Actions({ testId }) {
    return h('view', { 'data-testid': testId, className: 'flex-col regular:flex-row' },
      h('text', { 'data-testid': `${testId}-sc` }, useEnv().sizeClass));
  }
  const view = () => h('page', {},
    h(SizeClassScope, { value: 'compact' },
      h('view', {},
        h(Actions, { testId: 'pane' }),
        h(SizeClassScope, { value: 'page' },
          h('view', {},
            h(Actions, { testId: 'page' }),
            h(SizeClassScope, { value: 'compact' }, h(Actions, { testId: 'inner' })))))));
  const nodes = render(view, { sizeClass: 'regular', viewport: { width: 1280, height: 800 } });
  assert.equal(byId(nodes, 'pane-sc').text, 'compact');
  assert.equal(byId(nodes, 'page-sc').text, 'regular');
  assert.equal(byId(nodes, 'page').props.flexDirection, 'row');
  assert.equal(byId(nodes, 'inner-sc').text, 'compact');
  assert.equal(byId(nodes, 'inner').props.flexDirection, 'column');
  // With no outer scope it changes nothing.
  const bare = render(() => h('page', {}, h(SizeClassScope, { value: 'page' }, h(Actions, { testId: 'bare' }))), { sizeClass: 'compact', viewport: { width: 390, height: 800 } });
  assert.equal(byId(bare, 'bare-sc').text, 'compact');
});

test('a <dialog> element\'s own regular: classes read the page\'s size class, not its opener\'s scope', async () => {
  reset();
  configureClasses(await compileUtilities(['flex-col', 'regular:flex-row']));
  const view = () => h('page', {},
    h(SizeClassScope, { value: 'compact' },
      h('dialog', { open: true, 'aria-label': 'Confirm', 'data-testid': 'panel', className: 'flex-col regular:flex-row' },
        h('text', {}, 'x'))));
  const nodes = render(view, { sizeClass: 'regular', viewport: { width: 1280, height: 800 } });
  assert.equal(byId(nodes, 'panel').props.flexDirection, 'row');
});

test('a recalled component restyles when the SizeClassScope its regular: classes read changes', async () => {
  reset();
  configureClasses(await compileUtilities(['grid', 'grid-cols-1', 'regular:grid-cols-2']));
  // No props and no env read: only the class's own scope read can bring it back.
  function Box() { return h('view', { 'data-testid': 'box', className: 'grid grid-cols-1 regular:grid-cols-2' }); }
  const view = ({ data }) => h('page', {}, h(SizeClassScope, { value: data.size }, h(Box, {})));
  const columns = size => byId(decode(prepare(view, createView({ size }, { sizeClass: 'compact' }, 0))), 'box').props.gridTemplateColumns;
  assert.equal(columns('compact'), 'repeat(1, minmax(0, 1fr))'); commit();
  assert.equal(columns('regular'), 'repeat(2, minmax(0, 1fr))'); commit();
});

test('bleed is allowed on direct <page> children and rejected on nested nodes', () => {
  reset();
  const valid = () => h('page', { title: 'Map' },
    h('view', { bleed: true, 'data-testid': 'hero' }),
    h('view', { bleed: 'top', 'data-testid': 'top' }),
  );
  const nodes = render(valid, { sizeClass: 'compact' });
  assert.equal(nodes[0].props.pageTitle, 'Map');
  assert.equal(byId(nodes, 'hero').props.bleed, 'all');
  assert.equal(byId(nodes, 'top').props.bleed, 'top');

  const invalid = () => h('page', {},
    h('view', {}, h('view', { bleed: true })),
  );
  assert.throws(() => render(invalid, { sizeClass: 'compact' }), /VIEW_BLEED_PARENT/);
});

test('env.insets exposes logical inlineStart and inlineEnd for LTR and RTL', () => {
  reset();
  const view = () => {
    const env = useEnv();
    return h('page', {}, h('text', { 'data-testid': 'edges' },
      `${env.insets.inlineStart},${env.insets.inlineEnd}`));
  };
  const ltr = render(view, { direction: 'ltr', insets: { top: 0, right: 20, bottom: 0, left: 10 } });
  assert.equal(byId(ltr, 'edges').text, '10,20');

  const rtl = render(view, { direction: 'rtl', insets: { top: 0, right: 20, bottom: 0, left: 10 } }, false);
  assert.equal(byId(rtl, 'edges').text, '20,10');
});

test('useBackHandler validates arguments cleanly', () => {
  reset();
  const ok = () => {
    useBackHandler(() => {});
    return h('page', {});
  };
  assert.doesNotThrow(() => render(ok, { sizeClass: 'compact' }));

  const badEnabled = () => {
    useBackHandler({ enabled: { enabled: { enabled: { enabled: 'yes' } } } }, { enabled: { enabled: { enabled: { enabled: () => {} } } } });
    return h('page', {});
  };
  assert.throws(() => render(badEnabled, { sizeClass: 'compact' }), /VIEW_BACK/);
});

test('useEnv fills contract defaults for omitted optional environment fields', () => {
  reset();
  let seen;
  const view = () => {
    seen = { ...useEnv() };
    return h('page', {});
  };
  render(view, {
    appearance: 'light',
    language: 'zh-Hans-CN',
    viewport: { width: 720, height: 900 },
    insets: { top: 20, right: 0, bottom: 16, left: 0 },
    keyboard: { height: 0 },
    pointer: 'coarse',
  });
  assert.equal(seen.sizeClass, 'regular');
  assert.equal(seen.timeZone, 'UTC');
  assert.equal(seen.hourCycle, 'h23');
  assert.equal(seen.firstWeekday, 1);
  assert.equal(seen.reducedMotion, false);
  assert.equal(seen.highContrast, false);
  assert.equal(seen.motionScale, 1);
  assert.equal(seen.textScale, 1);
  assert.equal(seen.canDock, false);
  assert.equal(seen.hinge, null);
  assert.equal(seen.capsule, null);
  assert.deepEqual(seen.safeArea, { top: 20, right: 0, bottom: 16, left: 0, inlineStart: 0, inlineEnd: 0 });
});

test('a popover in a compact scope docks and dims by the scope, as its panel\'s classes do', async () => {
  reset();
  configureClasses(await compileUtilities(['backdrop:bg-black', 'regular:backdrop:bg-transparent']));
  const view = () => h('page', {}, h(SizeClassScope, { value: 'compact' }, h('view', {},
    h('popover', { id: 'p', open: true, onOpenChange: () => {}, 'aria-label': 'P', 'data-testid': 'p', className: 'backdrop:bg-black regular:backdrop:bg-transparent' }, h('text', {}, 'x')))));
  const nodes = render(view, { appearance: 'light', sizeClass: 'regular', viewport: { width: 1280, height: 800 } });
  const scrim = byId(nodes, 'p-backdrop');
  assert.equal(scrim.props.background ?? scrim.props.backgroundColor, '#000000', 'the compact backdrop, not the window\'s regular: one');
});
