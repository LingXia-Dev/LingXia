// The plan is an independent expectation. Never derive its denominator from
// the cases a runner found, or from which machines happened to start.
import { execFileSync } from 'node:child_process';
import members from '../../examples/lingxia-showcase/conformance/tests/argument-members.json' with { type: 'json' };

// Portable desktop regressions that must run when their implementation or
// fixture changes. Keep mobile-only IDs in the local device plan.
export const regressions = {
  'todo-restart.test.ts': 'TODO-RESTART-001',
  'webview.test.ts': 'VIEW-WEBVIEW-001',
  'api/guest.test.ts': 'LOGIC-GUEST-CONTROL',
  'api/preference-watch.test.ts': 'LOGIC-PREFERENCE-WATCH-001',
  'api/file-handle.test.ts': 'FS-PICK-MULTIPLE',
  'pointer.test.ts': 'VIEW-POINTER-PHASES',
  'platform/desktop/window-bounds.test.ts': 'DESKTOP-WINDOW-BOUNDS',
  'platform/desktop/browser-page.test.ts': 'BROWSER-PREFERENCE-001',
};

// These targets require the full host setup. Argument tables exercise native
// decoding and host error codes that the package's JS mocks do not implement.
export const fullCases = [
  ...Object.keys(members).map(name => 'ARGS-' + name.slice(3).replaceAll('.', '-').toUpperCase()),
  'CANVAS-LIVE-001', 'SHAPE-CATALOGUE', 'SHAPE-RUNTIME', 'ENV-001', 'LOGIC-009', 'LOGIC-CLIPBOARD-001',
  'NAV-ISPAGE-001', 'NAV-RELAUNCH-001', 'HOSTAPP-CONTRAST-001', 'MEDIA-INFO-001',
  ...Object.values(regressions),
  'FS-PICK-IMAGES', 'FS-HANDLE-001', 'FS-HANDLE-002', 'FS-HANDLE-003', 'FS-HANDLE-004', 'FS-HANDLE-005', 'FS-HANDLE-006',
  'AUT-NET-001', 'AUT-NET-002', 'AUT-NET-003', 'AUT-NET-004', 'AUT-NET-006', 'AUT-NET-007',
  'AUT-NET-008', 'AUT-NET-009', 'TRANSFER-PROGRESS-001', 'TRANSFER-RETURN-001', 'TRANSFER-CANCEL-001',
  'TRANSFER-UPLOAD-001', 'TRANSFER-UPLOAD-002', 'TRANSFER-UPLOAD-PROGRESS-001', 'TRANSFER-UPLOAD-HELPERS-001',
  'TRANSFER-UPLOAD-RAW-001', 'TRANSFER-UPLOAD-RAW-002', 'TRANSFER-UPLOAD-RAW-003', 'TRANSFER-UPLOAD-RAW-004',
  'TRANSFER-UPLOAD-AUTH-001', 'TRANSFER-UPLOAD-CANCEL-001', 'UI-NAV-001',
];

export function requireFull(plan) {
  plan.ids = [...new Set([...plan.ids, ...fullCases])];
  plan.selected = [];
  return plan;
}

export const groups = {
  todo: {
    suites: ['logic', 'view', 'pages'],
    ids: ['TODO-001', 'TODO-002'],
  },
  storage: {
    suites: ['logic'],
    ids: ['LOGIC-003', 'LOGIC-007', 'LOGIC-STORAGE-ATOMIC', 'ARGS-STORAGE-GET', 'ARGS-STORAGE-SET',
      'ARGS-STORAGE-HAS', 'ARGS-STORAGE-DELETE', 'ARGS-STORAGE-LIST'],
  },
  runtime: {
    suites: ['logic'],
    ids: ['LOGIC-001', 'LOGIC-002', 'LOGIC-004', 'LOGIC-005', 'LOGIC-006', 'LOGIC-008', 'LOGIC-THEME-PREVIEW-001', 'LOGIC-THEME-PREFERENCE-001',
      'LOGIC-FS-BINARY', 'LOGIC-LIVE-001', 'AUT-NET-005', 'AUT-NET-010', 'NAV-001', 'NAV-LOGIC-001', 'NAV-REUSE-001', 'NAV-REUSE-002',
      'TRANSFER-DOWNLOAD-001', 'TRANSFER-STATUS-001', 'TRANSFER-ABORT-001'],
  },
  input: {
    suites: ['view', 'liuli'],
    ids: ['VIEW-INPUT-001', 'VIEW-FORM-001', 'VIEW-FOCUS-001', 'VIEW-DISMISS-001',
      'VIEW-SELECT-001', 'VIEW-LIST-001', 'VIEW-CHECKBOX-001', 'VIEW-NESTED-001', 'VIEW-DIALOG-001', 'VIEW-SCROLL-EDGES-001'],
  },
  slider: {
    suites: ['view', 'liuli'],
    ids: ['VIEW-CONTROLS-001', 'VIEW-SLIDER-PRESS-001', 'VIEW-SLIDER-RANGE-001'],
  },
};

