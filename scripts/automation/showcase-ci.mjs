import tablesByMember from '../../examples/lingxia-showcase/conformance/tests/argument-members.json' with { type: 'json' };
import { fullCases, changedFiles, commands, head, makePlan, regressions, requireFull } from './showcase-plan.mjs';
import { pathToFileURL } from 'node:url';

// Only narrow an ordinary PR. The merge queue and full runs keep all previous jobs.
const shared = [
  'contracts/view/', 'packages/lingxia-logic/', 'packages/lingxia-view/src/',
  'packages/lingxia-view/compiler/', 'packages/lingxia-test/', 'crates/lingxia/',
  'crates/lingxia-view/src/', 'tools/lingxia-devtools-cli/',
  'examples/lingxia-showcase/conformance/', 'scripts/automation/', '.github/workflows/ci.yml',
  ...['logic', 'lxapp', 'transfer', 'media', 'device-io', 'automation', 'automation-runtime',
    'service', 'settings', 'messaging', 'network-dev', 'platform'].map(name => 'crates/lingxia-' + name + '/'),
];
const core = [
  'packages/lingxia-view/', 'packages/lingxia-webview/', 'packages/liuli/',
  'crates/lingxia-view/', 'crates/lingxia-view-', 'crates/lingxia-surface/', 'crates/lingxia-shell/',
  'crates/lingxia-webview/', 'crates/lingxia-windows-sdk/', 'lingxia-sdk/apple/',
  'examples/lingxia-showcase/', 'examples/lingxia-showcase-web/',
  'scripts/ci/automation-matrix.sh', 'scripts/ci/test-automation-matrix.sh',
];
const matches = (file, roots) => roots.some(root => file.startsWith(root));

// The changes job runs before npm install. TypeScript checks the generated
// owner map in the conformance job, including duplicate and missing keys.
function argumentCases(file) {
  const root = 'examples/lingxia-showcase/conformance/tests/api/arguments/';
  if (!file.startsWith(root)) return [];
  const name = file.slice(root.length);
  const ids = Object.entries(tablesByMember).filter(([, owner]) => name === owner)
    .map(([api]) => 'ARGS-' + api.slice(3).replaceAll('.', '-').toUpperCase());
  return ids.length ? ids : fullCases.filter(id => id.startsWith('ARGS-'));
}

