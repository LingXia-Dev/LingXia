import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import {
  LX_REQUIRED_RUNTIME_SHAPE_NAMES,
} from '@lingxia/test/runner';
import manifest from '../logic-api-coverage.mjs';

const reportPath = process.argv[2] ?? process.env.LXDEV_TEST_REPORT;
if (!reportPath) {
  console.error('usage: node tests/scripts/check-covers.mjs <report.json>');
  console.error('Only a full unfiltered passing run refreshes the covers gate.');
  process.exit(2);
}

const report = JSON.parse(fs.readFileSync(path.resolve(reportPath), 'utf8'));
if (report.partial) {
  console.error('refusing to refresh covers from a partial report');
  process.exit(2);
}
if (report.filtered) {
  console.error('refusing to refresh covers from a filtered selection run');
  process.exit(2);
}

if (!(report.total > 0) || (report.cases ?? []).some(item => ['failed', 'timeout', 'xpass'].includes(item.status))
    || ['failed', 'timeout', 'xpass'].some(status => Number(report[status] ?? 0) > 0)) {
  console.error('refusing to refresh covers from an empty or failing run');
  process.exit(2);
}

const passing = (report.cases ?? []).filter((item) => item.status === 'passed');
const covered = new Set(passing.flatMap((item) => item.covers ?? []));
const passed = new Set(passing.map((item) => item.id));
// A requirement with `targets` is owed only by those platforms, and by each platform it names an
// `owners` entry for; a run on any other platform neither proves nor fails it. A platform's own
// owner must itself pass on that platform; a PEND stub there leaves the API pending.
const platform = String(report.meta?.platform ?? '').toLowerCase();

const missingLogic = manifest.apis.flatMap((requirement) => {
  if (requirement.mode !== 'automated') return [];
  const own = platform ? requirement.owners?.[platform] : undefined;
  if (own?.startsWith('PEND-')) return [];
  if (own) return passed.has(own) && covered.has(requirement.api) ? [] : [`${requirement.api} (${own})`];
  if (requirement.targets && platform && !requirement.targets.includes(platform)) return [];
  return covered.has(requirement.api) ? [] : [requirement.api];
});
const missingShapes = LX_REQUIRED_RUNTIME_SHAPE_NAMES.filter((name) => !covered.has(name));

if (missingLogic.length > 0 || missingShapes.length > 0) {
  console.error(JSON.stringify({ missingLogic, missingShapes }, null, 2));
  process.exit(1);
}

console.log(`covers gate ok: ${covered.size} tags from ${passing.length} passing specs`);
