// A rerun omits the jobs that already passed. Only the Actions job list can
// distinguish such an omission from a rerun that failed to upload evidence.
import { isDeepStrictEqual } from 'node:util';
import { join } from 'node:path';

const owners = {
  'Packages (workspace build)': ['logic', 'view', 'browserPages', 'terminalSettings'],
  Liuli: ['liuli', 'pages', 'charts', 'jinshu', 'galleryTypes'],
  'automation-macos-showcase': ['contractHost', 'galleryHost', 'webHost'],
};

export function reuseAttempts(plan, { records, suites, files }, previous, jobs, runId, attempt) {
  const reused = {};
  if (!runId || !(attempt > 1) || !Array.isArray(jobs)) return reused;

  function prior(name) {
    const runs = jobs.filter(job => String(job.run_id) === runId && job.name === name);
    const latest = Math.max(...runs.map(job => job.run_attempt));
    const matches = runs.filter(job => job.run_attempt === latest);
    if (matches.length !== 1 || latest >= attempt || matches[0].conclusion !== 'success') return;
    // Never walk back past a newer failed, incomplete or differently planned attempt.
    const source = join(runId, 'showcase-quality-' + latest, 'showcase-quality.json');
    const saved = previous.find(run => run.source === source && isDeepStrictEqual(run.plan, plan));
    if (saved) return { saved, latest };
  }

  for (const { platform, shard } of plan.targets) {
    if (!['macos', 'windows'].includes(platform)) continue;
    const file = platform + '-' + (shard.split('/')[0] || '1') + '.json';
    if (files.has(file) || records.some(r => r.platform === platform && r.shard === shard)) continue;
    const earlier = prior('automation-' + platform + '-showcase' + (shard ? ' (' + shard + ')' : ''));
    const matches = earlier?.saved.targets.filter(t => t.platform === platform && t.shard === shard);
    if (matches?.length !== 1 || matches[0].problem || !matches[0].first) continue;
    records.push({ ...matches[0], sha: plan.sha });
    reused[file] = earlier.latest;
  }

  for (const [owner, names] of Object.entries(owners)) {
    const earlier = prior(owner);
    if (!earlier) continue;
    for (const suite of names) {
      if (!plan.suites.includes(suite) || earlier.saved.suites[suite] !== 'success') continue;
      if (!Object.hasOwn(suites, suite)) {
        suites[suite] = 'success';
        reused[suite] = earlier.latest;
      }
      const file = { pages: 'node-evidence.json', galleryHost: 'gallery-evidence.json' }[suite];
      if (file && suites[suite] === 'success' && !files.has(file) && earlier.saved.receipts?.[file]) {
        files.set(file, earlier.saved.receipts[file]);
        reused[file] = earlier.latest;
      }
    }
  }
  return reused;
}
