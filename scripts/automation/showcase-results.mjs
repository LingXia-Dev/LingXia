import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { evidence, expectedApp, assertionCount, proofProblem, requiredReads, logic, publicGaps, view } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { fullCases, groups } from './showcase-plan.mjs';

const tracked = new Set([...fullCases, ...Object.values(groups).flatMap(group => group.ids)]);
export { requiredReads };
const red = ['failed', 'timeout', 'xpass'];

// Mirrors @lingxia/test's stableHash(resolvedId) partition. A missing shard
// must leave its own IDs missing, even if another job submitted those IDs.
export function belongs(id, shard) {
  if (!shard) return true;
  const [index, count] = shard.split('/').map(Number);
  let hash = 2166136261;
  for (let i = 0; i < id.length; i++) hash = Math.imul(hash ^ id.charCodeAt(i), 16777619);
  return (hash >>> 0) % count === index - 1;
}

const members = new Set([...logic, ...view]);
export function readAttempt(dir, sha, platform, shard = '', retry = false) {
  const path = join(dir, 'report.json');
  if (!existsSync(path)) return { problem: 'no report' };
  try {
    const report = JSON.parse(readFileSync(path, 'utf8'));
    const control = report.meta?.run ?? {};
    const list = value => typeof value === 'string' ? JSON.parse(value || '[]') : value ?? [];
    const tags = list(control.tags);
    const ids = control.id ? [control.id] : list(control.ids);
    const cases = report.cases;
    const run = { runId: report.run_id, state: report.state, total: report.total, durationMs: report.duration_ms,
      filtered: report.filtered, partial: report.partial, shard: control.shard ?? '' };
    if (!sha || report.meta?.args?.showcaseSha !== sha) return { ...run, problem: 'wrong commit' };
    if (report.schema_version !== 1 || report.meta?.platform !== platform || control.profile !== 'isolated'
        || (report.meta.run_settings && report.meta.run_settings.profile !== 'empty')) {
      return { ...run, problem: 'wrong platform, profile or report version' };
    }
    if (!Array.isArray(cases) || !cases.length || cases.length !== report.total
        || !Array.isArray(ids) || !Array.isArray(tags)) return { ...run, problem: 'invalid case list' };
    if ((run.shard !== shard && !(retry && ids.length && !run.shard))
        || control.grep || control.locations || tags.some(tag => tag !== '!perf')
        || (run.filtered !== Boolean(run.shard || tags.length || ids.length))
        || (ids.length && cases.some(c => !ids.includes(c.id)))) return { ...run, problem: 'unexpected selection' };
    run.ids = ids;
    run.tags = tags;
    if (platform === 'android') run.apkSha256 = report.meta.args.apkSha256;
    run.failures = cases.filter(c => red.includes(c.status)).length;
    // lxdev adds state/run_id when completing reports on the client. The
    // normal runner-written report can lack both.
    if (cases.some(c => !['passed', 'skipped', 'xfail', ...red].includes(c.status))
        || report.partial !== false || report.run_errors?.length || report.error
        || (run.state && run.state !== (run.failures ? 'failed' : 'passed'))
        || red.some(status => report[status] != null && report[status] !== cases.filter(c => c.status === status).length)) {
      run.problem = 'interrupted or run error';
    }
    run.skipped = cases.filter(c => c.status === 'skipped').length;
    run.flaky = cases.filter(c => c.flaky || c.attempts?.length > 1).length;
    run.reached = run.problem || run.failures || run.flaky ? [] : evidence(cases);
    // A focused plan can also select regression IDs outside the core groups.
    const selected = new Set(ids);
    run.cases = cases.filter(c => retry || red.includes(c.status) || selected.has(c.id) || tracked.has(c.id) || c.covers?.some(tag => members.has(tag)) || platform === 'android').map(c => ({
      argumentClaims: c.covers?.filter(tag => tag.startsWith('args:lx.')),
      claims: (c.covers ?? []).filter(tag => members.has(tag)), assertions: assertionCount(c),
      renderers: c.renderers, dropped: c.act_dropped, pressed: c.act_pressed, dispatched: c.act_dispatched,
      routed: c.network_summary?.routed, real: c.network_summary?.real,
      id: c.id, app: c.app_id, reached: evidence([c]), status: c.status, durationMs: c.duration_ms,
      ...(c.status === 'skipped' && { reason: c.reason }),
      attempts: c.attempts?.map(attempt => attempt.status), flaky: c.flaky,
    }));
    return run;
  } catch {
    return { problem: 'unreadable report' };
  }
}

export function collect(dir, sha, platform, shard = '') {
  if (!['macos', 'windows', 'android', 'ios', 'harmony', 'runner'].includes(platform)) throw new Error('Unknown Showcase platform');
  const current = join(dir, platform);
  const archived = current + '-attempt-1';
  const retried = existsSync(archived);
  return {
    sha, platform, shard,
    first: readAttempt(retried ? archived : current, sha, platform, shard, false),
    ...(retried && { retry: readAttempt(current, sha, platform, shard, true) }),
  };
}

function outcome(run, id) {
  const matches = run?.cases?.filter(c => c.id === id) ?? [];
  if (!run) return 'missing';
  if (matches.length > 1) return 'duplicate';
  const [item] = matches;
  const app = expectedApp(id);
  if (item && item.app !== app) return 'wrong app';
  if (red.includes(item?.status)) return 'failed';
  if (run.problem) return 'incomplete';
  if (!item) return 'missing';
  if (item.status !== 'passed') return ['xfail', 'skipped'].includes(item.status) ? item.status : 'invalid';
  if (item.flaky || item.attempts?.length > 1) return 'flaky';
  return proofProblem(item) ?? 'passed';
}

