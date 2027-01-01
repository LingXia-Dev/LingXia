import { expect, test } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { waitForCurrentPageVisible } from '@lingxia/test/showcase/helpers/page.js';
import { bindFixture, eventually } from '@lingxia/test/showcase/helpers/poll.js';
import { LX_RETURNED_OBJECT_SURFACES, LX_RUNTIME_SURFACES } from '@lingxia/test/runner';
import api from '@lingxia/logic/api.json';

/** A host that did not build a driver throws on the getter rather than
 *  answering undefined; that is absence, not a broken shape. */
function automationSurfaceOrAbsent(name: string): unknown {
  try {
    return automationSurface(name);
  } catch {
    return undefined;
  }
}

// The automation layer's shape is the raw driver's own, so it is walked on
// `rawAutomation()` itself rather than through the fixture's wrappers.
function automationSurface(name: string): unknown {
  try {
    const automation = rawAutomation();
    switch (name) {
      case 'Automation': return automation;
      case 'ShellDriver': return automation.shell;
      case 'PluginDriver': return automation.plugin;
      case 'TerminalDriver': return automation.terminal;
      case 'LxAppDriver': return automation.lxapp(SHOWCASE_APP_ID);
      case 'PageDriver': return automation.lxapp(SHOWCASE_APP_ID).page;
      case 'PagePointer': return automation.lxapp(SHOWCASE_APP_ID).page.pointer;
      case 'PageKey': return automation.lxapp(SHOWCASE_APP_ID).page.key;
      case 'NavDriver': return automation.lxapp(SHOWCASE_APP_ID).nav;
      case 'NetworkDriver': return automation.lxapp(SHOWCASE_APP_ID).network;
      case 'ProfileDriver': return automation.lxapp(SHOWCASE_APP_ID).profile;
      case 'ClockDriver': return automation.lxapp(SHOWCASE_APP_ID).clock;
      case 'LxAppManager': return automation.lxapps;
      case 'DeviceDriver': return automation.device;
      case 'SensorDriver': return automation.sensors;
      case 'BrowserDriver': return automation.browser;
      case 'BrowserCookies': return automation.browser.cookies;
      case 'DesktopDriver': return automation.desktop;
      case 'DesktopPointer': return automation.desktop.pointer;
      case 'DesktopKey': return automation.desktop.key;
      case 'DesktopWindow': return automation.desktop.window;
      case 'DesktopClipboard': return automation.desktop.clipboard;
      case 'DesktopAx': return automation.desktop.ax;
      case 'DesktopWait': return automation.desktop.wait;
      case 'DesktopApp': return automation.desktop.app;
      case 'DesktopProcess': return automation.desktop.process;
      default: throw new Error(`No host automation resolver for ${name}`);
    }
  } catch {
    // Unsupported optional tiers (for example desktop on Android) reject at
    // the getter boundary instead of publishing an undefined placeholder.
    return undefined;
  }
}

/** A driver the host did not build answers its getter by throwing, which is
 *  absence rather than a broken shape. `unbuilt` says which members did that. */
function readMember(record: Record<string, unknown>, name: string): { unbuilt: boolean; value: unknown } {
  try {
    return { unbuilt: false, value: record[name] };
  } catch {
    return { unbuilt: true, value: undefined };
  }
}

function inspectSurface(
  target: unknown,
  members: readonly string[],
  properties: readonly string[],
): { available: boolean; missing: string[]; wrongKinds: string[]; unbuilt: string[] } {
  const available = target !== null && typeof target !== 'undefined';
  if (!available) return { available, missing: Array.from<string>(members), wrongKinds: [], unbuilt: [] };
  const record = target as Record<string, unknown>;
  const read = members.map((name) => ({ name, ...readMember(record, name) }));
  const present = read.filter((member) => !member.unbuilt);
  return {
    available,
    unbuilt: read.filter((member) => member.unbuilt).map((member) => member.name),
    missing: present.filter((member) => typeof member.value === 'undefined').map((member) => member.name),
    wrongKinds: present
      .filter((member) => (properties.includes(member.name)
        ? member.value === null
        : typeof member.value !== 'function'))
      .map((member) => member.name),
  };
}

// Claim only what this spec actually checks. An optional surface or member is
// skipped when the host did not build it, and claiming it anyway makes the
// covers gate report a surface nobody touched as proven.
const SHAPE_COVERS = [
  ...LX_RUNTIME_SURFACES.flatMap((surface) => {
    if ('optional' in surface && surface.optional) return [];
    const optionalMembers: readonly string[] = 'optionalMembers' in surface
      ? surface.optionalMembers
      : [];
    return surface.members
      .filter((member) => !optionalMembers.includes(member))
      .map((member) => `shape:${surface.name}.${member}`);
  }),
  ...LX_RETURNED_OBJECT_SURFACES
    .filter((surface) => surface.fixture === 'runtime-safe'
      && !('optional' in surface && surface.optional))
    .flatMap((surface) => surface.members.map((member) => `shape:${surface.name}.${member}`)),
];

