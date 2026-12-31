// Dedicated device only. Keep the process and dev session alive across every run.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { harmonyPlan, hostMemory, target } from './harmony-local.mjs';

export function allocation(log, since) {
  const { kind, origin, timestamp_ms: at, data } = log;
  if (kind !== 'log' || origin !== 'native' || data?.target !== 'lingxia_view'
      || !Number.isSafeInteger(at) || at <= since) return;
  const match = /^VIEW_GPU_MEMORY live=(\d+) reserved=(\d+)$/.exec(data.message);
  if (!match) return;
  const live = Number(match[1]);
  const reserved = Number(match[2]);
  assert(Number.isSafeInteger(live) && Number.isSafeInteger(reserved) && live > 0 && reserved >= live,
    'Invalid Vulkan memory report');
  return { at, live, reserved };
}

export function checkRun(plan, summary, host, sha, profile) {
  assert.deepEqual(plan.host, host, 'Host changed across runs');
  assert.equal(plan.sha, sha);
  assert.equal(summary.sha, sha);
  assert.equal(plan.profile, profile);
  assert.equal(summary.profile, profile);
  assert.equal(summary.platform, 'harmony');
  assert.equal(summary.readiness, false);
  assert.equal(summary.first.partial, false);
  assert.deepEqual(summary.first.cases.map(c => [c.id, c.status]), plan.selected.map(id => [id, 'passed']));
  assert.deepEqual(plan.selected, harmonyPlan(sha, profile).selected);
  assert.deepEqual(summary.problems, []);
  assert.deepEqual(summary.incidents, []);
  assert.equal(summary.total, plan.selected.length);
  assert.equal(summary.skipped, 0);
  assert(summary.hostKiB?.after, 'Missing process sample');
}

// Compare like post-pressure checkpoints after the same route, outside the
// timed tests. A high driver reservation alone does not prove a live leak.
export function growth(samples) {
  assert.equal(samples.length, 3);
  const limits = { live: 8 * 1024 * 1024, gl: 32 * 1024, native: 32 * 1024, pss: 64 * 1024 };
  const problems = [];
  for (const [key, budget] of Object.entries(limits)) {
    const values = samples.map(sample => key === 'live' ? sample.gpu?.live : sample.hostKiB?.[key]);
    assert(values.every(n => Number.isSafeInteger(n) && n > 0), 'Invalid sample for ' + key);
    if (values.at(-1) - values[0] > budget) problems.push('retained growth in ' + key);
  }
  return problems;
}

export function reportSince(logs, since) {
  const reports = logs.map(line => allocation(line, since)).filter(Boolean);
  assert(reports.length <= 1, 'Ambiguous allocation reports during a single trim');
  return reports[0];
}

async function main(session, serial, out) {
  assert(session && serial && out, 'Provide SESSION SERIAL NEW_OUTPUT_DIRECTORY');
  const sha = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
  const host = target(session, serial);
  const sameHost = () => assert.deepEqual(target(session, serial), host, 'Lost or replaced host');
  mkdirSync(out);
  const records = [];
  const result = { sha, host, readiness: false, records, complete: false, problems: [] };
  function record(data) {
    records.push(data);
    appendFileSync(join(out, 'steps.jsonl'), JSON.stringify(data) + '\n');
    console.log(JSON.stringify(data));
  }
  function run(profile) {
    const child = spawnSync('bash', ['scripts/automation/harmony-local.sh', session, serial, profile],
      { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
    const dir = /^Local diagnostic evidence: (.+)$/m.exec(child.stdout ?? '')?.[1];
    assert(dir, 'Missing run directory');
    record({ profile, dir, exit: child.status });
    assert.equal(child.status, 0, 'Failed ' + profile + ' in ' + dir);
    const read = name => JSON.parse(readFileSync(join(dir, name + '.json'), 'utf8'));
    const plan = read('plan');
    const summary = read('summary');
    checkRun(plan, summary, host, sha, profile);
    return summary;
  }
  const logs = () => execFileSync('lxdev',
    ['--session', session, 'logs', '--jsonl', '--grep', 'VIEW_GPU_MEMORY', '--limit', '16'],
    { encoding: 'utf8', timeout: 15000 }).trim().split('\n').filter(Boolean)
    .map(line => JSON.parse(line));
  const latest = () => Math.max(0, ...logs().map(line => allocation(line, 0)?.at ?? 0));
  const fresh = async since => {
    for (let i = 0; i < 12; i++) {
      const gpu = reportSince(logs(), since);
      if (gpu) return gpu;
      await delay(500);
    }
    throw new Error('Missing new Vulkan allocation report from the dev host');
  };
  try {
    const samples = [];
    for (let cycle = 1; cycle <= 3; cycle++) {
      for (let i = 0; i < 2; i++) run('graphics');
      // Pressure closed the idle feedback layer. Create a real surface before
      // Home so resume must tear it down and present on a different one.
      sameHost();
      execFileSync('lxdev', ['--session', session, 'app', 'eval',
        "lx.ui.toast('Graphics replay complete', { durationMs: 600 })"], { timeout: 15000 });
      const beforeHome = latest();
      const resume = run('resume');
      const background = await fresh(beforeHome);
      record({ cycle, phase: 'resumed', gpu: background, hostKiB: resume.hostKiB.after });
      sameHost();
      const beforePressure = Math.max(latest(), background.at);
      const response = execFileSync('hdc', ['-t', serial, 'shell', 'aa', 'send-memory-level', '-p', host.pid, '-l', '1'],
        { encoding: 'utf8', timeout: 15000 });
      assert.match(response, /send memory level successfully/i);
      await delay(4000);
      const gpu = await fresh(beforePressure);
      sameHost();
      const sample = { cycle, phase: 'pressure', gpu, hostKiB: hostMemory(serial, host.pid) };
      record(sample);
      samples.push(sample);
    }
    run('graphics'); // A trim that leaves invalid resources must fail the next real draw.
    sameHost();
    result.problems = growth(samples);
    result.complete = true;
    if (result.problems.length) process.exitCode = 1;
  } catch (error) {
    result.problems.push(error.message);
    throw error;
  } finally {
    writeFileSync(join(out, 'summary.json'), JSON.stringify(result, null, 2));
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main(...process.argv.slice(2));
}
