import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { repoRoot } from './android-sdk.mjs';

/** The session is this checkout's and the phone forwards to it. */
export function checkSession(sessions, name, root, forwards) {
  const matches = sessions.filter(s => s.name === name);
  const [session] = matches;
  if (matches.length !== 1 || session.target !== 'android' || session.state !== 'ready'
      || realpathSync(session.context_root) !== realpathSync(root)) throw Error('Expected this checkout’s ready Android session');
  const port = new URL(session.ws_url).port;
  if (!port || !forwards.split('\n').some(row => row.trim().split(/\s+/).at(-1) === 'tcp:' + port)) {
    throw Error('Selected phone does not forward to this dev session');
  }
}

/** The Showcase build in front: several can be installed side by side. */
export function foregroundPackage(activities) {
  const rows = [...activities.matchAll(/^\s*(?:mResumedActivity|topResumedActivity)[:=].*?\s([\w.]+)\//gm)];
  const names = [...new Set(rows.map(row => row[1]))];
  if (names.length !== 1 || !/^com\.lingxia\.example\.lxapp(?:\.quality)?\.dev$/.test(names[0])) {
    throw Error('Bring the Showcase dev build to the foreground');
  }
  return names[0];
}

/** The phone's model. An emulator's threads and memory say nothing here. */
export function phoneModel(serial, prop) {
  const model = prop('ro.product.model');
  if (!model || /^emulator-/.test(serial) || /emulator|sdk_gphone/i.test(model)
      || ['ro.kernel.qemu', 'ro.boot.qemu'].some(key => prop(key) === '1')) throw Error('Expected an Android phone');
  return model;
}

export function snapshot(pid, memory, threads) {
  if (!memory.includes('MEMINFO in pid ' + pid + ' ')) throw Error('Missing host memory counters');
  const webViews = Number(/WebViews:\s*(\d+)/.exec(memory)?.[1]);
  const pssKiB = Number(/TOTAL PSS:\s*(\d+)/.exec(memory)?.[1]);
  if (!Number.isFinite(webViews) || !pssKiB) throw Error('Missing WebView count or PSS');
  const rows = [...threads.matchAll(/^\s*(\d+)\s+(\S+)/gm)];
  if (!rows.some(row => row[1] === pid)) throw Error('Missing host threads');
  const cookies = rows.filter(row => row[2].startsWith('CookieMonster')).map(row => row[1]);
  return { pid, webViews, pssKiB, threads: rows.length, cookies, at: Date.now() };
}

// Count identities that survived a subsequent non-WebView workload and idle,
// excluding the engine's default store and anything the warm-up left behind.
export function retained(samples) {
  const { warm, baseline, web1, web2, web3, control, idle } = samples;
  if (Object.values(samples).some(sample => sample.pid !== idle.pid)) throw Error('Host restarted');
  if (!warm.cookies.length) throw Error('CookieMonster thread names unavailable on this engine');
  if (baseline.cookies.some(id => !warm.cookies.includes(id))) throw Error('Control also created cookie threads');
  return [web1, web2, web3].map((sample, i) => {
    const earlier = [warm, baseline, web1, web2].slice(0, i + 2);
    return sample.cookies.filter(id => !earlier.some(before => before.cookies.includes(id))
      && control.cookies.includes(id) && idle.cookies.includes(id));
  });
}

async function run(session, device) {
  if (!session || !device) throw Error('Pass a running Showcase session name and Android serial');
  const read = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8', timeout: 30_000 });
  const adb = (...args) => read('adb', '-s', device, ...args);
  const shell = (...args) => adb('shell', ...args).trim();
  const project = join(repoRoot, 'examples/lingxia-showcase');
  checkSession(JSON.parse(read('lxdev', '--json', 'status')).sessions, session, project, adb('reverse', '--list'));
  const model = phoneModel(device, key => shell('getprop', key));
  const pkg = foregroundPackage(shell('dumpsys', 'activity', 'activities'));
  const pid = shell('pidof', pkg);
  if (!/^\d+$/.test(pid)) throw Error('Expected one running Showcase process');
  const parent = join(project, 'conformance/test-results');
  mkdirSync(parent, { recursive: true });
  const dir = mkdtempSync(join(parent, 'webview-lifetime-'));
  console.log(dir);
  const samples = {};
  const result = { model, pkg, samples };
  const save = () => writeFileSync(join(dir, 'lifetime.json'), JSON.stringify(result, null, 2));
  async function measure(name, id) {
    if (id) {
      const output = join(dir, name);
      execFileSync('lxdev', ['--session', session, 'test', '--preset', 'android', '--id', id, '--output-dir', output],
        { cwd: join(project, 'conformance'), stdio: 'inherit', timeout: 180_000 });
      const { cases } = JSON.parse(readFileSync(join(output, 'report.json'), 'utf8'));
      if (cases.length !== 1 || cases[0].id !== id || cases[0].status !== 'passed' || cases[0].flaky) {
        throw Error('Missing clean pass for ' + id);
      }
      await wait(2000);
    }
    if (shell('pidof', pkg) !== pid) throw Error('Host restarted');
    const sample = snapshot(pid, shell('dumpsys', 'meminfo', pid), shell('ps', '-T', '-p', pid, '-o', 'TID,CMD'));
    samples[name] = sample;
    console.log(name, { ...sample, cookies: sample.cookies.length });
    save();
  }
  const web = 'PAGE-CONTENT-view-web';
  await measure('warm', web);
  await measure('baseline', 'LOGIC-001');
  for (const name of ['web1', 'web2', 'web3']) await measure(name, web);
  await measure('control', 'LOGIC-001');
  await wait(60_000);
  await measure('idle');
  result.retained = retained(samples);
  save();
  if (samples.idle.webViews || result.retained.some(ids => ids.length)) {
    throw Error('WebViews or new CookieMonster threads persisted. Inspect ' + join(dir, 'lifetime.json'));
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await run(...process.argv.slice(2));
