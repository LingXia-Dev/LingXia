import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import { makePlan, requireFull } from './showcase-plan.mjs';
import { assess } from './showcase-gate.mjs';
import { summarize } from './showcase-results.mjs';

export function verifySource(result, sha) {
  assert.equal(result.plan.sha, sha);
  assert.equal(result.gate.passed, true);
  const matrix = execFileSync('bash', ['scripts/ci/automation-matrix.sh'], {
    encoding: 'utf8', env: { PATH: process.env.PATH, FULL: 'true' },
  }).match(/^windows_matrix=(.*)$/m);
  const plan = requireFull(makePlan(sha, [], JSON.parse(matrix[1]).include.length));
  plan.suites.push('browserPages', 'terminalSettings', 'charts', 'jinshu', 'galleryTypes', 'galleryHost', 'webHost', 'contractHost');
  const records = result.targets.map(t => ({ ...t, sha }));
  const checked = summarize(plan, records, result.suites);
  const { problems } = assess(checked);
  assert.deepEqual(problems, []);
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  verifySource(JSON.parse(readFileSync(process.argv[2], 'utf8')), process.argv[3]);
}
