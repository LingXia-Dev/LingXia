import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { API_JSON, breakingChanges, compatible, unionParts } from './check-api-compat.mjs';

const call = (text, parameters, returns) => ({ text, parameters, returns });
const param = (name, type, required = true) => ({ name, type, required });

function api({ members = [], types = [], exports = {} } = {}) {
  return { schema: 1, exports, members, types };
}

const wifi = (connect) => ({
  path: 'lx.network.wifi.connect',
  kind: 'function',
  entry: 'global',
  signatures: [connect],
});
const options = (fields) => ({ name: 'ConnectWifiOptions', fields });
const field = (name, type, required = true) => ({ name, type, required });
const changes = (before, after) => breakingChanges(before, after).map(({ audience, change }) => `${audience} ${change}`);

test('splits only the top-level union', () => {
  assert.deepEqual([...unionParts("'a' | Promise<'b' | 'c'> | ((x: 'd' | 'e') => void)")], [
    "'a'",
    "Promise<'b' | 'c'>",
    "((x: 'd' | 'e') => void)",
  ]);
});

test('a call may take more and a result may give more or less', () => {
  assert.equal(compatible("'a'", "'a' | 'b'", 'in'), true);
  assert.equal(compatible("'a' | 'b'", "'a'", 'in'), false);
  assert.equal(compatible("'a' | 'b'", "'a'", 'out'), true);
  assert.equal(compatible("'a'", "'a' | 'b'", 'out'), true);
  assert.equal(compatible("'a' | 'b'", "'a' | 'c'", 'out'), false);
  assert.equal(compatible('string', 'number', 'both'), false);
});

test('a removed member breaks its audience; a control member is the Control app\'s', () => {
  const before = api({
    members: [
      { path: 'lx.app.info', kind: 'property', entry: 'global', type: 'AppInfo', signatures: [] },
      { path: 'lx.control.exit', kind: 'function', entry: 'global', signatures: [call('exit(): void', [], 'void')] },
    ],
  });
  assert.deepEqual(changes(before, api()), ['app lx.app.info: removed', 'control lx.control.exit: removed']);
});

test('a new optional parameter keeps a call; a new required one or a narrower type does not', () => {
  const before = api({ members: [wifi(call('connect(ssid: string)', [param('ssid', 'string')], 'Promise<void>'))] });
  const optional = api({
    members: [wifi(call('connect(ssid, options?)', [param('ssid', 'string'), param('options', 'SignalOptions', false)], 'Promise<void>'))],
  });
  const required = api({
    members: [wifi(call('connect(ssid, password)', [param('ssid', 'string'), param('password', 'string')], 'Promise<void>'))],
  });
  const narrower = api({ members: [wifi(call("connect(ssid: 'home')", [param('ssid', "'home'")], 'Promise<void>'))] });
  assert.deepEqual(changes(before, optional), []);
  assert.equal(changes(before, required).length, 1);
  assert.equal(changes(before, narrower).length, 1);
});

test('an option type may gain optional fields but not required ones', () => {
  const member = wifi(call('connect(options)', [param('options', 'ConnectWifiOptions')], 'Promise<void>'));
  const before = api({ members: [member], types: [options([field('ssid', 'string')])] });
  const added = (required) => api({ members: [member], types: [options([field('ssid', 'string'), field('password', 'string', required)])] });
  assert.deepEqual(changes(before, added(false)), []);
  assert.deepEqual(changes(before, added(true)), ['app ConnectWifiOptions.password: added as required']);
});

test('a result type may gain required fields but not lose one', () => {
  const member = {
    path: 'lx.network.wifi.current',
    kind: 'function',
    entry: 'global',
    signatures: [call('current()', [], 'Promise<WifiInfo>')],
  };
  const info = (fields) => ({ name: 'WifiInfo', fields });
  const before = api({ members: [member], types: [info([field('ssid', 'string')])] });
  assert.deepEqual(changes(before, api({ members: [member], types: [info([field('ssid', 'string'), field('bssid', 'string')])] })), []);
  assert.deepEqual(changes(before, api({ members: [member], types: [info([])] })), ['app WifiInfo.ssid: removed']);
});

test('what a callback is handed is read, not passed in', () => {
  const member = {
    path: 'lx.network.wifi.onChange',
    kind: 'event',
    entry: 'global',
    signatures: [call('onChange(callback)', [param('callback', '(change: WifiChange) => void')], '() => void')],
  };
  const change = (fields) => ({ name: 'WifiChange', fields });
  const before = api({ members: [member], types: [change([field('connected', 'boolean')])] });
  const after = api({ members: [member], types: [change([field('connected', 'boolean'), field('ssid', 'string')])] });
  assert.deepEqual(changes(before, after), []);
});

test('internal entries are not gated', () => {
  const before = api({
    members: [{ path: 'TerminalPreviewController.close', kind: 'function', entry: '@lingxia/logic/internal/terminal-settings', type: 'unknown', signatures: [] }],
    exports: { '@lingxia/logic/internal/terminal-settings': ['TerminalSettingsValue'] },
  });
  assert.deepEqual(changes(before, api()), []);
});

test('a name an entry stops exporting breaks an import', () => {
  const before = api({ exports: { '@lingxia/logic': ['WifiInfo'] }, types: [{ name: 'WifiInfo', fields: [] }] });
  const after = api({ exports: { '@lingxia/logic': [] }, types: [{ name: 'WifiInfo', fields: [] }] });
  assert.deepEqual(changes(before, after), ['app @lingxia/logic no longer exports WifiInfo']);
});

test('an unmarked break since the release fails; a `!` commit lets it through', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'lx-compat-'));
  const git = (...args) => execFileSync('git', args, { cwd: dir, encoding: 'utf8' });
  const write = (value) => {
    mkdirSync(path.join(dir, path.dirname(API_JSON)), { recursive: true });
    writeFileSync(path.join(dir, API_JSON), JSON.stringify(value));
    git('add', '.');
  };
  git('init', '-q', '-b', 'main');
  git('config', 'user.email', 'test@example.com');
  git('config', 'user.name', 'Test');
  const member = { path: 'lx.app.info', kind: 'property', entry: 'global', type: 'AppInfo', signatures: [] };
  write(api({ members: [member] }));
  git('commit', '-qm', 'chore: release');
  git('tag', 'lingxia-logic-v1.0.0');
  write(api());
  git('commit', '-qm', 'refactor(logic): drop lx.app.info');
  const script = fileURLToPath(new URL('./check-api-compat.mjs', import.meta.url));
  const run = () => spawnSync(process.execPath, [script], { cwd: dir, encoding: 'utf8' });
  const unmarked = run();
  assert.equal(unmarked.status, 1);
  assert.match(unmarked.stderr, /lx\.app\.info: removed/);
  git('commit', '-q', '--amend', '-m', 'refactor(logic)!: drop lx.app.info');
  assert.equal(run().status, 0);
});
