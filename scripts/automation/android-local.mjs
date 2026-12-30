import { realpathSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import { androidTarget } from './android-target.mjs';
import { groups, fullCases } from './showcase-plan.mjs';

const profiles = {
  smoke: ['LOGIC-001', 'LOGIC-STORAGE-ATOMIC', 'LOGIC-FS-BINARY', 'LOGIC-LIVE-001',
    'LOGIC-GUEST-CONTROL', 'VIEW-CONTROLS-001', 'VIEW-NESTED-001', 'VIEW-INPUT-001'],
  logic: [...groups.storage.ids, ...groups.runtime.ids, 'LOGIC-GUEST-CONTROL', 'FS-PICK-MULTIPLE', 'FS-PICK-IMAGES', 'FS-HANDLE-002'],
  view: ['PAGE-FLOAT-LIFE-001', 'VIEW-SCROLL-001', ...groups.input.ids, ...groups.slider.ids, ...groups.todo.ids],
  native: ['PHONE-PAGE-LOCK-001', 'ANDROID-PULL-GESTURE-001', 'ANDROID-PICK-DIRECTORY-001', 'ANDROID-PAGE-CONFIG-001', 'ANDROID-MORE-ACTIONS-001',
    'ANDROID-MODAL-QUEUE-001', 'ANDROID-ACTIONSHEET-QUEUE-001'],
  arguments: fullCases.filter(id => id.startsWith('ARGS-')),
};

profiles.compat = [...new Set([...Object.values(profiles).flat(), 'ANDROID-ORIENTATION-001', 'ANDROID-WIFI-001', 'SYSUI-001', 'SYSUI-002',
  'PERF-LIST-MAX-001', 'PERF-FAIL-001', 'PERF-BRIDGE-001', 'SHAPE-CATALOGUE', 'SHAPE-RUNTIME', 'APPLINK-001', 'APPLINK-002'])];

// Keep compatibility and timing independently runnable. Only full can
// refresh the coverage reports or run both sets without filters.
profiles.perf = [
  'PERF-LIST-001', 'PERF-LIST-002', 'PERF-DATA-001', 'PERF-STATE-001',
  'PERF-ANIM-001', 'PERF-FILL-001', 'PERF-TEXT-001', 'PERF-IMAGE-001',
  'PERF-TOUCH-001', 'PERF-NAV-001', 'PERF-BRIDGE-002',
];

profiles.full = [...profiles.compat, ...profiles.perf];

export function androidPlan(sha, profile) {
  const ids = Object.hasOwn(profiles, profile) ? profiles[profile] : undefined;
  if (!ids) throw new Error('Choose ' + Object.keys(profiles).join('|'));
  return { sha, profile, reasons: { [profile]: 'Local Android selection' }, ids,
    selected: ['full', 'compat'].includes(profile) ? [] : ids,
    tags: ['full', 'perf'].includes(profile) ? [] : ['!perf'],
    suites: ['runner', ...(profile === 'full' ? ['featureCoverage', 'logicCoverage'] : [])], targets: [{ platform: 'android', shard: '' }] };
}

// Multiple dev builds can coexist when a lab signs its own APK. Hash
// the one receiving the test's input, even if the default APK is installed.
export function foregroundPackage(activities) {
  const packages = new Set();
  for (const line of activities.split('\n')) {
    const match = /^\s*(?:mResumedActivity|topResumedActivity)[:=].*?\s([\w.]+)\//.exec(line);
    if (match) packages.add(match[1]);
  }
  const [name] = packages;
  if (packages.size !== 1 || !/^com\.lingxia\.example\.lxapp(?:\.quality)?\.dev$/.test(name)) {
    throw new Error('Bring the selected Showcase dev build to the foreground before testing');
  }
  return name;
}

export function checkWifiAccess(location, permissions) {
  if (location.trim() !== 'true') throw new Error('ANDROID-WIFI-001 requires Location services on the test phone');
  for (const kind of ['COARSE', 'FINE']) {
    if (!permissions.includes(`android.permission.ACCESS_${kind}_LOCATION: granted=true`)) {
      throw new Error('ANDROID-WIFI-001 needs precise location access for the foreground Showcase app before the full run');
    }
  }
}

export function checkDevice(sessions, name, root, forwards) {
  const matches = sessions.filter(s => s.name === name);
  const [session] = matches;
  if (matches.length !== 1 || session.target !== 'android' || session.state !== 'ready'
      || realpathSync(session.context_root) !== realpathSync(root)) throw new Error('Expected this checkout’s ready Android session');
  const port = new URL(session.ws_url).port;
  if (!port || !forwards.split('\n').some(row => row.trim().split(/\s+/).at(-1) === 'tcp:' + port)) {
    throw new Error('Selected phone does not forward to this dev session');
  }
  return session.host_build;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [name, device, sha, profile] = process.argv.slice(2);
  const read = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8' });
  const host = checkDevice(JSON.parse(read('lxdev', '--json', 'status')).sessions, name, 'examples/lingxia-showcase',
    read('adb', '-s', device, 'reverse', '--list'));
  const plan = androidPlan(sha, profile);
  plan.androidTarget = androidTarget(device);
  const packageId = foregroundPackage(read('adb', '-s', device, 'shell', 'dumpsys', 'activity', 'activities'));
  if (['full', 'compat'].includes(profile)) {
    checkWifiAccess(read('adb', '-s', device, 'shell', 'cmd', 'location', 'is-location-enabled'),
      read('adb', '-s', device, 'shell', 'dumpsys', 'package', packageId));
  }
  const apk = read('adb', '-s', device, 'shell', 'pm', 'path', packageId).trim();
  if (!/^package:\/data\/app\/[a-zA-Z0-9_~.+=/-]+\/base\.apk$/.test(apk)) throw new Error('Expected the standalone Showcase dev APK');
  const digest = read('adb', '-s', device, 'shell', 'sha256sum', apk.slice(8)).split(/\s+/)[0];
  if (!/^[0-9a-f]{64}$/.test(digest)) throw new Error('Missing installed APK digest');
  plan.installedHost = { packageId, build: host, apkSha256: digest };
  console.log(JSON.stringify(plan));
}
