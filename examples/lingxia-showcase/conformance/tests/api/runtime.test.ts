import { expect, test } from '@lingxia/test';
import { bindFixture, type Caught } from '@lingxia/test/showcase/helpers/poll.js';
import { waitForCurrentPage } from '@lingxia/test/showcase/helpers/page.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';


test("read core app, device, screen, network, and system state", { id: "LOGIC-001", covers: ['lx.app.info', 'lx.app.info.role',
  'lx.app.info.appId', 'lx.app.info.channel', 'lx.app.info.name', 'lx.app.info.version',
  'lx.device.info.brand', 'lx.device.info.marketName', 'lx.device.info.model', 'lx.device.info.osVersion',
  'lx.host.info.os', 'lx.host.info.productName', 'lx.host.info.runtimeVersion', 'lx.host.info.version', 'lx.device.info', 'lx.device.info.os', 'lx.device.screen.get', 'lx.network.status.get', 'lx.device.systemSettings', 'lx.host.info', 'lx.host.info.formFactor', 'lx.host.info.buildEnv'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "LOGIC-001");

  const result = await app.logic.eval(async ({ lx }) => {
    const app = lx.app.info;
    const device = lx.device.info;
    const screen = lx.device.screen.get();
    const network = lx.network.status.get();
    const system = lx.device.systemSettings();
    const host = lx.host.info;
    return {
      appId: app.appId,
      role: app.role,
      channel: app.channel,
      metadata: [app.name, app.version, host.version, host.runtimeVersion].every(s => typeof s === 'string' && s.length > 0),
      device: !!device.os && device.os === host.os
        && [device.brand, device.marketName, device.model, device.osVersion].every(s => typeof s === 'string'),
      screen: screen.width > 0 && screen.height > 0 && screen.scale > 0,
      network: typeof network.connected === 'boolean' && !!network.networkType,
      system: typeof system.wifiEnabled === 'boolean',
      host: !!host.os && !!host.productName,
      formFactor: host.formFactor,
      env: lx.host.info.buildEnv,
    };
  });

  expect(result.appId).toBe(SHOWCASE_APP_ID);
  expect(['control', 'controlSurface', 'guest']).toContain(result.role);
  expect(['draft', 'release']).toContain(result.channel);
  expect(result.metadata).toBe(true);
  expect(result.device).toBeTruthy();
  expect(result.screen).toBeTruthy();
  expect(result.network).toBeTruthy();
  expect(result.system).toBeTruthy();
  expect(result.host).toBeTruthy();
  expect(['mobile', 'desktop']).toContain(result.formFactor);
  expect(['dev', 'prod']).toContain(result.env);
});

test("register and remove portable runtime listeners", { id: "LOGIC-002", covers: ['lx.network.status.watch', 'lx.network.wifi.onChange'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "LOGIC-002");

  const result = await app.logic.eval(async ({ lx }) => {
    const callback = () => {};
    const unsubscribes = [
      lx.network.status.watch(callback),
      lx.network.wifi.onChange(callback),
    ];
    if (unsubscribes.some((off) => typeof off !== 'function')) return false;
    unsubscribes.forEach((off) => off());
    // A spent handle is inert: calling it again must not disturb a later
    // subscription on the same function.
    const offAgain = lx.network.status.watch(callback);
    unsubscribes.forEach((off) => off());
    offAgain();
    return true;
  });

  expect(result).toBeTruthy();
});

