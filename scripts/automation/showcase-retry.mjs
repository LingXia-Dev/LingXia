// Keep the first journal and its attachments together, even if the host never
// finished report.json. A missing report still leaves an attempt directory.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [action, output] = process.argv.slice(2);
const current = resolve(output);
const first = current + '-attempt-1';

if (action === 'prepare') {
  // A local run can reuse this checkout. Keep old results out of this pair.
  if (existsSync(current) || existsSync(first)) {
    const previous = mkdtempSync(current + '-previous-');
    if (existsSync(first)) renameSync(first, join(previous, 'attempt-1'));
    if (existsSync(current)) renameSync(current, join(previous, 'final'));
  }
} else if (action === 'archive') {
  if (existsSync(first)) throw new Error(`First attempt already saved in ${first}`);
  if (existsSync(current)) renameSync(current, first);
  else mkdirSync(first, { recursive: true });

  // Only print a --last-failed source when case failures explain the whole exit.
  const path = join(first, 'report.json');
  let run;
  try {
    run = JSON.parse(readFileSync(path, 'utf8'));
  } catch {
    // Retry the original selection in full.
  }
  if (run?.partial === false && !run.run_errors?.length && Array.isArray(run.cases)
      && run.cases.length === run.total
      && run.cases.some(c => ['failed', 'timeout', 'xpass'].includes(c?.status))) {
    console.log(path);
  }
} else {
  throw new Error('usage: node showcase-retry.mjs prepare|archive <output-directory>');
}