export function route(paths) {
  if (!paths?.length) return route(['crates/lingxia/unknown-diff']);
  const files = paths.filter(file => matches(file, shared) || matches(file, core));
  const macos = files.some(file => !/windows/.test(file.split('/')[1]) && !file.includes('/windows/'));
  const windows = files.some(file => !/apple|macos/.test(file.split('/')[1])
    && !/\/(?:macos|apple)\//.test(file)
    && !/^examples\/lingxia-showcase\/(?:lxapp\/pages\/todo\/|tests\/todo-)/.test(file));
  // Bound ordinary PRs to one job per affected desktop. Shared changes still
  // exercise native decoding, file handles and the public surface on both.
  const tables = [];
  const other = files.filter(file => {
    // Regression specs select their own checks below. Do not treat those
    // authored case files as unknown runtime changes.
    if (Object.keys(regressions).some(path => file === 'examples/lingxia-showcase/conformance/tests/' + path)) return false;
    const cases = argumentCases(file);
    tables.push(...cases);
    return !cases.length || file.endsWith('/api/arguments/storage.test.ts');
  });
  const ids = other.length ? makePlan('selection', other).ids : [];
  if (files.length) ids.push('UI-NAV-001', ...tables);
  if (files.some(file => matches(file, shared))) {
    ids.push('SHAPE-CATALOGUE', 'SHAPE-RUNTIME', 'ARGS-FS-WRITE', 'FS-HANDLE-002',
      'VIEW-CONTROLS-001', 'VIEW-INPUT-001', 'VIEW-NESTED-001');
  }
  for (const [path, id] of Object.entries(regressions)) {
    if (files.includes('examples/lingxia-showcase/conformance/tests/' + path)) ids.push(id);
  }
  if (files.some(file => file.endsWith('/platform/desktop/browser-page.test.ts'))) {
    for (let n = 1; n <= 22; n++) ids.push('BROWSER-PAGE-' + String(n).padStart(3, '0'));
  }
  if (files.some(file => file.endsWith('/api/file-handle.test.ts'))) {
    ids.push(...fullCases.filter(id => id.startsWith('FS-HANDLE-')));
  }
  if (files.some(file => /^crates\/lingxia-logic\/src\/(fs|file_handle)/.test(file))) ids.push('FS-PICK-MULTIPLE');
  if (files.some(file => file.endsWith('/api/file-handle.test.ts')
    || /^crates\/lingxia-logic\/src\/(fs|file_handle|media|pick)/.test(file))) ids.push('FS-PICK-IMAGES');
  if (files.some(file => /\/(preferences|display_language|appearance)[/.]/.test(file))) ids.push('LOGIC-PREFERENCE-WATCH-001');
  if (files.some(file => file.includes('/pages/todo/') || file.includes('/tests/todo-')
      || file.endsWith('/pages/todo.test.ts') || file.endsWith('/storage.rs'))) ids.push('TODO-RESTART-001');
  if (files.some(file => file.includes('/lingxia-logic/src/authorization'))) ids.push('LOGIC-GUEST-CONTROL');
  if (files.some(file => file.startsWith('crates/lingxia-view/src/interaction/'))) ids.push('VIEW-POINTER-PHASES');
  return { macos, windows, ids: [...new Set(ids)] };
}

export function ciPlan(sha, paths, env) {
  const enabled = ['windows', 'macos'].filter(platform => env[platform.toUpperCase()] === 'true');
  const ids = env.SELECTED?.split(' ').filter(Boolean) ?? [];
  const plan = makePlan(sha, ids.length ? paths : undefined, Number(env.SHARDS));
  plan.targets = plan.targets.filter(target => enabled.includes(target.platform));
  if (ids.length) plan.ids = ids;
  plan.suites = env.NPM === 'true' ? ['logic', 'view', 'pages', 'liuli', 'browserPages', 'terminalSettings', 'charts', 'jinshu', 'galleryTypes'] : [];
  if (enabled.includes('macos')) {
    if (!ids.length || paths?.some(path => /conformance\/tests\/contract\/|lingxia-test\//.test(path))) plan.suites.push('contractHost');
    if (!ids.length || paths?.some(path => /liuli|lingxia-view|contracts\/view/.test(path))) plan.suites.push('galleryHost');
    if (!ids.length || paths?.some(path => /webview|showcase-web|bridge/.test(path))) plan.suites.push('webHost');
  }
  if (!ids.length && enabled.length) {
    requireFull(plan);
    plan.reasons.full = 'Desktop regression with native argument, file, navigation and transfer checks';
  }
  if (!enabled.length) {
    plan.ids = [];
    plan.reasons = {};
  }
  plan.selected = ids;
  plan.local = plan.suites.map(name => commands[name]);
  for (const { platform, shard } of plan.targets) {
    plan.local.push('cd examples/lingxia-showcase/conformance && lxdev test --preset ' + platform
      + " --tag '!perf' --arg showcaseSha=" + sha + ' --arg httpBase="$HTTP_BASE"'
      + ids.map(id => ' --id ' + id).join('') + (shard ? ' --shard ' + shard : '')
      + ' --output-dir test-results/pilot/' + platform);
  }
  return plan;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const sha = head();
  const files = changedFiles(process.env.BASE, sha);
  if (process.argv[2] === 'route') {
    const choice = route(files);
    console.log('windows=' + choice.windows);
    console.log('macos=' + choice.macos);
    console.log('ids=' + choice.ids.join(' '));
  } else {
    console.log(JSON.stringify(ciPlan(sha, files, process.env)));
  }
}
