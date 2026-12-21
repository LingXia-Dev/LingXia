#!/usr/bin/env node
// QuickJS with its JIT against QuickJS without it, on real LingXia pages, in one command:
//
//   node scripts/bench/quickjs-jit.mjs                      # View + Logic on this machine
//   node scripts/bench/quickjs-jit.mjs --target android     # the same on the attached phone
//
// View: builds the `frame_bench` example of lingxia-view twice (the interpreter, as shipped,
// and `--features quickjs-jit`), then runs both over the same pages in turn, `--reps` times,
// and compares medians per page. Logic: runs Rong's `logic_bundles` harness (interp, jit,
// jit-deferred in one process) on the lxapps' logic.js with this checkout's host scripts.
// Pages and logic.js come from the lxapps' dist; ones that are missing are built first.
// Android builds are cross-compiled here and run over adb; nothing is installed. A phone on
// another machine works through its adb server: `ssh -R 5038:localhost:5037 <this machine>`
// from there, then ADB_SERVER_SOCKET=tcp:localhost:5038 here.
//
// Options:
//   --target host|android  where the pages run (default host)
//   --device <serial>      adb device, when more than one is attached
//   --only view|logic      run one half (default both)
//   --reps <n>             runs of each build (default 5 on the host, 3 on a phone)
//   --frames <n>           frames per page (default 600 on the host, 300 on a phone)
//   --pages <app:page,...> pages to run (default the 15 below); apps: gallery, showcase
//   --build-pages          rebuild the lxapps even when their dist is there
//   --cli <path>           lingxia CLI that builds them (default $LINGXIA_CLI, else `lingxia`)
//   --rong <dir>           Rong checkout, for Logic (default $RONG_DIR, ../Rong, ../rong)
//   --rong-sys             build View against <rong>/quickjs/sys, not the locked rong_quickjs_sys
//   --jobs <n>             cargo -j
//   --keep                 leave the files on the phone
//   --clean                delete target/bench and the phone's copy, then stop
//
// Results print as tables and are saved, with every raw line, to target/bench/.
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { cpus, homedir, platform } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const win = platform() === 'win32';
const exe = win ? '.exe' : '';
const benchDir = join(root, 'target', 'bench');
const remote = '/data/local/tmp/lingxia-bench';
const triple = 'aarch64-linux-android';

const APPS = { gallery: 'packages/liuli/gallery', showcase: 'examples/lingxia-showcase/lxapp' };
const PAGES = [
  ...['view-controls', 'view-drawing', 'view-text', 'view-overlays'].map((p) => `showcase:${p}`),
  ...['table', 'jinshu-editor', 'jinshu-view', 'combobox', 'date-range-input', 'line-chart', 'calendar',
    'menu', 'dialog', 'search-field', 'home'].map((p) => `gallery:${p}`),
];
const LOGIC_HOST = ['Page.js', 'App.js'].map((f) => `crates/lingxia-lxapp/src/appservice/scripts/${f}`);
const MODES = ['interp', 'jit'];

// ---- options

const usage = (problem) => {
  if (problem) console.error(`${problem}\n`);
  const text = readFileSync(fileURLToPath(import.meta.url), 'utf8');
  console.error(text.split('\n').slice(1).filter((l) => l.startsWith('//')).map((l) => l.slice(3)).join('\n'));
  process.exit(2);
};
const opt = { target: 'host', only: null, pages: PAGES, cli: process.env.LINGXIA_CLI || 'lingxia' };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  const value = () => (i + 1 < argv.length ? argv[++i] : usage(`${a} needs a value`));
  if (a === '--target') opt.target = value();
  else if (a === '--device') opt.device = value();
  else if (a === '--only') opt.only = value();
  else if (a === '--reps') opt.reps = Number(value());
  else if (a === '--frames') opt.frames = Number(value());
  else if (a === '--pages') opt.pages = value().split(',').filter(Boolean);
  else if (a === '--build-pages') opt.buildPages = true;
  else if (a === '--cli') opt.cli = value();
  else if (a === '--rong') opt.rong = value();
  else if (a === '--rong-sys') opt.rongSys = true;
  else if (a === '--jobs') opt.jobs = value();
  else if (a === '--keep') opt.keep = true;
  else if (a === '--clean') opt.clean = true;
  else if (a === '-h' || a === '--help') usage();
  else usage(`unknown option ${a}`);
}
const android = opt.target === 'android';
if (!['host', 'android'].includes(opt.target)) usage('--target is host or android');
if (opt.only && !['view', 'logic'].includes(opt.only)) usage('--only is view or logic');
opt.reps ??= android ? 3 : 5;
opt.frames ??= android ? 300 : 600;
if (!(opt.reps > 0) || !(opt.frames >= 12)) usage('--reps must be at least 1 and --frames at least 12');
for (const p of opt.pages) if (!APPS[p.split(':')[0]] || !p.includes(':')) usage(`page ${p} is not app:page`);

