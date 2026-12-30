import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { LX_REQUIRED_RUNTIME_SHAPE_NAMES } from '@lingxia/test/runner';
import { expectedApp, requiredReads } from '../scripts/public-surface.mjs';
import manifest from '../logic-api-coverage.mjs';

function check(t, cases, overrides = {}, features = false) {
  const dir = mkdtempSync(join(tmpdir(), 'showcase-covers-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const report = join(dir, 'report.json');
  writeFileSync(report, JSON.stringify({
    total: cases.length, partial: false, filtered: false, meta: { platform: 'android' }, cases, ...overrides,
  }));
  const script = features ? '../feature-coverage.mjs' : '../scripts/check-covers.mjs';
  const args = features ? ['--report', report] : [report];
  return spawnSync(process.execPath, [fileURLToPath(new URL(script, import.meta.url)), ...args], { encoding: 'utf8' });
}

for (const status of ['failed', 'timeout', 'xpass']) {
  test(`covers rejects a complete run containing ${status}`, t => {
    const result = check(t, [{ status }, { status: 'passed' }]);
    assert.equal(result.status, 2, result.stderr);
    assert.match(result.stderr, /empty or failing run/);
  });
}

test('both coverage checks refuse incomplete or unreliable reports', t => {
  for (const overrides of [
    { partial: true }, { filtered: true }, { total: 2 }, { meta: {} },
    { run_errors: [{ message: 'teardown failed' }] }, { state: 'cancelled' }, { error: { message: 'run failed' } },
    { cases: [{ status: 'passed', flaky: true }] }, { cases: [{ status: 'passed', attempts: [{}, {}] }] },
  ]) {
    for (const features of [false, true]) {
      const result = check(t, [{ status: 'passed' }], overrides, features);
      assert.equal(result.status, 2, result.stderr);
    }
  }
});

test('Logic needs the right tag on the passing owner, including platform overrides', t => {
  const owners = new Map();
  for (const { api, mode, owner, owners: overrides } of manifest.apis) {
    if (mode !== 'automated') continue;
    const id = overrides?.android ?? owner;
    if (id.startsWith('PEND-')) continue;
    if (!owners.has(id)) owners.set(id, { id, assertions: [{ passed: true }], status: 'passed', covers: [] });
    owners.get(id).covers.push(api);
  }
  for (const item of owners.values()) {
    item.app_id = expectedApp(item.id);
    item.observed = [...item.covers.filter(tag => tag.startsWith('lx.')), ...(requiredReads[item.id] ?? [])];
    item.covers.push(...item.observed);
  }
  const unrelated = { id: 'UNRELATED', status: 'passed', covers: [...LX_REQUIRED_RUNTIME_SHAPE_NAMES] };
  const cases = [...owners.values(), unrelated];
  const ok = check(t, cases);
  assert.equal(ok.status, 0, ok.stderr);
  const mobile = cases.map(c => c.id !== 'HOSTAPP-AUTOSTART-001' ? c
    : { ...c, observed: c.observed.filter(key => key !== 'lx.control.autostart.enable') });
  assert.match(check(t, mobile).stderr, /lx.control.autostart.enable/);
  const sheet = owners.get('NAV-SHEET-001');
  unrelated.observed = [...sheet.observed];
  unrelated.covers.push(...sheet.covers);
  for (const invalid of [
    { app_id: 'other' }, { assertions: [] }, { assertions: [{ passed: false }] },
    { observed: sheet.observed.filter(key => key !== 'lx.nav.open') },
  ]) {
    const bad = check(t, cases.map(c => c === sheet ? { ...c, ...invalid } : c));
    assert.equal(bad.status, 1, bad.stderr);
    assert.match(bad.stderr, /lx.nav.open \(NAV-SHEET-001\)/);
  }
  owners.get('NAV-REUSE-001').status = 'skipped';
  unrelated.covers.push('lx.nav.go', 'PageHandle.opened', 'lx.nav.open');
  owners.get('NAV-SHEET-001').covers = [];
  const result = check(t, cases);
  assert.equal(result.status, 1, result.stderr);
  assert.match(result.stderr, /lx.nav.go \(NAV-REUSE-001\)/);
  assert.match(result.stderr, /lx.nav.open \(NAV-SHEET-001\)/);
});

test('a tap on a different feature cannot supply every tag in a report', t => {
  const result = check(t, [{
    id: 'PULL-002', covers: ['page:pullToRefresh', 'view:slider'],
    status: 'passed', steps: [{ name: 'page.click' }],
  }], {}, true);
  assert.equal(result.status, 1, result.stderr);
  assert.match(result.stderr, /UNCOVERED view:slider/);
  assert.doesNotMatch(result.stderr, /UNCOVERED page:pullToRefresh/);
});

test('window evidence requires both appearances on every installed Showcase page', t => {
  const light = { matcher: 'toShowContent', passed: true, message: 'home, light: page content' };
  const dark = { ...light, message: 'home, dark: page content' };
  const home = { id: 'PAGE-CONTENT-home', app_id: 'lingxia-showcase', status: 'passed', assertions: [light, dark] };
  const report = (...cases) => check(t, [{ id: 'other', status: 'passed' }, ...cases], {}, true).stderr;
  const partial = report(home);
  assert.doesNotMatch(partial, /MISSING WINDOW CONTENT PAGE-CONTENT-home /);
  assert.match(partial, /MISSING WINDOW CONTENT PAGE-CONTENT-api dark/);
  assert.doesNotMatch(partial, /MISSING WINDOW CONTENT PAGE-CONTENT-nav-lab /);
  for (const cases of [
    [home, home], [{ ...home, status: 'skipped' }], [{ ...home, app_id: 'lingxia-conformance' }],
    [{ ...home, assertions: [light, light] }], [{ ...home, assertions: [light, { ...dark, passed: false }] }],
    [{ ...home, assertions: [light, { ...dark, matcher: 'toBeVisible' }] }],
  ]) assert.match(report(...cases), /MISSING WINDOW CONTENT PAGE-CONTENT-home dark/);
});
