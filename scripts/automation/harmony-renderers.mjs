// From the checkout running a dedicated Harmony Showcase session, guest closed:
// node scripts/automation/harmony-renderers.mjs --serial DEVICE --session NAME --out NEW_DIR
// One five-page round, without restarting the host. Compare like starting states.
// PSS includes proportional shared memory. Neither a host delta nor the first
// renderer's PSS measures the cost of switching from SINGLE to MULTIPLE.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { appendFileSync, mkdirSync, realpathSync, writeFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { parseArgs, promisify } from 'node:util';

const bundle = 'app.lingxia.lxapp.example';
const guest = 'lingxia-conformance';

export function checkTarget(sessions, session, serial, rules, project) {
  const matches = sessions.filter(s => s.name === session);
  const [s] = matches;
  assert(matches.length === 1 && s.target === 'harmony' && s.state === 'ready'
    && realpathSync(s.context_root) === realpathSync(project), 'Expected this checkout’s ready Harmony session');
  const port = new URL(s.ws_url).port;
  const routes = rules.trim().split(/\r?\n/).map(row => row.trim().split(/\s+/))
    .filter(([, from, to, kind]) => /^tcp:\d+$/.test(from) && to === 'tcp:' + port && kind === '[Reverse]');
  assert(port && routes.length === 1 && routes[0][0] === serial, 'Check USB device and session reverse port');
  return s.host_build;
}

export function processes(ps) {
  const found = ps.split(/\r?\n/).map(line => line.trim().split(/\s+/))
    .filter(([, , , name]) => name === bundle || name === bundle + ':render')
    .map(([pid, ppid, uid, name]) => {
      assert([pid, ppid, uid].every(v => /^\d+$/.test(v)), 'Expected numeric process identity');
      return { pid: Number(pid), ppid: Number(ppid), uid: Number(uid), name };
    });
  assert(found.filter(p => p.name === bundle).length === 1, 'Expected one Showcase host');
  return found.sort((a, b) => a.name.localeCompare(b.name) || a.pid - b.pid);
}

export function memory(dump) {
  const total = dump.match(/^\s*Total[ \t]+(\d+(?:[ \t]+\d+){9})[ \t]*$/m);
  assert(total && /Pss\s+Shared\s+Shared\s+Private\s+Private/.test(dump), 'Unexpected hidumper memory table');
  const [pss, , , clean, dirty, , swapPss, , heapAlloc] = total[1].split(/\s+/).map(Number);
  const field = name => {
    const match = dump.match(new RegExp('^\\s*' + name + '\\s+(\\d+)', 'm'));
    assert(match, 'Missing ' + name);
    return Number(match[1]);
  };
  const jsvm = /^\s*jsvm heap\s+(\d+)/m.exec(dump);
  return { pss, private: clean + dirty, rss: field('VmRSS:'), gl: field('GL'), graph: field('Graph'),
    native: field('native heap'), swapPss, heapAlloc, ...(jsvm && { jsvm: Number(jsvm[1]) }) };
}

export function checkStep(current, previous, restored) {
  const { ids, epoch, host, renderers } = current;
  assert.deepEqual(host, previous.host, 'Showcase host changed');
  if (restored) {
    assert.deepEqual(ids, restored.ids, 'Page stack changed on back');
    assert.equal(epoch, restored.epoch, 'Web document reloaded on back');
    assert.deepEqual(renderers, restored.renderers, 'Renderer did not exit or a retained renderer changed');
  } else {
    assert.deepEqual(ids.slice(0, -1), previous.ids, 'Page stack changed on push');
    assert.equal(renderers.length, previous.renderers.length + 1, 'Expected one new renderer');
    for (const proc of previous.renderers) assert.deepEqual(renderers.find(p => p.pid === proc.pid), proc);
  }
}