// ---- helpers

const fail = (message) => {
  console.error(`\nerror: ${message}`);
  process.exit(1);
};
const step = (message) => console.error(`\n== ${message}`);
const slash = (p) => p.replaceAll('\\', '/');

function run(cmd, args, { cwd = root, env, capture = false, allowFail = false } = {}) {
  const r = spawnSync(cmd, args, {
    cwd, env: env ? { ...process.env, ...env } : process.env, encoding: 'utf8', maxBuffer: 1 << 28,
    stdio: capture ? ['ignore', 'pipe', 'pipe'] : 'inherit',
  });
  if (r.error?.code === 'ENOENT') fail(`\`${cmd}\` was not found`);
  const out = `${r.stdout ?? ''}${r.stderr ?? ''}`;
  if ((r.error || r.status !== 0) && !allowFail) {
    if (capture) console.error(out.split('\n').slice(-30).join('\n'));
    fail(`${cmd} ${args.join(' ')} failed (${r.error ?? `exit ${r.status}`})`);
  }
  return { ok: !r.error && r.status === 0, out, stdout: r.stdout ?? '' };
}

// cargo with JSON messages on stdout (diagnostics still render on stderr); returns the
// executable of the artifact `pick` selects.
function cargoBuild(args, { cwd = root, env, pick }) {
  const jobs = opt.jobs ? ['-j', opt.jobs] : [];
  const r = spawnSync('cargo', [...args, ...jobs, '--message-format=json-render-diagnostics'], {
    cwd, env: { ...process.env, ...env }, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'],
  });
  if (r.error || r.status !== 0) fail(`cargo ${args.join(' ')} failed`);
  const exes = r.stdout.split('\n').filter((l) => l.startsWith('{')).map((l) => JSON.parse(l))
    .filter((m) => m.reason === 'compiler-artifact' && m.executable && pick(m));
  if (!exes.length) fail(`cargo ${args.join(' ')} built no executable`);
  return exes.at(-1).executable;
}

function ensureRustTarget(cwd) {
  const installed = run('rustup', ['target', 'list', '--installed'], { cwd, capture: true }).stdout;
  if (!installed.split(/\r?\n/).includes(triple)) run('rustup', ['target', 'add', triple], { cwd });
}

const sdkDir = () => process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT ||
  (win ? join(process.env.LOCALAPPDATA ?? '', 'Android', 'Sdk')
    : platform() === 'darwin' ? join(homedir(), 'Library', 'Android', 'sdk') : join(homedir(), 'Android', 'Sdk'));