// Desktop wrappers use --last-failed. Require the whole failure set, including
// cases outside the plan, and keep their first outcomes for the coverage matrix.
export function recoveredFailures({ platform, first, retry }) {
  if (!['macos', 'windows'].includes(platform) || !first?.failures || !retry
      || first.problem || first.flaky || retry.problem || retry.failures !== 0 || retry.flaky) return false;
  const failed = first.cases.filter(c => red.includes(c.status));
  if (failed.length !== first.failures || failed.length !== retry.total || retry.ids?.length !== failed.length
      || retry.cases?.length !== failed.length || JSON.stringify(first.tags) !== JSON.stringify(retry.tags)) return false;
  return failed.every(({ id, app }) => {
    const matches = retry.cases.filter(c => c.id === id);
    return id && app && first.cases.filter(c => c.id === id).length === 1
      && retry.ids.includes(id) && matches.length === 1 && matches[0].app === app
      && matches[0].status === 'passed' && !proofProblem(matches[0]);
  });
}

export function summarize(plan, records, suites = {}) {
  const targets = plan.targets.map(({ platform, shard }) => {
    const matching = records.filter(r => r.platform === platform && r.shard === shard);
    const record = matching[0];
    const problem = !record ? 'missing' : matching.length > 1 ? 'duplicate'
      : record.sha !== plan.sha ? 'wrong commit' : undefined;
    const first = problem ? undefined : record.first;
    const retry = problem ? undefined : record.retry;
    const results = {};
    for (const id of plan.ids.filter(id => belongs(id, shard))) {
      const start = outcome(first, id);
      const next = retry?.cases?.some(item => item.id === id) ? outcome(retry, id) : 'missing';
      // A retry can reveal more failures. It cannot supply a missing first attempt.
      results[id] = problem ?? (next === 'failed' ? 'failed'
        : start === 'failed' && ['passed', 'flaky'].includes(next) ? 'flaky'
        : start === 'passed' && retry && !['missing', 'passed'].includes(next) ? next : start);
    }
    return { platform, shard, problem, first, retry, results };
  });
  const coverage = {};
  for (const platform of new Set(targets.map(t => t.platform))) {
    const shards = targets.filter(t => t.platform === platform);
    const reached = new Set(shards.flatMap(t => t.first?.reached ?? []));
    coverage[platform] = Object.fromEntries(Object.entries({ logic, view }).map(([key, members]) => [key, {
      reached: members.filter(id => reached.has(id)), unverified: members.filter(id => !reached.has(id)),
    }]));
  }
  return { plan, coverage, publicGaps, suites: Object.fromEntries(plan.suites.map(key => [key, suites[key] || 'missing'])), targets };
}

export function markdown({ plan, suites, targets, coverage }) {
  const lines = ['## Showcase quality', '',
    plan.installedHost ? 'Local checkout ' + plan.sha + ' with installed APK SHA-256 ' + plan.installedHost.apkSha256 :
    'Tested commit ' + plan.sha + '. The table shows the current selection. Earlier failures are listed separately.', ''];
  if (!targets.length && !Object.keys(suites).length) return lines.concat('No relevant changes.').join('\n');
  lines.push('Selected groups: ' + Object.keys(plan.reasons).join(', '), '',
    '| Package or page command | Outcome |', '| --- | --- |');
  for (const [key, value] of Object.entries(suites)) lines.push('| ' + key + ' | ' + value + ' |');
  lines.push('', '| First run | Passed | Other results | Retry |', '| --- | ---: | --- | --- |');
  for (const { platform, shard, first, retry, problem, results } of targets) {
    const entries = Object.entries(results);
    const gaps = entries.filter(([, status]) => status !== 'passed');
    const issues = [problem, first?.problem, first?.failures && first.failures + ' failures across suite',
      ...gaps.map(([id, status]) => id + ' ' + status)].filter(Boolean);
    const rerun = retry ? retry.problem || retry.failures + ' failures' : '—';
    lines.push('| ' + platform + ' ' + shard + ' | ' + (entries.length - gaps.length) + '/' + entries.length
      + ' | ' + (issues.join(', ') || '—') + ' | ' + rerun + ' |');
  }
  lines.push('', 'First-run reach in this selection. Logic requires a declared member read in an eval. View counts designated interactions against the entire element inventory. Structural elements have wire tests only in this metric. These counts do not measure assertion completeness.');
  for (const [platform, { logic: lx, view: ui }] of Object.entries(coverage ?? {})) {
    lines.push('', platform + ' Logic ' + lx.reached.length + '/' + logic.length + ', View ' + ui.reached.length + '/' + view.length);
  }
  lines.push('', 'Known remaining behavior checks, independent of this selection', '');
  for (const [name, gap] of Object.entries(publicGaps)) {
    lines.push('- ' + name + ' (' + (gap.coverage ?? 'no named assertion') + ', ' + gap.pendingOn.join(', ') + ') — ' + gap.reason);
  }
  lines.push('', 'The JSON artifact includes selection reasons, local commands, durations and skip reasons.');
  return lines.join('\n');
}