test("answer capability questions and refuse what the host lacks", { id: "LOGIC-006", covers: ['lx.supports'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "LOGIC-006");

  const result = await app.logic.eval(async ({ lx }) => {
    // Rule 2: a member is always present; without the feature its call rejects
    // E_NOT_SUPPORTED, without the right E_PERMISSION_DENIED.
    const outcome = (call: () => Promise<unknown>) =>
      call().then(() => 'ok', (error: { code?: string }) => error?.code ?? String(error));
    // Keys and values outside `LxFeature` on purpose: the contract is how it answers them.
    const supports = (value: unknown) => (lx.supports as (value: unknown) => boolean)(value);
    // A refusal is an LxError, never a bare TypeError.
    const LxError = (globalThis as Record<symbol, unknown>)[Symbol.for('lingxia.LxError')] as new () => Error;
    const rejects = (value: unknown) => {
      try { supports(value); return false; }
      catch (error) {
        const e = error as { code?: string; name?: string; data?: { argument?: unknown } };
        return error instanceof LxError && !(error instanceof TypeError) && e.code === 'E_INVALID_ARG'
          && e.name === 'LxError' && e.data?.argument === 1;
      }
    };
    return {
      os: lx.host.info.os,
      role: lx.app.info.role,
      supported: {
        autostart: lx.supports('control.autostart'),
        notification: lx.supports('host.notification'),
        banner: lx.supports('host.banner'),
      },
      calls: {
        autostart: await outcome(() => lx.control.autostart.isEnabled()),
        notification: await outcome(() => lx.device.permission.get('notifications')),
        banner: await outcome(() => lx.host.banner.dismiss('lx-capability-probe')),
      },
      cache: await outcome(() => lx.control.cache.size()),
      unknownFalse: ['', 'future.feature', 'not a key', 'surface.aside', 'control',
        'app.cache', 'surface.main', 'surface.float']
        .every(key => supports(key) === false),
      typeErrors: [{}, null, 42, undefined, { capability: 'terminal' }].every(rejects),
      dependency: !lx.supports('nav.window.fullChrome') || lx.supports('nav.window'),
    };
  });

  const desktop = result.os === 'macos' || result.os === 'windows';
  // The showcase host declares notifications and autostart; autostart and
  // banners are desktop-only.
  expect(result.supported).toEqual({ autostart: desktop, notification: true, banner: desktop });
  for (const [feature, supported] of Object.entries(result.supported)) {
    expect({ feature, outcome: result.calls[feature as keyof typeof result.calls] })
      .toEqual({ feature, outcome: supported ? 'ok' : 'E_NOT_SUPPORTED' });
  }
  expect(result.cache).toBe(result.role === 'control' ? 'ok' : 'E_PERMISSION_DENIED');
  expect(result.unknownFalse).toBe(true);
  expect(result.typeErrors).toBe(true);
  expect(result.dependency).toBe(true);
});

// What each OS answers for the platform-backed features. A change here is a product change.
const PLATFORM_FEATURES = {
  macos: { 'host.banner': true, 'control.badge': true, 'device.haptics': false, 'device.permission.location': true, 'device.permission.camera': true, 'device.permission.photos': true, 'pick.directory': true, 'pick.camera': true, 'media.saveToLibrary': false, 'control.tray': true },
  windows: { 'host.banner': true, 'control.badge': true, 'device.haptics': false, 'device.permission.location': true, 'device.permission.camera': false, 'device.permission.photos': false, 'pick.directory': true, 'pick.camera': false, 'media.saveToLibrary': false },
  ios: { 'host.banner': false, 'control.badge': true, 'device.haptics': true, 'device.permission.location': true, 'device.permission.camera': true, 'device.permission.photos': true, 'pick.directory': true, 'pick.camera': true, 'media.saveToLibrary': true, 'control.tray': false },
  android: { 'host.banner': false, 'control.badge': false, 'device.haptics': true, 'device.permission.location': true, 'device.permission.camera': true, 'device.permission.photos': true, 'pick.directory': false, 'pick.camera': true, 'media.saveToLibrary': true, 'control.tray': false },
  harmony: { 'host.banner': false, 'control.badge': true, 'device.haptics': true, 'device.permission.location': true, 'device.permission.camera': true, 'device.permission.photos': true, 'pick.directory': false, 'pick.camera': true, 'media.saveToLibrary': true, 'control.tray': false },
} as const;