// The NDK clang as linker and C compiler, and bindgen pointed at the NDK's sysroot and clang
// headers: without them bindgen on a Windows host cannot find `stdbool.h`.
function androidEnv() {
  let ndk = process.env.ANDROID_NDK_ROOT || process.env.ANDROID_NDK_HOME;
  if (!ndk) {
    const dir = join(sdkDir(), 'ndk');
    const versions = existsSync(dir) ? readdirSync(dir).filter((v) => /^\d/.test(v)) : [];
    versions.sort((a, b) => b.localeCompare(a, undefined, { numeric: true }));
    if (!versions.length) fail(`no NDK: set ANDROID_NDK_ROOT, or install one under ${dir}`);
    ndk = join(dir, versions[0]);
  }
  const tag = { win32: 'windows-x86_64', darwin: 'darwin-x86_64', linux: 'linux-x86_64' }[platform()];
  const tc = join(ndk, 'toolchains', 'llvm', 'prebuilt', tag);
  if (!existsSync(tc)) fail(`the NDK at ${ndk} has no ${tag} toolchain`);
  const clangDir = join(tc, 'lib', 'clang');
  const clangVersion = readdirSync(clangDir).sort((a, b) => b.localeCompare(a, undefined, { numeric: true }))[0];
  const clang = (cxx) => join(tc, 'bin', `${triple}28-clang${cxx ? '++' : ''}${win ? '.cmd' : ''}`);
  const bindgen = `--sysroot=${slash(join(tc, 'sysroot'))} -isystem ${slash(join(clangDir, clangVersion, 'include'))}`;
  return {
    ANDROID_NDK_ROOT: ndk,
    ANDROID_NDK_HOME: ndk,
    CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER: clang(false),
    CC_aarch64_linux_android: clang(false),
    CXX_aarch64_linux_android: clang(true),
    AR_aarch64_linux_android: join(tc, 'bin', `llvm-ar${exe}`),
    [`BINDGEN_EXTRA_CLANG_ARGS_${triple}`]: bindgen,
    BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android: bindgen,
  };
}

// ---- the phone

let adbPath;
let serial;
function adb(args, options) {
  return run(adbPath, serial ? ['-s', serial, ...args] : args, options);
}
function pickDevice() {
  const bundled = join(sdkDir(), 'platform-tools', `adb${exe}`);
  adbPath = existsSync(bundled) ? bundled : 'adb';
  const listed = run(adbPath, ['devices'], { capture: true }).stdout.split(/\r?\n/).slice(1)
    .map((l) => l.trim().split(/\s+/)).filter((f) => f.length >= 2);
  const ready = listed.filter((f) => f[1] === 'device').map((f) => f[0]);
  if (opt.device) {
    if (!ready.includes(opt.device)) fail(`device ${opt.device} is not attached (attached: ${ready.join(', ') || 'none'})`);
    serial = opt.device;
  } else if (ready.length === 1) serial = ready[0];
  else if (!ready.length) {
    const other = listed.map((f) => `${f[0]} (${f[1]})`).join(', ');
    fail(`no Android device is attached${other ? `; adb lists ${other}` : ''}`);
  } else fail(`several devices are attached; pick one with --device: ${ready.join(', ')}`);
  const prop = (p) => adb(['shell', 'getprop', p], { capture: true }).stdout.trim();
  return `${prop('ro.product.model')}, Android ${prop('ro.build.version.release')}, ${prop('ro.soc.model') || prop('ro.board.platform')}`;
}
const shellQuote = (s) => `'${s.replaceAll("'", "'\\''")}'`;
function onPhone(dir, env, command) {
  const vars = Object.entries(env).map(([k, v]) => `${k}=${shellQuote(v)}`).join(' ');
  return adb(['shell', `cd ${remote}/${dir} && ${vars} ${command}`], { capture: true, allowFail: true });
}

// ---- inputs

const appDir = (app) => join(root, APPS[app]);
const pagePath = (p) => {
  const [app, page] = p.split(':');
  return join(appDir(app), 'dist', 'pages', page, 'index.js');
};
function ensureApps(apps, needs) {
  for (const app of apps) {
    const missing = needs(app).filter((f) => !existsSync(f));
    if (!opt.buildPages && !missing.length) continue;
    step(`building ${app} (${APPS[app]}) with ${opt.cli}`);
    run(opt.cli, ['build', '--release'], { cwd: appDir(app) });
    const still = needs(app).filter((f) => !existsSync(f));
    if (still.length) fail(`${app} built without ${still.map((f) => slash(f.slice(root.length + 1))).join(', ')}`);
  }
}

function findRong() {
  const candidates = [opt.rong, process.env.RONG_DIR, join(root, '..', 'Rong'), join(root, '..', 'rong')].filter(Boolean);
  const found = candidates.find((d) => existsSync(join(d, 'quickjs', 'jit', 'tests', 'logic_bundles.rs')));
  if (!found) fail(`no Rong checkout (looked in ${candidates.join(', ')}); pass --rong <dir> or set RONG_DIR`);
  return resolve(found);
}

// ---- results

