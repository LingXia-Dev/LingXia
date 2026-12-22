import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, createView, configureClasses, useEnv } from '../src/internal.js';
import { envReads } from '../src/runtime/hooks.js';

const env = { appearance: 'light', highContrast: false, sizeClass: 'compact', viewport: { width: 300, height: 500 } };
const run = page => { prepare(page, createView({}, env, 0)); commit(); return envReads(); };

test('a page of role colors reads neither the appearance nor the host context', () => {
  reset(); configureClasses([{ name: 'card', when: {}, style: { backgroundColor: 'surface' } }]);
  assert.equal(run(() => h('page', {}, h('view', { className: 'card' }), h('text', {}, 'x'))), 0);
});

test('reading env.appearance or env.highContrast marks the appearance, and stays marked while the page lives', () => {
  reset(); configureClasses([]);
  assert.equal(run(() => h('page', {}, h('text', {}, useEnv().appearance))), 2);
  // A later render that does not reach the read (a recalled component would not) keeps the mark.
  assert.equal(run(() => h('page', {}, h('text', {}, 'x'))), 2);
  reset();
  assert.equal(run(() => h('page', {}, h('text', {}, String(useEnv().highContrast)))), 2);
  reset();
  assert.equal(run(() => h('page', {}, h('text', {}, useEnv().sizeClass))), 1, 'host context is its own bit');
  reset();
  assert.equal(run(() => h('page', {}, h('text', {}, 'x'))), 0, 'a reset page starts unmarked');
});

test('env.capsule is null when the host does not send it, and the host\'s box when it does', () => {
  reset(); configureClasses([]);
  const shown = view => { let seen; prepare(() => { seen = useEnv().capsule; return h('page', {}); }, view); commit(); return seen; };
  assert.equal(shown(createView({}, env, 0)), null);
  const capsule = { x: 280, y: 6, width: 87, height: 32 };
  assert.deepEqual({ ...shown(createView({}, { ...env, capsule }, 0)) }, capsule);
});

test('a class with an appearance condition marks the appearance whether or not it applies', () => {
  reset(); configureClasses([{ name: 'dark:mark', when: { appearance: 'dark' }, style: { backgroundColor: '#ff0000' } }]);
  assert.equal(run(() => h('page', {}, h('text', {}, 'x'))), 2);
  configureClasses([]);
  assert.equal(run(() => h('page', {}, h('text', {}, 'x'))), 0);
});

test('reading env.viewport or a viewport class marks the viewport; env.capsule is its own bit', () => {
  reset(); configureClasses([]);
  assert.equal(envReads(), 0);
  assert.equal(run(() => h('page', {}, h('text', {}, String(useEnv().viewport.width)))), 16);
  reset();
  assert.equal(run(() => h('page', {}, h('text', {}, String(useEnv().capsule)))), 64);
  reset(); configureClasses([{ name: 'md:wide', when: { minWidth: 600 }, style: { width: 200 } }]);
  assert.equal(run(() => h('page', {}, h('view', { className: 'md:wide' }))), 16);
});

test('a component recalled from memo that read sizeClass keeps the page reading the host context', () => {
  reset();
  const wide = { ...env, sizeClass: 'regular', canDock: true };
  let runs = 0;
  function Size() { runs++; return h('text', {}, useEnv().sizeClass); }
  const page = ({ data }) => h('page', {}, h('text', {}, String(data.n)), h(Size, {}));
  prepare(page, createView({ n: 1 }, wide, 0)); commit();
  assert.equal(envReads() & 1, 1);
  prepare(page, createView({ n: 2 }, wide, 1)); commit();
  assert.equal(runs, 1, 'recalled');
  assert.equal(envReads() & 1, 1, 'a host sizeClass change still repaints it');
});
