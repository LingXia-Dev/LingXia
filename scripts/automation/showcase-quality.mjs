// Run at repository root. No dependency installation is needed for reporting.
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { galleryActions } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { buildMatrix, writeMatrix } from './showcase-matrix.mjs';
import { nodeCases } from './node-evidence.mjs';
import { ciPlan } from './showcase-ci.mjs';
import { reuseAttempts } from './showcase-quality-history.mjs';
import { assess } from './showcase-gate.mjs';
import { parseArgs } from 'node:util';
import { changedFiles, head, makePlan } from './showcase-plan.mjs';
import { collect, markdown, summarize } from './showcase-results.mjs';

const { positionals: [command], values } = parseArgs({
  allowPositionals: true,
  options: {
    base: { type: 'string' },
    full: { type: 'boolean' },
    windows: { type: 'string', default: '1' },
    platform: { type: 'string' },
    shard: { type: 'string', default: '' },
    reports: { type: 'string', default: 'examples/lingxia-showcase/conformance/test-results/pilot' },
    dir: { type: 'string', default: 'examples/lingxia-showcase/conformance/test-results/observations' },
    plan: { type: 'string' },
    suite: { type: 'string', multiple: true },
    json: { type: 'string' },
    matrix: { type: 'string' },
    'require-node': { type: 'boolean' },
    gate: { type: 'boolean' },
    history: { type: 'string' },
  },
});

const { dir, platform, shard } = values;
const read = file => JSON.parse(readFileSync(file, 'utf8'));

if (command === 'plan') {
  const sha = head();
  const plan = values.full
    ? ciPlan(sha, undefined, { MACOS: 'true', WINDOWS: 'true', NPM: 'true', SHARDS: values.windows })
    : makePlan(sha, changedFiles(values.base, sha), Number(values.windows));
  console.log(JSON.stringify(plan));
} else if (command === 'collect') {
  if (shard && !/^[1-9]\d*\/[1-9]\d*$/.test(shard)) throw new Error('Expected shard INDEX/COUNT');
  const record = collect(values.reports, head(), platform, shard);
  mkdirSync(dir, { recursive: true });
  const file = join(dir, platform + '-' + (shard.split('/')[0] || '1') + '.json');
  writeFileSync(file, JSON.stringify(record, null, 2));
} else if (command === 'summary') {
  const plan = read(values.plan);
  const files = new Map();
  const records = [];
  for (const file of existsSync(dir) ? readdirSync(dir) : []) {
    if (/^(macos|windows|android)-\d+\.json$/.test(file)) {
      records.push(read(join(dir, file)));
      files.set(file, true);
    } else if (file === 'node-evidence.json' || file === 'gallery-evidence.json') {
      // Keep the slot occupied even if the current receipt is corrupt.
      try { files.set(file, read(join(dir, file))); }
      catch { files.set(file, null); }
    }
  }
  const suites = {};
  for (const pair of values.suite ?? []) {
    const [suite, status] = pair.split('=');
    if (['success', 'failure', 'cancelled', 'skipped'].includes(status)) suites[suite] = status;
  }
  const previous = values.history && existsSync(values.history)
    ? readdirSync(values.history, { recursive: true }).filter(file => file.endsWith('showcase-quality.json'))
      .flatMap(file => {
        try {
          const saved = read(join(values.history, file));
          if (saved?.plan?.sha !== plan.sha) return [];
          if (saved.suites && Array.isArray(saved.targets) && saved.targets.every(t => t?.results)) {
            return [{ ...saved, source: file }];
          }
        } catch { /* Older artifacts may be truncated or use an incompatible schema. */ }
        console.warn('Ignoring unusable history file ' + file);
        return [];
      }) : [];
  const runId = process.env.GITHUB_RUN_ID;
  const jobs = values.history && runId && join(values.history, runId, 'jobs.json');
  const reused = reuseAttempts(plan, { records, suites, files }, previous,
    jobs && existsSync(jobs) ? read(jobs) : [], runId, Number(process.env.GITHUB_RUN_ATTEMPT));
  const result = summarize(plan, records, suites);
  result.gate = assess(result, previous);
  if (values.history) {
    result.receipts = Object.fromEntries([...files].filter(([name]) => name.endsWith('-evidence.json')));
    result.reused = reused;
  }
  if (values.gate && plan.sha !== head()) throw new Error('Plan belongs to another commit');
  if (values.matrix || values.gate || values['require-node']) {
    const required = (values.gate || values['require-node']) && plan.suites.includes('pages');
    try {
      const receipt = files.get('node-evidence.json');
      const cases = receipt ? nodeCases(receipt, plan.sha) : [];
      if (required && (!cases.length || cases.some(c => c.status !== 'passed'))) {
        result.gate.problems.push('Node evidence missing or incomplete');
      }
      const targets = result.targets.filter(t => !t.problem).map(t => ({ ...t, sha: plan.sha, androidTarget: plan.androidTarget }));
      const record = files.get('gallery-evidence.json');
      const needsGallery = plan.suites.includes('galleryHost');
      if (needsGallery && record) {
        if (record.platform !== 'runner' || record.machine !== 'macos') throw new Error('Wrong Gallery target');
        targets.push(record);
      }
      const matrix = buildMatrix(plan.sha, targets, receipt);
      if (needsGallery) for (const id of Object.keys(galleryActions)) {
        const items = matrix.rows.flatMap(row => row.cells.runner).filter(c => c.id === id);
        if (items.length !== 1 || items[0].status !== 'passed' || items[0].kind !== 'interaction') {
          result.gate.problems.push('Missing Runner interaction ' + id);
        }
      }
      if (values.matrix) writeMatrix(values.matrix, matrix);
      console.log('### Public members with recorded outcomes (including failures)');
      for (const col of matrix.columns) {
        const rows = matrix.rows.filter(row => row.cells[col].length);
        if (!rows.length) continue;
        const logic = rows.filter(row => row.member.startsWith('lx.')).length;
        console.log('- ' + col + ' — Logic ' + logic + ', View ' + (rows.length - logic));
      }
      console.log('');
    } catch (error) {
      result.gate.problems.push('Evidence error — ' + error.message);
    }
    result.gate.passed = !result.gate.problems.length;
  }
  if (values.gate && !result.gate.passed) process.exitCode = 1;
  if (values.json) writeFileSync(values.json, JSON.stringify(result, null, 2));
  console.log(markdown(result));
  for (const [key, attempt] of Object.entries(reused)) console.log('- ' + key + ' reused from attempt ' + attempt);
  for (const item of result.gate.infrastructure) console.log('- Earlier evidence unavailable — ' + item);
  for (const warning of result.gate.warnings) console.log('- Warning — ' + warning);
  for (const problem of result.gate.problems) console.log('- ' + problem);
} else {
  throw new Error('usage: node scripts/automation/showcase-quality.mjs plan|collect|summary');
}
