// Annotates the workflow run with what a showcase run's report says and its outcome would hide:
// the reasons of a red try about to be repeated, and gaps no test failed for.
// Usage: node warn-showcase-run.mjs <title> <report.json> [--retry]
import { readFileSync } from 'node:fs';

const [title, path, retry] = process.argv.slice(2);
const SHOWN = 10;

function warn(head, lines) {
  const more = lines.length > SHOWN ? [`and ${lines.length - SHOWN} more`] : [];
  const escape = (text) => text.replace(/%/g, '%25').replace(/\r/g, '%0D').replace(/\n/g, '%0A');
  const property = (text) => escape(text).replace(/:/g, '%3A').replace(/,/g, '%2C');
  console.log(`::warning title=${property(`${title}: ${head}`)}::${escape([...lines.slice(0, SHOWN), ...more].join('\n'))}`);
}

let report;
try {
  report = JSON.parse(readFileSync(path, 'utf8'));
} catch {}

if (retry === '--retry') {
  const red = [];
  if (!report) red.push('the run ended without a readable report');
  if (report?.partial) red.push('the run was cut off');
  for (const { after, event } of report?.page_health?.outside ?? []) {
    red.push(`${after ? `between tests, after "${after}"` : 'before the first test'}: ${event.message}`);
  }
  for (const { full_name, status, error } of report?.cases ?? []) {
    if (['failed', 'timeout', 'xpass'].includes(status)) red.push(`${full_name}: ${error?.message ?? status}`);
  }
  if (red.length === 0) red.push('no case failed, the run itself did');
  warn('red at first, retrying', red);
}

const late = (report?.page_health?.late ?? []).map(({ test, event }) =>
  `${test}: ${event.page ?? 'a page'}: ${event.message}`);
if (late.length > 0) warn('frames that came after their test had ended', late);