export const timedCases = [
  'PERF-LIST-001', 'PERF-LIST-002', 'PERF-DATA-001', 'PERF-STATE-001',
  'PERF-ANIM-001', 'PERF-FILL-001', 'PERF-TEXT-001', 'PERF-IMAGE-001',
  'PERF-TOUCH-001', 'PERF-NAV-001', 'PERF-BRIDGE-002',
];

export const commands = {
  browserPages: 'cd examples/lingxia-showcase/browser && lingxia check && npm test',
  terminalSettings: 'cd examples/lingxia-showcase/terminal-settings && npm run check:themes && npm test',
  charts: 'npm --prefix packages test --workspace @liulidesign/charts',
  jinshu: 'npm --prefix packages test --workspace @liulidesign/jinshu',
  galleryTypes: 'npm --prefix packages run typecheck --workspace @liulidesign/gallery',
  contractHost: 'bash scripts/automation/run-showcase-project.sh contract macos',
  galleryHost: 'bash scripts/automation/run-showcase-project.sh gallery macos',
  webHost: 'bash scripts/automation/run-showcase-project.sh web macos',
  logic: 'npm --prefix packages test --workspace @lingxia/logic',
  view: 'npm --prefix packages test --workspace @lingxia/view',
  liuli: 'npm --prefix packages test --workspace @liulidesign/core',
  pages: 'node scripts/automation/node-evidence.mjs examples/lingxia-showcase/conformance/test-results/observations/node-evidence.json',
};

const all = Object.keys(groups);
const showcase = 'examples/lingxia-showcase/';
const specs = showcase + 'conformance/tests/';
const routes = [
  [['todo'], [
    showcase + 'lxapp/pages/todo/', showcase + 'tests/todo-', specs + 'todo-restart.test.ts',
    'packages/lingxia-test/showcase/pages/todo.test.ts',
  ]],
  [['todo', 'storage'], [
    'crates/lingxia-logic/src/storage.rs', 'crates/lingxia-logic/src/fs/storage.rs',
    'packages/lingxia-logic/tests/storage-typing.ts',
    specs + 'api/arguments/storage.test.ts', specs + 'api/runtime.test.ts',
  ]],
  [['slider'], [
    'packages/liuli/core/src/Slider/', 'packages/lingxia-view/tests/slider.test.mjs',
    'crates/lingxia-view/src/interaction/slider.rs', 'crates/lingxia-view/src/scene/slider.rs',
    'crates/lingxia-view/tests/sliders.rs', specs + 'controls.test.ts', specs + 'view-range-slider.test.ts',
  ]],
  [['todo', 'input', 'slider'], [
    'crates/lingxia-view/', 'packages/lingxia-view/', 'contracts/view/', 'packages/liuli/core/',
    showcase + 'lxapp/components/', showcase + 'lxapp/pages/view',
  ]],
  [[], ['docs/draft/', 'docs/internal/']],
];

export function makePlan(sha, paths, windows = 1) {
  if (!Number.isInteger(windows) || windows < 1 || windows > 64) throw new Error('Invalid Windows shard count');
  const reasons = {};
  for (const file of paths?.length ? paths : ['unknown or empty diff']) {
    const match = routes.find(([, paths]) => paths.some(path => file.startsWith(path)));
    for (const group of match?.[0] ?? all) {
      reasons[group] ??= match ? file : 'all core groups (unmapped) ' + file;
    }
  }
  const selected = all.filter(group => reasons[group]);
  const suites = [...new Set(selected.flatMap(group => groups[group].suites))];
  const ids = selected.flatMap(group => groups[group].ids);
  const targets = ids.length ? [
    { platform: 'macos', shard: '' },
    ...Array.from({ length: windows }, (_, i) => ({
      platform: 'windows', shard: windows === 1 ? '' : (i + 1) + '/' + windows,
    })),
  ] : [];
  const local = suites.map(suite => commands[suite]);
  if (ids.length) {
    for (const platform of ['macos', 'windows']) {
      local.push('cd examples/lingxia-showcase/conformance && lxdev test --preset ' + platform
        + (selected.includes('runtime') ? ' --arg httpBase="$HTTP_BASE"' : '')
        + ' --arg showcaseSha=' + sha + ids.map(id => ' --id ' + id).join('')
        + ' --output-dir test-results/pilot/' + platform);
    }
  }
  return { sha, reasons, suites, ids, targets, local };
}

export function head() {
  return execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
}

export function changedFiles(base, sha) {
  if (!base) return;
  try {
    const commit = execFileSync('git', ['rev-parse', '--verify', '--end-of-options', base + '^{commit}'],
      { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
    // A rename out of a watched directory must include the deleted path.
    return execFileSync('git', ['diff', '--name-only', '-z', '--no-renames', commit, sha, '--'],
      { encoding: 'utf8' }).split('\0').filter(Boolean);
  } catch {
    console.error('Cannot compare the requested base. Planning all core groups.');
  }
}