test("answer platform features per OS and refuse the absent ones", { id: "LOGIC-009", covers: ['lx.supports'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "LOGIC-009");

  const result = await app.logic.eval(async ({ lx }, keys) => {
    const outcome = (call: () => Promise<unknown>) =>
      call().then(() => 'ok', (error: { code?: string }) => error?.code ?? String(error));
    const supports = (key: string) => (lx.supports as (value: string) => boolean)(key);
    return {
      os: lx.host.info.os,
      supported: Object.fromEntries(keys.map(key => [key, supports(key)])),
      tray: supports('control.tray'),
      trayUpdate: await outcome(async () => lx.control.tray.update({})),
      badge: supports('control.badge'),
      badgeClear: await outcome(() => lx.control.badge.clear()),
    };
  }, [...new Set(Object.values(PLATFORM_FEATURES).flatMap(Object.keys))]);

  const os = String(result.os).toLowerCase();
  const key = (os.includes('harmony') ? 'harmony' : os) as keyof typeof PLATFORM_FEATURES;
  const expected: Record<string, boolean> = PLATFORM_FEATURES[key];
  expect(expected).toBeTruthy();
  for (const [feature, value] of Object.entries(expected)) {
    expect({ feature, supported: result.supported[feature] }).toEqual({ feature, supported: value });
  }
  // A "no" refuses the call; a "yes" lets it through.
  expect(result.trayUpdate).toBe(result.tray ? 'ok' : 'E_NOT_SUPPORTED');
  expect(result.badgeClear).toBe(result.badge ? 'ok' : 'E_NOT_SUPPORTED');
});

test("round-trip isolated key-value storage", { id: "LOGIC-003", covers: ['lx.storage', 'lx.storage.info', 'lx.storage.set', 'lx.storage.get', 'lx.storage.has', 'lx.storage.list', 'lx.storage.delete'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app, namespace } = bindFixture(t, "LOGIC-003");

  const result = await app.logic.eval(async ({ lx }, namespace) => {
    const storage = lx.storage;
    const key = namespace;
    const before = await storage.info();
    const absentBefore = await storage.has(key);
    let value;
    let present = false;
    let hasWhilePresent = false;
    try {
      await storage.set(key, { ok: true, count: 2 });
      value = await storage.get(key);
      present = (await storage.list()).includes(key);
      hasWhilePresent = await storage.has(key);
    } finally {
      await storage.delete(key);
    }
    const after = await storage.info();
    return {
      value: value ?? null,
      present,
      hasWhilePresent,
      absentBefore,
      hasAfterDelete: await storage.has(key),
      removed: !(await storage.list()).includes(key),
      sizeRestored: after.keys === before.keys,
    };
  }, namespace);

  expect(result.value).toEqual({ ok: true, count: 2 });
  expect(result.present).toBeTruthy();
  // `has` must agree with `list` while the key is stored, and must report a
  // boolean rather than a value on both sides of the key's lifetime.
  expect(result.hasWhilePresent).toBeTruthy();
  expect(result.absentBefore).toBeFalsy();
  expect(result.hasAfterDelete).toBeFalsy();
  expect(result.removed).toBeTruthy();
  expect(result.sizeRestored).toBeTruthy();
});