async function main() {
  const { values: { serial, session, out } } = parseArgs({ options: {
    serial: { type: 'string' }, session: { type: 'string' }, out: { type: 'string' },
  } });
  assert(serial?.trim() && session?.trim() && out?.trim(), 'Required: --serial DEVICE --session NAME --out NEW_DIR');
  const run = promisify(execFile);
  async function read(file, ...args) {
    try {
      return (await run(file, args, { timeout: 20000 })).stdout;
    } catch (error) {
      // CLI errors may echo the session URL.
      throw new Error(file + ' failed (' + (error.signal || error.code) + ')');
    }
  }
  const hdc = (...args) => read('hdc', '-t', serial, ...args);
  const shell = command => hdc('shell', command);
  const lx = async (...args) => JSON.parse(await read('lxdev', '--json', '--session', session, ...args));
  const inspect = async () => processes(await shell('ps -A -o PID,PPID,UID,NAME | grep -F ' + bundle));
  checkTarget(JSON.parse(await read('lxdev', '--json', 'status')).sessions, session, serial,
    await hdc('fport', 'ls'), 'examples/lingxia-showcase');
  const apps = await lx('app', 'list');
  assert(apps.length === 1 && apps[0].current && apps[0].appid === 'lingxia-showcase', 'Leave only Showcase open');
  const initial = await inspect();
  assert.equal(initial.length, 1, 'Close existing WebViews first');
  mkdirSync(out);

  const stop = new AbortController();
  const cancel = () => stop.abort();
  const pause = ms => delay(ms, undefined, { signal: stop.signal });
  const query = async key => (await lx('page', 'query', '[data-testid="wv-state-' + key + '"]', '--app', guest)).ariaLabel;
  async function sample(label, n) {
    await pause(3000);
    const pages = (await lx('page', 'list', '--app', guest)).pages.filter(p => p.opened);
    assert.equal(pages.length, n + 1);
    const ids = pages.map(({ name, lifecycle, instance_id }, index) => {
      assert.equal(name, index ? 'spec-webview' : 'home');
      assert.equal(lifecycle, index === n ? 'visible' : 'hidden');
      assert(instance_id);
      return instance_id;
    });
    let epoch = null;
    if (n) {
      assert.equal(await query('load'), 'title=Embed Demo|origin=lxapp|iframeClean=true');
      epoch = /^epoch=([^|]+)\|/.exec(await query('epoch'))?.[1];
      assert(epoch, 'Missing document epoch');
    }
    const [host, ...renderers] = await inspect();
    assert.deepEqual(host, initial[0], 'Host restarted');
    const time = new Date().toISOString();
    const kib = {};
    for (const proc of [host, ...renderers]) {
      stop.signal.throwIfAborted();
      assert.deepEqual((await inspect()).find(p => p.pid === proc.pid), proc);
      const dump = await shell('grep "^VmRSS:" /proc/' + proc.pid + '/status; hidumper --mem ' + proc.pid);
      writeFileSync(out + '/' + label + '-' + proc.pid + '.txt', dump);
      kib[proc.pid] = memory(dump);
    }
    assert.deepEqual(await inspect(), [host, ...renderers], 'Process changed during sampling');
    const hostPss = kib[host.pid].pss;
    const rendererPss = renderers.reduce((sum, p) => sum + kib[p.pid].pss, 0);
    const row = { time, label, ids, epoch, host, renderers, kib, hostPss, rendererPss };
    appendFileSync(out + '/samples.jsonl', JSON.stringify(row) + '\n');
    console.log(label, renderers.length, 'renderers, host / renderer PSS (KiB)', hostPss, rendererPss);
    return row;
  }

  process.on('SIGINT', cancel);
  process.on('SIGTERM', cancel);
  let failed = false;
  try {
    await lx('app', 'open', guest);
    const base = await sample('base', 0);
    assert.deepEqual(base.renderers, []);
    const stack = [base];
    for (let n = 1; n <= 5; n++) {
      await lx('app', 'nav', 'go', 'spec-webview', '--param', 'probe=' + n, '--app', guest);
      const row = await sample('open' + n, n);
      checkStep(row, stack.at(-1));
      assert(!stack.some(p => p.epoch === row.epoch || p.ids.at(-1) === row.ids.at(-1)), 'Expected independent pages');
      stack.push(row);
    }
    for (let n = 4; n >= 0; n--) {
      await lx('app', 'nav', 'back', '--app', guest);
      checkStep(await sample('back' + n, n), stack[n + 1], stack[n]);
    }
    await pause(12000);
    const idle = await sample('idle', 0);
    checkStep(idle, base, base);
    console.log('All renderers exited. Host PSS delta (KiB, diagnostic only):', idle.hostPss - base.hostPss);
  } catch (error) {
    failed = true;
    throw error;
  } finally {
    try { await lx('app', 'close', '--app', guest); }
    catch (error) {
      if (!failed) throw error;
      console.error('Could not confirm guest cleanup');
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch(error => {
    console.error(error instanceof SyntaxError ? 'Invalid command output' : error.message);
    process.exitCode = 1;
  });
}
