import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import {
  LX_REQUIRED_RUNTIME_SHAPE_NAMES,
} from '@lingxia/test/runner';
import { requirements, verifiedOwner } from './public-surface.mjs';
import manifest from '../logic-api-coverage.mjs';
import { fullReportProblem } from './full-report.mjs';

const reportPath = process.argv[2] ?? process.env.LXDEV_TEST_REPORT;
if (!reportPath) {
  console.error('usage: node tests/scripts/check-covers.mjs <report.json>');
  console.error('Only a full unfiltered passing run refreshes the covers gate.');
  process.exit(2);
}

const report = JSON.parse(fs.readFileSync(path.resolve(reportPath), 'utf8'));
const problem = fullReportProblem(report);
if (problem) {
  console.error(`refusing to refresh covers from ${problem}`);
  process.exit(2);
}

const passing = report.cases.filter((item) => item.status === 'passed');
const covered = new Set(passing.flatMap((item) => item.covers ?? []));
// A requirement with `targets` is owed only by those platforms, and by each platform it names an
// `owners` entry for; a run on any other platform neither proves nor fails it. A platform's own
// owner must itself pass on that platform; a PEND stub there leaves the API pending.
const platform = report.meta.platform.toLowerCase();

const missingLogic = manifest.apis.flatMap((requirement) => {
  if (requirement.mode !== 'automated') return [];
  const override = requirement.owners?.[platform];
  if (!override && requirement.targets && !requirement.targets.includes(platform)) return [];
  const owner = override ?? requirement.owner;
  if (owner.startsWith('PEND-')) return [];
  const matches = report.cases.filter(c => c.id === owner);
  const item = matches[0];
  return matches.length === 1 && item.status === 'passed' && item.covers?.includes(requirement.api)
    && (!requirements(owner).length || verifiedOwner(item))
    ? [] : [`${requirement.api} (${owner})`];
});
const missingShapes = LX_REQUIRED_RUNTIME_SHAPE_NAMES.filter((name) => !covered.has(name));

if (missingLogic.length > 0 || missingShapes.length > 0) {
  console.error(JSON.stringify({ missingLogic, missingShapes }, null, 2));
  process.exit(1);
}

console.log(`covers gate ok: ${covered.size} tags from ${passing.length} passing specs`);