const median = (v) => {
  const s = [...v].sort((a, b) => a - b);
  const mid = s.length >> 1;
  return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
};
function parse(tag, output) {
  const rows = [];
  for (const line of output.split(/\r?\n/)) {
    if (!line.startsWith(`${tag} `)) continue;
    const fields = {};
    for (const token of line.slice(tag.length + 1).split(' ')) {
      const kv = /^(\w+)=(\S+)$/.exec(token);
      if (kv && !(kv[1] in fields)) fields[kv[1]] = kv[2];
    }
    rows.push(fields);
  }
  return rows;
}
function table(header, rows) {
  const widths = header.map((h, i) => Math.max(h.length, ...rows.map((r) => String(r[i]).length)));
  return [header, ...rows].map((r) => r.map((c, i) => (i ? String(c).padStart(widths[i]) : String(c).padEnd(widths[i])))
    .join('  ')).join('\n');
}
const ms = (v) => v.toFixed(2);
const ratio = (a, b) => `${(b / a).toFixed(3)}x`;

const report = [];
const raw = [];
const say = (text = '') => {
  console.log(text);
  report.push(text);
};

// ---- clean

if (opt.clean) {
  rmSync(benchDir, { recursive: true, force: true });
  console.error(`deleted ${benchDir}`);
  if (android) {
    pickDevice();
    adb(['shell', 'rm', '-rf', remote]);
    console.error(`deleted ${remote} on ${serial}`);
  }
  process.exit(0);
}

// ---- run

mkdirSync(join(benchDir, 'bin'), { recursive: true });
const where = android ? pickDevice() : `${cpus()[0]?.model.trim()}, ${platform()}`;
const rev = run('git', ['rev-parse', '--short', 'HEAD'], { capture: true }).stdout.trim();
const doView = opt.only !== 'logic';
const doLogic = opt.only !== 'view';
const rong = doLogic || opt.rongSys ? findRong() : null;
const crossEnv = android ? androidEnv() : {};
if (android) {
  ensureRustTarget(root);
  adb(['shell', 'rm', '-rf', remote, '&&', 'mkdir', '-p', remote]);
}

say(`QuickJS JIT vs interpreter, LingXia ${rev}, ${where}`);
say(`${new Date().toISOString()}, ${opt.reps} runs per build${doView ? `, ${opt.frames} frames per page` : ''}`);

