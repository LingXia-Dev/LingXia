import { recoveredFailures } from './showcase-results.mjs';

// Other runs give context only. Evaluate the evidence selected for this run.
export function assess(result, history = []) {
  const { plan, suites, targets } = result;
  const problems = [];
  const warnings = [];
  const earlier = history.filter(run => run.plan?.sha === plan.sha);
  for (const suite of plan.suites) {
    if (suites[suite] !== 'success') problems.push(suite + ' ' + (suites[suite] ?? 'missing'));
    if (earlier.some(run => run.suites[suite] === 'failure')) warnings.push(suite + ' previously failed');
  }
  const infrastructure = earlier.flatMap(run => run.targets
    .filter(t => t.problem || ['no report', 'unreadable report'].includes(t.first?.problem))
    .map(t => [run.source, t.platform, t.shard, t.problem || t.first.problem].filter(Boolean).join(' ')));
  for (const { platform, shard } of plan.targets) {
    const name = [platform, shard].filter(Boolean).join(' ');
    const target = targets.find(t => t.platform === platform && t.shard === shard);
    if (!target?.first || target.problem) {
      problems.push(name + ' ' + (target?.problem ?? 'missing'));
      continue;
    }
    const { first, retry, results } = target;
    if (plan.installedHost && (!plan.installedHost.apkSha256 || first.apkSha256 !== plan.installedHost.apkSha256)) {
      problems.push(name + ' installed APK differs');
    }
    for (const prior of earlier) {
      const failed = prior.targets.some(t => t.platform === platform && (
        [t.first, t.retry].some(run => run && (run.failures || run.flaky || run.problem === 'interrupted or run error'))
        || (t.retry && !t.first?.problem)
      ));
      if (failed) warnings.push(name + ' earlier suite failure in ' + prior.source);
    }
    const recovered = recoveredFailures(target);
    if (recovered) warnings.push(name + ' passed on retry after ' + first.failures + ' first-run failures');
    for (const run of [first, retry].filter(Boolean)) {
      if (run.problem) problems.push(name + ' ' + run.problem);
      if (!recovered && (run.failures || run.flaky)) problems.push(name + ' includes a failed or flaky case');
    }
    if (retry && !first.failures && !first.problem) problems.push(name + ' first command failed outside the cases');
    if (plan.tags && !first.problem && JSON.stringify(first.tags ?? []) !== JSON.stringify(plan.tags)) {
      problems.push(name + ' tag selection differs');
    }
    if (plan.selected && !first.problem) {
      const actual = [...first.ids].sort();
      if (JSON.stringify(actual) !== JSON.stringify([...plan.selected].sort())) problems.push(name + ' selection differs');
    }
    for (const [id, status] of Object.entries(results)) {
      if (status !== 'passed' && !(recovered && status === 'flaky')) problems.push(name + ' ' + id + ' ' + status);
      const failed = earlier.filter(run => run.targets.some(t => t.platform === platform
        && ['failed', 'flaky'].includes(t.results[id])));
      if (failed.length) warnings.push(name + ' ' + id + ' previously failed in ' + failed.map(r => r.source).join(', '));
    }
  }
  return { passed: !problems.length, problems, warnings, infrastructure, history: earlier.map(run => run.source) };
}
