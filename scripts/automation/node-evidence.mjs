import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { head } from './showcase-plan.mjs';
import { view } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';

const pages = 'examples/lingxia-showcase/tests/';
const unit = 'packages/lingxia-logic/tests/runtime/mount.test.ts';
const wire = 'packages/lingxia-view/tests/element-inventory.test.mjs';
const page = (file, name, ...members) => [pages + file + '.test.mjs', name, 'pageMock', members];

// Match on both file and full title. A passing package never fills these cells.
export const owners = [
  [unit, 'persist: { key } reads and writes one lx.storage key', 'unitMock', ['lx.storage.get', 'lx.storage.set']],
  [unit, 'an action that calls lx.pick.file runs against a mock lx', 'unitMock', ['lx.pick.file']],
  [unit, 'mock device metadata survives a page data snapshot', 'unitMock', ['lx.device.info.brand', 'lx.device.info.model']],
  ...view.map(member => [wire, 'author and decode ' + member.slice(5), 'wire', [member]]),
  page('todo-logic', 'saved tasks load, and the first change saves them as one value', 'lx.storage.get', 'lx.storage.set'),
  page('todo-logic', 'a change shows at once; a failed save is reported and the next save clears it', 'lx.storage.set'),
  page('todo-logic', 'edits made while a save is in flight land as one later save of the newest value', 'lx.storage.set'),
  page('device-routing', 'a network listener subscribes once and stops on Stop, hide and unload', 'lx.network.status.watch'),
  page('media-lifecycle', 'video compression streams its progress and returns the result', 'lx.media.compressVideo'),
  page('media-lifecycle', 'a second preview closes the first', 'lx.media.preview'),
  page('api-logic', 'each website destination opens the page there, and a cancel opens nothing',
    'lx.nav.go', 'lx.nav.open', 'lx.openExternal', 'lx.ui.actionSheet'),
  page('api-logic', 'the app exits only once the person confirms', 'lx.ui.confirm', 'lx.control.exit'),
  [pages + 'device-page.test.mjs', 'device metadata renders the model when the market name is empty',
    'mountedMock', ['lx.device.info.brand', 'lx.device.info.model', 'lx.device.info.marketName',
      'lx.device.info.os', 'lx.device.info.osVersion', 'view:button']],
  [pages + 'device-page.test.mjs', 'screen refresh replaces stale dimensions and shows missing scale',
    'mountedMock', ['lx.device.screen.get', 'view:button']],
  [pages + 'device-page.test.mjs', 'network refresh clears old addresses on disconnect',
    'mountedMock', ['lx.network.status.get', 'view:button']],
  [pages + 'device-page.test.mjs', 'haptic controls send the selected style and recover from host refusal',
    'mountedMock', ['lx.device.haptics', 'view:button']],
  [pages + 'todo-page.test.mjs', 'Todo retries a failed load from the rendered banner without overwriting saved tasks',
    'mountedMock', ['lx.storage.get', 'lx.storage.set', 'view:button', 'view:input']],
  [pages + 'api-page.test.mjs', 'the API menu routes a choice, recovers from failed navigation and confirms exit',
    'mountedMock', ['lx.nav.go', 'lx.nav.open', 'lx.ui.actionSheet', 'lx.ui.confirm', 'lx.control.exit', 'view:button']],
];

export function nodeCases(receipt, sha) {
  if (receipt.sha !== sha || receipt.version !== 1 || !Array.isArray(receipt.tests)) throw new Error('Invalid Node evidence or revision');
  return owners.map(([file, name, layer, members]) => {
    const matches = receipt.tests.filter(item => item.file === file && item.name === name);
    const status = matches.length !== 1 ? (matches.length ? 'duplicate' : 'missing') : matches[0].status;
    if (!['passed', 'failed', 'skipped', 'duplicate', 'missing'].includes(status)) throw new Error('Unknown Node test status');
    return { file, name, layer, members, status: receipt.complete !== true && status === 'passed' ? 'incomplete' : status };
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const output = process.argv[2] ?? 'node-evidence.json';
  const sha = head();
  const dir = mkdtempSync(join(tmpdir(), 'lx-evidence-'));
  const file = join(dir, 'tests.jsonl');
  try {
    const reporter = fileURLToPath(new URL('./node-reporter.mjs', import.meta.url));
    const files = readdirSync(pages).filter(f => f.endsWith('.test.mjs')).map(f => pages + f);
    const run = spawnSync(process.execPath, ['--experimental-strip-types', '--test',
      '--test-reporter=spec', '--test-reporter-destination=stdout',
      '--test-reporter=' + reporter, '--test-reporter-destination=' + file, unit, wire, ...files], { stdio: 'inherit' });
    if (run.error) throw run.error;
    const tests = readFileSync(file, 'utf8').trim().split('\n').filter(Boolean).map(line => JSON.parse(line));
    const receipt = { version: 1, sha, complete: run.status === 0 && sha === head(), tests };
    mkdirSync(dirname(output), { recursive: true });
    writeFileSync(output, JSON.stringify(receipt, null, 2));
    const missing = nodeCases(receipt, sha).filter(c => c.status !== 'passed');
    if (missing.length) console.error('Unverified Node cases', missing.map(c => c.status + ' ' + c.name));
    if (!receipt.complete || missing.length) process.exitCode = 1;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