test("round-trip files under lx user cache", { id: "LOGIC-004", covers: ['lx.fs', 'lx.fs.copy', 'lx.fs.exists', 'lx.fs.file', 'lx.fs.mkdir', 'lx.fs.remove', 'lx.fs.rename', 'lx.fs.write', 'lx.fs.userCache', 'lx.fs.userData', 'LxFile.text', 'LxFile.json', 'LxFile.base64', 'LxFile.bytes', 'LxFile.arrayBuffer', 'LxFile.stat'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app, namespace } = bindFixture(t, "LOGIC-004");

  const result = await app.logic.eval({ timeout: 15_000 }, async ({ lx }, namespace) => {
    const files = lx.fs;
    const root = lx.fs.userCache + '/' + namespace;
    const dataPathAvailable = typeof lx.fs.userData === 'string' && lx.fs.userData.length > 0;
    const source = root + '/source.txt';
    const renamed = root + '/renamed.txt';
    const copied = root + '/copied.txt';
    await files.mkdir(root, { recursive: true });
    try {
      const payload = JSON.stringify({ hello: 'automation' });
      await files.write(source, payload);
      const file = files.file(source);
      const text = await file.text();
      const json = await file.json();
      const bytes = await file.bytes();
      const buffer = await file.arrayBuffer();
      const base64 = await file.base64();
      const stat = await file.stat();
      await files.rename(source, { to: renamed });
      await files.copy(renamed, { to: copied });
      return {
        text,
        json,
        byteLength: bytes.byteLength,
        arrayBufferLength: buffer.byteLength,
        isUint8Array: bytes instanceof Uint8Array,
        base64,
        isFile: stat.kind === 'file',
        renamed: await files.exists(renamed),
        copied: await files.exists(copied),
        dataPathAvailable,
      };
    } finally {
      await files.remove(root, { recursive: true });
    }
  }, namespace);

  expect(result.text).toBe('{"hello":"automation"}');
  expect(result.json).toEqual({ hello: 'automation' });
  expect(result.byteLength).toBe(result.text.length);
  expect(result.arrayBufferLength).toBe(result.text.length);
  expect(result.isUint8Array).toBeTruthy();
  expect(result.base64).toBe('eyJoZWxsbyI6ImF1dG9tYXRpb24ifQ==');
  expect(result.isFile).toBeTruthy();
  expect(result.renamed).toBeTruthy();
  expect(result.copied).toBeTruthy();
  expect(result.dataPathAvailable).toBeTruthy();
});

test("clear, prefix-list, missing vs null, and persist storage across reLaunch", {
  id: "LOGIC-007",
  covers: ['lx.storage.clear', 'lx.storage.list', 'lx.storage.get', 'lx.storage.set', 'lx.nav.reset'],
  app: SHOWCASE_APP_ID,
  // clear() reaches every key. Checkpoint the target before the body, even on a direct --id run.
  restoreProfile: true,
}, async (t) => {
  const { app, namespace } = bindFixture(t, "LOGIC-007");
  const persistKey = `${namespace}-persist`;

  const first = await app.logic.eval(async ({ lx }, namespace, persistKey) => {
    const storage = lx.storage;
    const ns = namespace;
    await storage.set(ns + '-a', 1);
    await storage.set(ns + '-b', 2);
    await storage.set(ns + '-null', null);
    const prefixed = [...(await storage.list(ns))].sort();
    const storedNull = await storage.get(ns + '-null');
    const missing = await storage.get(ns + '-missing');
    const listedNull = prefixed.includes(ns + '-null');
    const listedMissing = prefixed.includes(ns + '-missing');
    await storage.set(persistKey, { kept: true });
    await storage.clear();
    const afterClear = await storage.list(ns);
    const persistGone = await storage.get(persistKey);
    await storage.set(persistKey, { kept: true });
    // A missing key reads as undefined, which a JSON result cannot carry.
    return { prefixed, storedNull: storedNull === undefined ? 'missing' : storedNull, missing: missing ?? null, listedNull, listedMissing, afterClear, persistGone: persistGone ?? null };
  }, namespace, persistKey);

  expect(first.prefixed).toEqual([`${namespace}-a`, `${namespace}-b`, `${namespace}-null`].sort());
  expect(first.storedNull).toBe(null);
  expect(first.listedNull).toBeTruthy();
  expect(first.listedMissing).toBeFalsy();
  expect(first.missing).toBe(null);
  expect(first.afterClear).toEqual([]);
  expect(first.persistGone).toBe(null);

  await app.nav.reset({ page: 'home' });
  await waitForCurrentPage(app, 'home', 30_000);
  const persisted = await app.logic.eval(async ({ lx }, persistKey) => await lx.storage.get(persistKey), persistKey);
  expect(persisted).toEqual({ kept: true });

  const oversized: Caught = await app.logic.eval(async ({ lx }, namespace) => {
    try {
      await lx.storage.set(namespace + '-big', 'x'.repeat(5 * 1024 * 1024 + 1));
      return { ok: true };
    } catch (error) {
      const { code, message } = error as { code?: string; message?: string };
      return { ok: false, code: code ?? '', message: String(message ?? error) };
    }
  }, namespace);
  expect(oversized.ok).toBeFalsy();
  expect(oversized.code).toBe('E_INVALID_ARG');
  const leftover = await app.logic.eval(async ({ lx }, namespace) => await lx.storage.get(namespace + '-big'), namespace);
  expect(leftover == null).toBeTruthy();
});