if (doView) {
  ensureApps([...new Set(opt.pages.map((p) => p.split(':')[0]))], (app) =>
    opt.pages.filter((p) => p.startsWith(`${app}:`)).map(pagePath));

  // One target dir for both builds: the crates the feature does not reach are compiled once.
  const lock = join(root, 'Cargo.lock');
  const locked = readFileSync(lock);
  const patch = opt.rongSys ? ['--config', `patch.crates-io.rong_quickjs_sys.path='${slash(join(rong, 'quickjs', 'sys'))}'`] : [];
  const bins = {};
  try {
    for (const mode of MODES) {
      step(`building frame_bench, ${mode}${android ? `, ${triple}` : ''}`);
      const built = cargoBuild([
        'build', '--release', '-p', 'lingxia-view', '--example', 'frame_bench',
        ...(mode === 'jit' ? ['--features', 'quickjs-jit'] : []),
        ...(android ? ['--target', triple] : []), '--target-dir', benchDir, ...patch,
      ], { env: crossEnv, pick: (m) => m.target.name === 'frame_bench' });
      bins[mode] = join(benchDir, 'bin', `frame_bench-${mode}${android ? '' : exe}`);
      copyFileSync(built, bins[mode]);
    }
  } finally {
    // A [patch] rewrites the lock file; leave the checkout as it was.
    if (patch.length) writeFileSync(lock, locked);
  }

  let pages = opt.pages.map(pagePath);
  if (android) {
    step(`copying the builds and pages to ${serial}`);
    for (const mode of MODES) adb(['push', '-q', bins[mode], `${remote}/frame_bench-${mode}`]);
    for (const app of new Set(opt.pages.map((p) => p.split(':')[0]))) {
      adb(['shell', 'mkdir', '-p', `${remote}/${app}`]);
      for (const part of ['pages', '_view']) {
        const local = join(appDir(app), 'dist', part);
        if (existsSync(local)) adb(['push', '-q', local, `${remote}/${app}/`]);
      }
    }
    adb(['shell', 'chmod', '755', ...MODES.map((m) => `${remote}/frame_bench-${m}`)]);
    pages = opt.pages.map((p) => `${p.split(':')[0]}/pages/${p.split(':')[1]}/index.js`);
  }

  const values = {}; // page -> metric -> mode -> [v]
  const errors = {};
  for (let rep = 1; rep <= opt.reps; rep++) {
    // Alternate which build goes first, so neither always runs on a cooler machine.
    for (const mode of rep % 2 ? MODES : [...MODES].reverse()) {
      process.stderr.write(`\rView: run ${rep}/${opt.reps}, ${mode}    `);
      const env = { LXV_PAGES: pages.join(android ? ':' : delimiter), LXV_FRAMES: String(opt.frames) };
      const r = android ? onPhone('', env, `./frame_bench-${mode}`) : run(bins[mode], [], { env, capture: true, allowFail: true });
      raw.push(...r.out.split(/\r?\n/).filter((l) => l.startsWith('VIEW ')));
      const rows = parse('VIEW', r.out);
      if (!r.ok || rows.length !== pages.length) {
        console.error(`\n${r.out.split(/\r?\n/).slice(-15).join('\n')}`);
        if (r.out.includes('VIEW_COMPAT')) {
          fail('the pages were built for another View contract: rebuild them with this checkout\'s CLI (--build-pages --cli <path>)');
        }
        fail(`frame_bench ${mode} ${r.ok ? `reported ${rows.length} of ${pages.length} pages` : 'failed'}`);
      }
      for (const row of rows) {
        const page = row.page.replace(/^\d+:/, '');
        const byMetric = (values[page] ??= {});
        for (const [k, v] of Object.entries(row)) {
          if (!/_ms$/.test(k)) continue;
          ((byMetric[k] ??= {})[mode] ??= []).push(Number(v));
        }
        const bad = Number(row.frame_errors) + Number(row.click_errors);
        if (bad) (errors[page] ??= {})[mode] = Math.max(errors[page]?.[mode] ?? 0, bad);
      }
    }
  }
  process.stderr.write('\n');

  const names = Object.keys(values);
  const med = (page, k, mode) => median(values[page][k][mode]);
  const metrics = ['first_ms', 'cold10_ms', 'steady_ms', 'steady_p95_ms', 'steady_eval_ms', 'idle_mean_ms', 'idle_max_ms', 'create_ms'];
  say(`\nView: medians over ${opt.reps} runs, summed over ${names.length} pages (jit/interp above 1 means the JIT is slower)`);
  say(table(['metric', 'interp', 'jit', 'jit/interp', 'pages slower w/ jit'], metrics.map((k) => {
    const a = names.reduce((s, p) => s + med(p, k, 'interp'), 0);
    const b = names.reduce((s, p) => s + med(p, k, 'jit'), 0);
    const worse = names.filter((p) => med(p, k, 'jit') > med(p, k, 'interp')).length;
    return [k, ms(a), ms(b), ratio(a, b), `${worse}/${names.length}`];
  })));
  say('\nView per page, ms');
  say(table(['page', 'steady interp', 'steady jit', 'ratio', 'first interp', 'first jit', 'ratio'], names.map((p) => [
    p, ms(med(p, 'steady_ms', 'interp')), ms(med(p, 'steady_ms', 'jit')), ratio(med(p, 'steady_ms', 'interp'), med(p, 'steady_ms', 'jit')),
    ms(med(p, 'first_ms', 'interp')), ms(med(p, 'first_ms', 'jit')), ratio(med(p, 'first_ms', 'interp'), med(p, 'first_ms', 'jit')),
  ])));
  const failing = Object.entries(errors);
  if (failing.length) {
    say(`\nwarning: frames or presses failed on ${failing.map(([p, m]) => `${p} (${Object.entries(m).map(([k, v]) => `${k} ${v}`).join(', ')})`).join('; ')}`);
    say('rerun one page with LXV_VERBOSE=1 to see why');
  }
}

