// Page-feature coverage gate for the showcase. Every page or app config
// feature it or the conformance lxapp uses (pull to refresh, navigation bar styles, orientation, tab
// bar, …) and every interactive GPU View element kind must be claimed with
// `covers: ['page:…' | 'app:…' | 'view:…']` by a spec that drives it the way
// a user does (a tap, typing or a gesture). Unclaimed ids fail unless
// feature-gaps.json names them with a reason.
//
//   node tests/feature-coverage.mjs                    # from the sources (CI)
//   node tests/feature-coverage.mjs --report R.json
//       # a device run: only passed cases that recorded a user action count
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { interactive, acted } from './scripts/public-surface.mjs';
import { fullReportProblem } from './scripts/full-report.mjs';
// The page finder alone: CI runs this check without an npm install.
import { lxappPages } from '../../../../packages/lingxia-view/compiler/pages.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const examples = join(here, '../../..');
const repo = join(examples, '..');
const lxapps = ['lxapp', 'conformance'].map((dir) => join(examples, 'lingxia-showcase', dir));
const USER_PATH = /\.(click|dblclick|fill|type|press|selectOption|swipe|edgeBack|drag|fling|pullToRefresh|touch|tap)\(|\bturn\(/;

const json = (path) => JSON.parse(readFileSync(path, 'utf8'));

/** Config features one lxapp uses, as covers ids. */
function configFeatures(lxapp) {
  const ids = new Set();
  const app = json(join(lxapp, 'lxapp.json'));
  if (app.tabBar) {
    ids.add('app:tabBar');
    if (app.tabBar.presentation) ids.add(`app:tabBar.presentation=${app.tabBar.presentation}`);
    if (app.tabBar.style) ids.add('app:tabBar.style');
  }
  for (const page of lxappPages(lxapp)) {
    const view = join(lxapp, dirname(page.path), 'index.tsx');
    if (!existsSync(view)) continue;
    // The View's `export const config = { … }` literal, up to its closing brace.
    const c = readFileSync(view, 'utf8').match(/^export const config = \{([\s\S]*?)\n?\}(?: satisfies PageConfig)?;/m)?.[1] ?? '';
    if (/\bpullToRefresh: true\b/.test(c)) ids.add('page:pullToRefresh');
    for (const key of ['navigationBar', 'orientation']) {
      const value = c.match(new RegExp(`\\b${key}: '(\\w+)'`))?.[1];
      if (value) ids.add(`page:${key}=${value}`);
    }
  }
  return ids;
}

function testFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (name === 'node_modules' || name === 'fixtures') return [];
    if (statSync(path).isDirectory()) return testFiles(path);
    return name.endsWith('.test.ts') ? [path] : [];
  });
}

/** Spec files the showcase runs: its own, plus the shared suite minus its skips. */
function specFiles() {
  const own = testFiles(here);
  const source = join(repo, 'packages/lingxia-test/showcase');
  const shared = ['pages'].flatMap((dir) => testFiles(join(source, dir)));
  const { skip } = json(join(here, 'shared-specs.json'));
  return [...own, ...shared.filter((file) => !(relative(source, file).split('\\').join('/') in skip))];
}

/** `covers` ids of the specs in `file` whose bodies drive the UI as a user does. */
function claims(file) {
  const text = readFileSync(file, 'utf8');
  const starts = [...text.matchAll(/^test(\.\w+)?\(/gm)].map((m) => m.index);
  const out = [];
  starts.forEach((start, i) => {
    const body = text.slice(start, starts[i + 1] ?? text.length);
    const covers = body.match(/covers:\s*\[([^\]]*)\]/);
    if (!covers) return;
    const ids = [...covers[1].matchAll(/'([^']+)'|"([^"]+)"/g)].map((m) => m[1] ?? m[2]);
    const options = body.split(/,\s*async\b/, 1)[0];
    const id = options.match(/\bid:\s*['"]([^'"]+)['"]/)?.[1];
    const title = body.match(/^test(?:\.\w+)?\(\s*(['"])(.*?)\1\s*,/)?.[2]?.replaceAll("\\'", "'");
    out.push({ ids, userPath: USER_PATH.test(body), id, title });
  });
  return out;
}

function inventory() {
  const ids = new Set(lxapps.flatMap((lxapp) => [...configFeatures(lxapp)]));
  for (const id of interactive) ids.add(id);
  return ids;
}

function covered(report) {
  const ids = new Set();
  const sources = specFiles().flatMap(claims).filter(claim => claim.userPath);
  if (report) {
    const run = json(report);
    const problem = fullReportProblem(run);
    if (problem) {
      console.error(`refusing to refresh features from ${problem}`);
      process.exit(2);
    }
    // Use the source inventory: a page dropped from the installed app would also
    // disappear from the dynamically registered PAGE-CONTENT tests.
    for (const { name } of lxappPages(lxapps[0])) {
      if (name === 'nav-lab') continue; // Navigation log fixture.
      const id = 'PAGE-CONTENT-' + name;
      const matches = run.cases.filter(c => c.id === id);
      const c = matches[0];
      for (const look of ['light', 'dark']) {
        if (matches.length === 1 && c.app_id === 'lingxia-showcase' && c.status === 'passed'
            && c.assertions?.some(a => a.matcher === 'toShowContent' && a.passed === true
              && a.message?.startsWith(name + ', ' + look + ':'))) continue;
        console.error('MISSING WINDOW CONTENT ' + id + ' ' + look);
        failed = true;
      }
    }
    for (const c of run.cases) {
      if (c.status !== 'passed' || !acted(c)) continue;
      const claim = sources.find(s => s.id ? s.id === c.id : s.title && s.title === c.title);
      for (const id of claim?.ids ?? []) if (c.covers?.includes(id)) ids.add(id);
    }
    return ids;
  }
  for (const claim of sources) for (const id of claim.ids) ids.add(id);
  return ids;
}

const args = process.argv.slice(2);
const flag = (name) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : undefined; };
const report = flag('--report');
if (args.includes('--report') && !report) {
  console.error('--report requires a report.json path');
  process.exit(2);
}
const gaps = json(join(here, 'feature-gaps.json')).gaps;
let failed = false;
const need = inventory();
const have = covered(report);
if (report && ['macos', 'windows'].includes(json(report).meta.platform)) need.delete('page:orientation=landscape');
const missing = [...need].filter((id) => !have.has(id)).sort();
const excused = missing.filter((id) => gaps[id]);
const open = missing.filter((id) => !gaps[id]);
for (const [id, reason] of Object.entries(gaps)) {
  if (!reason?.trim()) { console.error(`gap ${id} has no reason`); failed = true; }
  if (have.has(id)) { console.error(`gap ${id} is covered now; remove it from feature-gaps.json`); failed = true; }
}
console.log(`${need.size - missing.length}/${need.size} features driven by a spec${report ? ' that passed' : ''}; ${excused.length} known gaps`);
for (const id of excused) console.log(`  gap ${id}: ${gaps[id]}`);
for (const id of open) console.error(`  UNCOVERED ${id}`);
if (open.length > 0) failed = true;
process.exit(failed ? 1 : 0);