test("replace on write, read directories, LxFile.exists/path, and deny escaped paths", {
  id: "LOGIC-008",
  covers: ['lx.fs.write', 'lx.fs.readDir', 'lx.fs.stat', 'LxFile.exists', 'LxFile.path'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace } = bindFixture(t, "LOGIC-008");

  const result = await app.logic.eval(async ({ lx }, namespace) => {
    const files = lx.fs;
    const root = lx.fs.userCache + '/' + namespace;
    const child = root + '/child.txt';
    await files.mkdir(root, { recursive: true });
    try {
      await files.write(child, 'hi');
      await files.write(child, 'overwritten');
      let overwriteRejected = false;
      try {
        await files.write(child, 'nope', { overwrite: false });
      } catch {
        overwriteRejected = true;
      }
      const entries = await files.readDir(root);
      const file = files.file(child);
      const exists = await file.exists();
      const text = await file.text();
      const stat = await files.stat(root);
      return {
        names: entries.map((entry) => entry.name).sort(),
        childIsFile: entries.some((entry) => entry.name === 'child.txt' && entry.kind === 'file'),
        // Entries must be plain data: a class wrapper serializes to null.
        serializedIsFile: (JSON.parse(JSON.stringify(entries)) as typeof entries)
          .some((entry) => entry.name === 'child.txt' && entry.kind === 'file'),
        exists,
        path: file.path,
        text,
        dirStat: stat.kind === 'directory',
        overwriteRejected,
      };
    } finally {
      await files.remove(root, { recursive: true });
    }
  }, namespace);

  expect(result.childIsFile).toBeTruthy();
  expect(result.serializedIsFile).toBeTruthy();
  expect(result.exists).toBeTruthy();
  expect(result.path).toContain(namespace);
  expect(result.text).toBe('overwritten');
  expect(result.dirStat).toBeTruthy();
  expect(result.overwriteRejected).toBeTruthy();

  const statCaught = (path: string) => app.logic.eval(async ({ lx }, path): Promise<Caught> => {
    try {
      await lx.fs.stat(path);
      return { ok: true };
    } catch (error) {
      const { code, message } = error as { code?: string; message?: string };
      return { ok: false, code: code ?? '', message: String(message ?? error) };
    }
  }, path);
  const escaped = await statCaught('../secret');
  expect(escaped.ok).toBeFalsy();
  expect(escaped.code).toBe('E_INVALID_ARG');
  const absolute = await statCaught('C:/Windows/System32');
  expect(absolute.ok).toBeFalsy();
  expect(absolute.code).toBe('E_INVALID_ARG');
});