if (doLogic) {
  const apps = Object.keys(APPS);
  ensureApps(apps, (app) => [join(appDir(app), 'dist', 'logic.js')]);
  if (android) ensureRustTarget(rong);
  step(`building logic_bundles from ${rong}${android ? `, ${triple}` : ''}`);
  const built = cargoBuild([
    'test', '--release', '-p', 'rong_quickjs_jit', '--test', 'logic_bundles', '--no-run',
    ...(android ? ['--target', triple] : []), '--target-dir', join(benchDir, 'rong'),
  ], { cwd: rong, env: crossEnv, pick: (m) => m.target.name === 'logic_bundles' && m.profile.test });
  const inputs = [...LOGIC_HOST, ...apps.map((app) => `${APPS[app]}/dist/logic.js`)];
  for (const f of inputs) if (!existsSync(join(root, f))) fail(`${f} is missing`);
  // The harness splits both lists on ':', so they stay relative: no drive letters.
  const env = {
    RONG_LOGIC_HOST: LOGIC_HOST.join(':'),
    RONG_LOGIC_BUNDLES: apps.map((app) => `${APPS[app]}/dist/logic.js`).join(':'),
    LOGIC_PASSES: '5',
  };
  if (android) {
    step(`copying logic_bundles and its inputs to ${serial}`);
    adb(['push', '-q', built, `${remote}/logic_bundles`]);
    adb(['shell', 'chmod', '755', `${remote}/logic_bundles`]);
    for (const dir of new Set(inputs.map((f) => dirname(f)))) adb(['shell', 'mkdir', '-p', `${remote}/logic/${dir}`]);
    for (const f of inputs) adb(['push', '-q', join(root, f), `${remote}/logic/${f}`]);
  }

  const values = {}; // bundle -> metric -> mode -> [v]
  const checks = {};
  const logicModes = new Set();
  for (let rep = 1; rep <= opt.reps; rep++) {
    process.stderr.write(`\rLogic: run ${rep}/${opt.reps}    `);
    const args = ['--ignored', '--nocapture'];
    const r = android ? onPhone('logic', env, `../logic_bundles ${args.join(' ')}`) : run(built, args, { env, capture: true, allowFail: true });
    raw.push(...r.out.split(/\r?\n/).filter((l) => l.startsWith('LOGIC ')).map((l) => l.replace(/ stats=.*/, '')));
    const rows = parse('LOGIC', r.out);
    if (!r.ok || !rows.length) {
      console.error(`\n${r.out.split(/\r?\n/).slice(-15).join('\n')}`);
      fail(`logic_bundles ${r.ok ? 'printed no LOGIC lines' : 'failed'}`);
    }
    for (const row of rows) {
      const bundle = apps[Number(row.bundle)] ?? row.bundle;
      logicModes.add(row.mode);
      ((checks[bundle] ??= new Set())).add(row.check);
      for (const k of ['load_ms', 'first_ms', 'cold_ms', 'warm_round_ms']) {
        (((values[bundle] ??= {})[k] ??= {})[row.mode] ??= []).push(Number(row[k]));
      }
    }
  }
  process.stderr.write('\n');
  const modes = [...logicModes];
  const others = modes.filter((m) => m !== 'interp');
  say(`\nLogic: medians over ${opt.reps} runs (each the harness's own median of 5 passes), ms`);
  const rows = [];
  for (const [bundle, byMetric] of Object.entries(values)) {
    for (const [k, byMode] of Object.entries(byMetric)) {
      const m = modes.map((mode) => median(byMode[mode]));
      rows.push([`${bundle} ${k}`, ...m.map(ms), ...others.map((o) => ratio(m[0], m[modes.indexOf(o)]))]);
    }
  }
  say(table(['bundle metric', ...modes, ...others.map((o) => `${o}/interp`)], rows));
  for (const [bundle, set] of Object.entries(checks)) {
    if (set.size > 1) say(`warning: ${bundle} gave different results across modes (check ${[...set].join(', ')})`);
  }
}

if (android && !opt.keep) adb(['shell', 'rm', '-rf', remote]);
const stamp = new Date().toISOString().replace(/[:T]/g, '-').slice(0, 19);
const saved = join(benchDir, `quickjs-jit-${opt.target}-${stamp}.txt`);
writeFileSync(saved, `${report.join('\n')}\n\nraw:\n${raw.join('\n')}\n`);
console.error(`\nsaved ${saved}`);