// Every member the catalogue publishes exists on this host: one it lacks is a stub that rejects
// `E_NOT_SUPPORTED`, never a missing key. Derived from the catalogue, so nothing is hand-listed.
test('every catalogue member exists on this host', {
  id: 'SHAPE-CATALOGUE',
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'SHAPE-CATALOGUE');
  const paths = api.members
    .filter((member) => member.entry === 'global' && member.path.startsWith('lx.'))
    .map((member) => member.path);
  const missing = await app.logic.eval(({ lx }, paths) => paths.filter((path) => {
    let value: unknown = { lx };
    for (const key of path.split('.')) {
      if (value == null || !(key in Object(value))) return true;
      value = (value as Record<string, unknown>)[key];
    }
    return value === undefined;
  }), paths);
  expect(missing).toEqual([]);
});

test('publish every public runtime and returned-object member', {
  id: 'SHAPE-RUNTIME',
  covers: SHAPE_COVERS,
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, defer } = bindFixture(t, 'SHAPE-RUNTIME');
  const failures: string[] = [];

  for (const surface of LX_RUNTIME_SURFACES) {
    const propertyNames = 'properties' in surface ? surface.properties : [];
    const optionalMembers: readonly string[] = 'optionalMembers' in surface
      ? surface.optionalMembers
      : [];
    let result: { available: boolean; missing: string[]; wrongKinds: string[]; unbuilt?: string[] };
    try {
      result = surface.layer === 'automation'
        ? inspectSurface(
          automationSurfaceOrAbsent(surface.name),
          surface.members.filter((name) => !optionalMembers.includes(name)),
          propertyNames,
        )
        : await app.logic.eval(({ lx }, expression, members, optionalMembers, properties) => {
          // `expression` is a member path such as `lx.control.preferences.language`
          // or `lx.storage`; walk it on this runtime's `lx`.
          let target: unknown = lx;
          for (const part of expression.replace(/\?\./g, '.').split('.').slice(1)) {
            if (target === null || target === undefined) break;
            const call = part.endsWith('()');
            const owner = target as Record<string, unknown>;
            target = owner[call ? part.slice(0, -2) : part];
            if (call && typeof target === 'function') target = (target as () => unknown).call(owner);
          }
          const record = target as Record<string, unknown> | null | undefined;
          return {
            available: record !== null && typeof record !== 'undefined',
            missing: record == null
              ? members
              : members.filter((name) => (
                typeof record[name] === 'undefined' && !optionalMembers.includes(name)
              )),
            wrongKinds: record == null
              ? []
              : members.filter((name) => !optionalMembers.includes(name) && (
                properties.includes(name)
                  ? record[name] === null
                  : typeof record[name] !== 'function'
              )),
          };
        }, surface.expression, Array.from<string>(surface.members), Array.from<string>(optionalMembers), Array.from<string>(propertyNames));
    } catch (error) {
      failures.push(`${surface.name}: ${String(error)}`);
      continue;
    }

    if ('optional' in surface && surface.optional && !result.available) continue;
    // The automation drivers are the harness, not the product surface, and a
    // phone host builds none of the desktop ones. Their absence is a fact
    // about the host; only a half-built driver is a defect.
    if (surface.layer === 'automation' && !result.available) continue;
    if (!result.available || result.missing.length > 0 || result.wrongKinds.length > 0) {
      failures.push(`${surface.name}: available=${result.available} missing=${result.missing.join(',')} wrong=${result.wrongKinds.join(',')}`);
    }
  }

  for (const surface of LX_RETURNED_OBJECT_SURFACES) {
    if (surface.fixture !== 'runtime-safe' || ('optional' in surface && surface.optional)) continue;
    const fixtureName: string = surface.name;
    if (fixtureName === 'LxFile') {
      const result = await app.logic.eval(({ lx }, members, properties, optionalProperties) => {
        const target = lx.fs.file('lx://userdata/__shape__/managed-file') as unknown as Record<string, unknown> | null | undefined;
        return {
          available: target !== null && typeof target !== 'undefined',
          missing: target == null
            ? members
            : members.filter((name) => (
              typeof target[name] === 'undefined' && !optionalProperties.includes(name)
            )),
          wrongKinds: target == null
            ? []
            : members.filter((name) => properties.includes(name)
              ? target[name] === null
                || (typeof target[name] === 'undefined' && !optionalProperties.includes(name))
              : typeof target[name] !== 'function'),
        };
      }, Array.from<string>(surface.members), Array.from<string>(surface.properties), Array.from<string>(surface.optionalProperties));

      if (!result.available || result.missing.length > 0 || result.wrongKinds.length > 0) {
        failures.push(`LxFile: available=${result.available} missing=${result.missing.join(',')} wrong=${result.wrongKinds.join(',')}`);
      }
      continue;
    }
    throw new Error(`No runtime-safe fixture resolver for ${fixtureName}`);
  }

  expect(failures).toEqual([]);
});