test('an oversized replacement or failed decoder leaves the last stored snapshot intact', {
  id: 'LOGIC-STORAGE-ATOMIC', app: SHOWCASE_APP_ID,
  covers: ['lx.storage.set', 'lx.storage.get', 'lx.storage.has', 'lx.storage.delete'],
}, async t => {
  const { app, namespace } = bindFixture(t, 'LOGIC-STORAGE-ATOMIC');
  const result = await app.logic.eval(async ({ lx }, key) => {
    const store = lx.storage;
    const value = { label: '零🚀', rows: [0, false, null, ''] };
    const code = async (op: () => Promise<unknown>) => {
      try { await op(); return 'resolved'; }
      catch (error) { return (error as { code?: string }).code ?? "unknown"; }
    };
    try {
      await store.set(key, value);
      value.rows[0] = 42;
      const write = await code(() => store.set(key, 'x'.repeat(5 * 1024 * 1024 + 1)));
      const schemaError = new Error('wrong schema');
      let propagated = false;
      try {
        await store.get(key, { decode() { throw schemaError; } });
      } catch (error) {
        propagated = error === schemaError;
      }
      let missingCalls = 0;
      const missing = await store.get(key + '-missing', { decode() { missingCalls++; return false; } });
      const snapshot = await store.get(key);
      const label = await store.get(key, { decode: raw => (raw as { label: string }).label });
      return { present: await store.has(key), write, propagated, missingCalls, absent: missing === undefined, snapshot: snapshot ?? null, label: label ?? null };
    } finally {
      await store.delete(key);
    }
  }, namespace);
  expect(result).toEqual({
    present: true, write: 'E_INVALID_ARG', propagated: true, missingCalls: 0, absent: true,
    snapshot: { label: '零🚀', rows: [0, false, null, ''] }, label: '零🚀',
  });
  expect(await app.logic.eval(({ lx }, key) => lx.storage.has(key), namespace)).toBe(false);
});

test('binary copy survives source replacement and removal without sharing bytes', {
  id: 'LOGIC-FS-BINARY', app: SHOWCASE_APP_ID,
  covers: ['lx.fs.mkdir', 'lx.fs.write', 'lx.fs.file', 'lx.fs.copy', 'lx.fs.remove', 'lx.fs.exists', 'LxFile.bytes'],
}, async t => {
  const { app, namespace } = bindFixture(t, 'LOGIC-FS-BINARY');
  const result = await app.logic.eval(async ({ lx }, key) => {
    const fs = lx.fs;
    const root = fs.userCache + '/' + key;
    const path = root + '/原件.bin';
    const copy = root + '/copy.bin';
    await fs.mkdir(root, { recursive: true });
    try {
      const bytes = new Uint8Array([9, 0, 127, 128, 255, 0, 8]);
      await fs.write(path, bytes.subarray(1, 6));
      bytes.fill(9);
      await fs.copy(path, { to: copy });
      const first = await fs.file(copy).bytes();
      first.fill(8);
      await fs.write(path, new Uint8Array([42]));
      const replacement = Array.from(await fs.file(path).bytes());
      await fs.remove(path);
      return { replacement, exists: await fs.exists(path), copy: Array.from(await fs.file(copy).bytes()) };
    } finally {
      await fs.remove(root, { recursive: true });
    }
  }, namespace);
  expect(result).toEqual({ replacement: [42], exists: false, copy: [0, 127, 128, 255, 0] });
});

test('device live values deliver the current snapshot synchronously and respect an aborted signal', {
  id: 'LOGIC-LIVE-001', app: SHOWCASE_APP_ID,
  covers: ['lx.device.hourCycle.get', 'lx.device.hourCycle.watch', 'lx.device.timeZone.get',
    'lx.device.timeZone.watch', 'lx.device.screen.get', 'lx.device.screen.watch'],
}, async t => {
  const { app } = bindFixture(t, 'LOGIC-LIVE-001');
  const result = await app.logic.eval(({ lx }) => {
    const { hourCycle, timeZone, screen } = lx.device;
    const hours: string[] = [];
    const zones: string[] = [];
    const widths: number[] = [];
    const stop = [
      hourCycle.watch(value => hours.push(value)),
      timeZone.watch(value => zones.push(value)),
      screen.watch(value => widths.push(value.width)),
    ];
    try {
      const controller = new AbortController();
      controller.abort();
      timeZone.watch(value => zones.push(value), { signal: controller.signal })();
      return { hours, zones, widths, hour: hourCycle.get(), zone: timeZone.get(), width: screen.get().width };
    } finally {
      for (const off of stop) { off(); off(); }
    }
  });
  expect(['h12', 'h23']).toContain(result.hour);
  expect(result.zone.length).toBeGreaterThan(0);
  expect(result.width).toBeGreaterThan(0);
  expect(result.hours).toEqual([result.hour]);
  expect(result.zones).toEqual([result.zone]);
  expect(result.widths).toEqual([result.width]);
});
