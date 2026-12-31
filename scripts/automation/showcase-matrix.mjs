import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { logic, view, expectedApp, publicGaps, behavioral, requirements, proofProblem, argumentsById } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import pending from '../../examples/lingxia-showcase/conformance/tests/pending/backlog-stubs.mjs';
import { nodeCases } from './node-evidence.mjs';
import { belongs } from './showcase-results.mjs';
import { head } from './showcase-plan.mjs';

const columns = ['unitMock', 'wire', 'pageMock', 'mountedMock', 'runner', 'macos', 'windows', 'android', 'ios', 'harmony'];
const members = [...logic, ...view];

function evidenceKind(id, member, c, platform) {
  if (argumentsById.has(id)) return 'arguments';
  if (id === 'HOSTAPP-AUTOSTART-001' && member.startsWith('lx.control.autostart.')) {
    if (!['windows', 'macos'].includes(platform)) return 'denial';
    if (member !== 'lx.control.autostart.isEnabled') return 'idempotent';
  }
  if (id === 'LOGIC-GUEST-CONTROL' || (id === 'TRANSFER-UPLOAD-AUTH-001' && member.startsWith('lx.network.'))) return 'denial';
  if (id.startsWith('FS-PICK-') || id === 'AUTO-SYSTEM-ANSWER-001' || id.startsWith('FS-HANDLE-') || c.routed) return 'fixture';
  if (requirements(id).includes(member)) return member.startsWith('view:') ? 'interaction' : 'behavior';
  return 'observed';
}

// Each cell retains every attempt. Never let a later green overwrite a red,
// or turn a file booking, access denial or argument table into a live success.
export function buildMatrix(sha, records = [], receipt) {
  const rows = new Map(members.map(member => [member, {
    member, gap: publicGaps[member],
    pending: pending.filter(p => p.covers.includes(member)).map(p => p.id),
    cells: Object.fromEntries(columns.map(name => [name, []])),
  }]));
  if (receipt) for (const { file, name, layer, members: tags, status } of nodeCases(receipt, sha)) {
    for (const tag of tags) {
      if (!rows.has(tag)) throw new Error('Unknown Node member ' + tag);
      rows.get(tag).cells[layer].push({ id: name, file, kind: layer, status });
    }
  }
  for (const record of records) {
    const { platform, shard, first, retry } = record;
    if (record.sha !== sha || !columns.slice(4).includes(platform)) throw new Error('Wrong matrix revision or platform');
    for (const run of [first, retry].filter(Boolean)) {
      const seen = new Set();
      for (const c of run.cases ?? []) {
        if (!c.id || (!behavioral(c.id) && !argumentsById.has(c.id))) continue;
        const argument = argumentsById.get(c.id);
        const claims = argument ? [argument] : c.claims ?? [];
        if (!claims.length) continue;
        if (seen.has(c.id)) throw new Error('Duplicate case ' + c.id);
        seen.add(c.id);
        for (const member of new Set(claims)) {
          if (!rows.has(member)) continue;
          const kind = evidenceKind(c.id, member, c, platform);
          let status = c.status;
          if (run.problem || !belongs(c.id, shard) || c.app !== expectedApp(c.id)) status = 'invalid';
          else if (status === 'passed') {
            if (run === retry || c.flaky || c.attempts?.length > 1) status = 'retry';
            else if (proofProblem(c)) status = proofProblem(c);
            else if (!(c.assertions > 0)) status = 'no assertion';
            else if (!argument && !c.reached?.includes(member)) status = 'unobserved';
            else if (kind === 'observed') status = 'observed';
          }
          rows.get(member).cells[platform].push({
            id: c.id, app: c.app, kind, status, run: run.runId, shard, reason: c.reason,
            assertions: c.assertions, renderers: c.renderers, pressed: c.pressed, dropped: c.dropped, dispatched: c.dispatched,
            routed: c.routed, real: c.real, apkSha256: run.apkSha256, source: record.source,
            machine: record.machine, readiness: record.readiness === true, androidTarget: record.androidTarget,
          });
        }
      }
    }
  }
  return { version: 1, sha, columns, rows: [...rows.values()] };
}

export function matrixMarkdown(matrix) {
  const lines = ['# Showcase evidence', '', 'Checkout ' + matrix.sha, '',
    'Cells group outcomes by kind and status. A dash means no evidence in these inputs.',
    'Mock columns use simulated services. Wire checks authoring and decoding only.',
    'Arguments, denial and fixture results have narrower scope than successful host behavior.',
    'Idempotent checks rewrite the current login setting. They cannot establish a change of state.',
    'Observed means a member was read during a passing case. It does not prove behavior.',
    'Mobile columns identify the reported target. Only device readiness validates the lab run.',
    'See JSON for case IDs, retries, assertions, renderer and input evidence.', '',
    '| Member | ' + matrix.columns.join(' | ') + ' | Open checks |', '|---|' + '---|'.repeat(matrix.columns.length + 1)];
  for (const row of matrix.rows) {
    const cells = matrix.columns.map(col => {
      const items = row.cells[col];
      return [...new Set(items.map(item => item.kind === col ? item.status : item.kind + ' ' + item.status))].join(', ') || '—';
    });
    const gaps = [row.gap?.reason, ...row.pending].filter(Boolean).join(' ');
    lines.push('| ' + [row.member, ...cells, gaps].join(' | ') + ' |');
  }
  return lines.join('\n') + '\n';
}

export function writeMatrix(path, matrix) {
  writeFileSync(path + '.json', JSON.stringify(matrix, null, 2));
  writeFileSync(path + '.md', matrixMarkdown(matrix));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [out, ...files] = process.argv.slice(2);
  if (!out || !files.length) throw new Error('Expected output prefix and Node receipt or collected reports');
  const sha = head();
  const records = [];
  let receipt;
  for (const file of files) {
    const data = JSON.parse(readFileSync(file));
    if (data.tests) {
      if (receipt) throw new Error('Duplicate Node receipt');
      receipt = data;
    } else if (data.plan && data.targets) {
      if (data.plan.sha !== sha) throw new Error('Stale summary');
      for (const t of data.targets) {
        if (t.problem || !t.first) throw new Error('Incomplete target in ' + file);
        records.push({ ...t, sha, androidTarget: data.plan.androidTarget, source: file });
      }
    } else if (data.first) records.push({ ...data, source: file });
    else throw new Error('Expected collected evidence in ' + file);
  }
  writeMatrix(out, buildMatrix(sha, records, receipt));
}
