// Run against a completed readiness directory, including the cleanup receipt.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { harmonyEvidenceProblems } from './harmony-evidence.mjs';
import { deviceHealth } from './device-health.mjs';
import { devicePerf } from './device-perf.mjs';
import { readAttempt } from './showcase-results.mjs';
import { assertionCount, verifiedOwner } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { fullReportProblem } from '../../examples/lingxia-showcase/conformance/tests/scripts/full-report.mjs';

const androidProbes = ['GpuShareReceiverProbe', 'GpuSliderProbe'];
export function deviceProblems(summary, report, exit, sha, platform, logs = {}) {
  const problems = [...new Set(deviceHealth(report).map(event => event.id + ' ' + event.kind))];
  if (platform === 'android') {
    if (!summary.androidTarget?.model || summary.androidTarget.emulatorCheck !== 'passed') problems.push('missing Android target check');
    for (const probe of androidProbes) if (!/^PASS /m.test(logs[probe] ?? '')) problems.push(probe);
  }
  const entry = summary.apps?.find(a => a.profile === 'release' && a.app === 'lingxia-showcase');
  if (exit !== '0' || !entry?.started || entry.exit !== 0 || !entry.featureCoverage) problems.push('run or cleanup failed');
  if (entry?.logicCoverage !== true) problems.push('missing Logic coverage');
  if (entry?.result?.keyguardEvents !== 0 || entry?.result?.anrEvents?.length !== 0
      || entry?.result?.actDropped !== 0) problems.push('device interruption or dropped input');
  if (summary.rev !== sha || report.meta?.args?.showcaseSha !== sha || !/^[a-f0-9]{40}$/.test(sha)) problems.push('wrong revision');
  if (summary.platform !== platform || report.meta?.platform !== platform
      || (platform !== 'macos' && !summary.device)) problems.push('wrong device target');
  if (report.meta?.run?.profile !== 'isolated') problems.push('missing profile isolation');
  const invalid = fullReportProblem(report);
  if (invalid) problems.push(invalid);
  const ids = ['TODO-001', 'VIEW-CONTROLS-001', 'LOGIC-003', 'LOGIC-007', 'LOGIC-THEME-PREVIEW-001', 'LOGIC-THEME-PREFERENCE-001', 'LOGIC-STORAGE-ATOMIC', 'LOGIC-FS-BINARY', 'LOGIC-LIVE-001', 'VIEW-INPUT-001', 'TRANSFER-DOWNLOAD-001'];
  ids.push('LOGIC-GUEST-CONTROL', 'FS-PICK-MULTIPLE', 'FS-PICK-IMAGES');
  if (platform !== 'macos') ids.push('PHONE-PAGE-LOCK-001', 'ORIENT-LANDSCAPE-001', 'PAGE-FLOAT-LIFE-001');
  const attachments = new Map();
  if (platform !== 'macos') {
    const pull = platform.toUpperCase() + '-PULL-GESTURE-001';
    attachments.set(pull, ['refresh-strip-1.json', 'refresh-strip-2.json']);
  }
  const actions = new Map();
  if (platform === 'harmony') {
    attachments.set('HARMONY-VIDEO-ROTATION-001', ['enter-frames', 'exit-frames']);
    attachments.set('HARMONY-TAB-GESTURE-001', ['native-tab-states']);
    actions.set('HARMONY-TAB-GESTURE-001', ['chrome.tap api', 'chrome.tap home']);
    // A released window lock can restore portrait even when sensor rotation is broken.
    actions.set('HARMONY-PAGE-ORIENTATION-001', ['gesture.swipe back']);
    actions.set('ORIENT-AUTO-001', ['device.turn landscape', 'device.turn portrait']);
  }
  ids.push(...attachments.keys(), ...actions.keys());
  if (platform === 'ios') ids.push('IOS-TAB-GESTURE-001', 'IOS-CAPSULE-LANDSCAPE-001', 'ORIENT-AUTO-001');
  if (platform === 'android') ids.push('ANDROID-MORE-ACTIONS-001', 'ANDROID-PICK-DIRECTORY-001');
  for (const id of new Set(ids)) {
    const matches = report.cases?.filter(c => c.id === id) ?? [];
    const item = matches[0];
    const required = attachments.get(id) ?? [];
    const steps = actions.get(id) ?? [];
    if (matches.length !== 1 || !verifiedOwner(item)
        || ((required.length || steps.length) && (!assertionCount(item) || !item.renderers?.includes('gpu')))
        || required.some(name => !item.attachments?.some(a => a.name === name))
        || steps.some(name => !item.steps?.some(s => s.name === name && s.status === 'passed'))) problems.push(id);
  }
  return problems;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [sha, platform, dir, output] = process.argv.slice(2);
  const read = path => readFileSync(join(dir, path), 'utf8');
  try {
    const summary = JSON.parse(read('summary.json'));
    const report = JSON.parse(read('lingxia-showcase-' + platform + '/run/report.json'));
    const logs = {};
    if (platform === 'android') {
      for (const probe of androidProbes) {
        try { logs[probe] = read('lingxia-showcase-android/' + probe + '.log'); }
        catch (error) { if (error.code !== 'ENOENT') throw error; }
      }
    }
    const problems = deviceProblems(summary, report, read('exit-code').trim(), sha, platform, logs);
    const runDir = join(dir, 'lingxia-showcase-' + platform, 'run');
    if (platform === 'harmony') {
      for (const id of harmonyEvidenceProblems(report, runDir)) if (!problems.includes(id)) problems.push(id);
    }
    const timing = ['android', 'harmony'].includes(platform) ? devicePerf(report, runDir) : [];
    for (const row of timing) if (row.problems.length) problems.push(row.id);
    if (output && !problems.length) {
      const first = readAttempt(runDir, sha, platform);
      if (first.problem) throw new Error(first.problem);
      writeFileSync(output, JSON.stringify({ sha, platform, first, shard: '', readiness: true,
        androidTarget: summary.androidTarget }, null, 2), { flag: 'wx' });
    }
    const performance = report.cases.filter(c => c.tags?.includes('perf')).map(c => ({ id: c.id, status: c.status, duration: c.duration_ms }));
    console.log(JSON.stringify({ sha, platform, problems, performance, timing, build: 'optimized dev session' }, null, 2));
    if (problems.length) process.exitCode = 1;
  } catch (error) {
    console.log(JSON.stringify({ sha, platform, problems: ['Missing or invalid device evidence: ' + error.message] }));
    process.exitCode = 1;
  }
}
