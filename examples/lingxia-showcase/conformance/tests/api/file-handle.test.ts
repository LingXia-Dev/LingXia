import { expect, test, type Fixture, type TestApp } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';


interface HandleFixture {
  app: TestApp;
  namespace: string;
  /** The fixture's folder as a managed path, for `lx.fs` from Logic. */
  dir: string;
  /** The same folder as the host sees it, for a booked dialog answer. */
  nativeDir: string;
  /** Handle ids to forget when the spec ends. */
  owned: Set<string>;
}

// The file sits in the app's userdata, so Logic can change it behind the handle's back, and the
// booked answer names it by the native path the dialog would have returned.
async function fixture(t: Fixture, id: string): Promise<HandleFixture> {
  const { app, namespace, defer } = bindFixture(t, id);
  const { dataDir } = await app.info();
  const dir = `lx://userdata/${namespace}`;
  const owned = new Set<string>();
  await app.logic.eval(({ lx }, dir) => lx.fs.mkdir(dir, { recursive: true }), dir);
  defer(async () => {
    await app.logic.eval(async ({ lx }, ids, dir) => {
      for (const id of ids) await (await lx.fs.handle(id).catch(() => null))?.forget();
      await lx.fs.remove(dir, { recursive: true }).catch(() => undefined);
    }, [...owned], dir);
  });
  return { app, namespace, dir, nativeDir: `${dataDir.replace(/[\\/]+$/, '')}/${namespace}`, owned };
}

/** `lx.pick.saveFile` answered with `name` in the fixture's folder, holding `data`. */
async function saveFile(f: HandleFixture, name: string, data: string) {
  await f.app.system.answer('pick.saveFile', { files: [`${f.nativeDir}/${name}`] });
  const saved = await f.app.logic.eval(async ({ lx }, name, data) => {
    const result = await lx.pick.saveFile({ suggestedName: name, data });
    if (result.status !== 'ok') return { status: result.status } as const;
    const { id, name: fileName, type } = result.file;
    return { status: result.status, id, name: fileName, type, version: result.version } as const;
  }, name, data);
  if (saved.status !== 'ok') throw new Error(`booked saveFile answered ${saved.status}`);
  f.owned.add(saved.id);
  return saved;
}

test('a saved file is a handle the app lists first and finds by id', {
  id: 'FS-HANDLE-001',
  covers: ['lx.pick.saveFile', 'lx.fs.handles', 'lx.fs.handle', 'FileHandle.readText'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const f = await fixture(t, 'FS-HANDLE-001');
  const saved = await saveFile(f, 'notes.md', '# Notes\n');
  expect(saved.name).toBe('notes.md');
  expect(saved.type).toBe('text/markdown');
  expect(typeof saved.version).toBe('string');

  const found = await f.app.logic.eval(async ({ lx }, id) => {
    const listed = await lx.fs.handles();
    const handle = await lx.fs.handle(id);
    const read = await handle.readText();
    return {
      first: listed[0]?.id ?? null,
      listedOnce: listed.filter((h) => h.id === id).length,
      id: handle.id,
      name: handle.name,
      text: read.text,
      version: read.version,
    };
  }, saved.id);
  expect(found).toEqual({
    first: saved.id,
    listedOnce: 1,
    id: saved.id,
    name: 'notes.md',
    text: '# Notes\n',
    version: saved.version,
  });
});

test('write, stat and readText agree on the version, and a stale write conflicts', {
  id: 'FS-HANDLE-002',
  covers: ['FileHandle.write', 'FileHandle.stat', 'FileHandle.readText'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const f = await fixture(t, 'FS-HANDLE-002');
  const saved = await saveFile(f, 'draft.md', 'v0');

  const result = await f.app.logic.eval(async ({ lx }, id, v0) => {
    const handle = await lx.fs.handle(id);
    const first = await handle.write('first', { baseVersion: v0 });
    const stat = await handle.stat();
    const read = await handle.readText();
    const stale = await handle.write('stale', { baseVersion: v0 });
    const afterStale = await handle.readText();
    const forced = await handle.write('forced', { overwrite: true });
    const afterForced = await handle.readText();
    return { first, stat, read, stale, afterStale, forced, afterForced };
  }, saved.id, saved.version);

  expect(result.first.outcome).toBe('saved');
  expect(result.first.version).not.toBe(saved.version);
  expect(result.stat.version).toBe(result.first.version);
  expect(result.stat.size).toBe(5);
  expect(result.stat.name).toBe('draft.md');
  expect(result.read).toEqual({ text: 'first', version: result.first.version, writable: true });

  // The conflict names the version on disk and leaves the content alone.
  expect(result.stale).toEqual({ outcome: 'conflict', version: result.first.version });
  expect(result.afterStale).toEqual(result.read);

  expect(result.forced.outcome).toBe('saved');
  expect(result.forced.version).not.toBe(result.first.version);
  expect(result.afterForced).toEqual({ text: 'forced', version: result.forced.version, writable: true });
});

test('writes in one timestamp tick get their own versions, whatever their sizes', {
  id: 'FS-HANDLE-003',
  covers: ['FileHandle.write', 'FileHandle.readText'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const f = await fixture(t, 'FS-HANDLE-003');
  const saved = await saveFile(f, 'tick.md', '');

  // One eval, no awaits in between beyond the writes, so each run lands within one second: on a
  // whole-second mtime only the content tells these versions apart.
  const result = await f.app.logic.eval(async ({ lx }, id, v0) => {
    const handle = await lx.fs.handle(id);
    const same1 = await handle.write('aaaaa', { baseVersion: v0 });
    const same2 = await handle.write('bbbbb', { baseVersion: same1.version });
    const sameStale = await handle.write('ccccc', { baseVersion: same1.version });
    const sameText = (await handle.readText()).text;

    const sized1 = await handle.write('ddddd', { baseVersion: same2.version });
    const sized2 = await handle.write('eeeeee', { baseVersion: sized1.version });
    const sized3 = await handle.write('fffff', { baseVersion: sized2.version });
    const sizedStale = await handle.write('ggggg', { baseVersion: sized1.version });
    const sizedText = (await handle.readText()).text;
    return { same1, same2, sameStale, sameText, sized1, sized2, sized3, sizedStale, sizedText };
  }, saved.id, saved.version);

  // Same size, back to back.
  expect([result.same1.outcome, result.same2.outcome]).toEqual(['saved', 'saved']);
  expect(result.same2.version).not.toBe(result.same1.version);
  expect(result.sameStale).toEqual({ outcome: 'conflict', version: result.same2.version });
  expect(result.sameText).toBe('bbbbb');

  // 5, 6, then 5 bytes: returning to the first size does not bring back the first version.
  expect([result.sized1.outcome, result.sized2.outcome, result.sized3.outcome]).toEqual(['saved', 'saved', 'saved']);
  expect(new Set([result.sized1.version, result.sized2.version, result.sized3.version]).size).toBe(3);
  expect(result.sizedStale).toEqual({ outcome: 'conflict', version: result.sized3.version });
  expect(result.sizedText).toBe('fffff');
});

test('picking a file the app already holds returns its handle', {
  id: 'FS-HANDLE-004',
  covers: ['lx.pick.file', 'lx.fs.handles'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const f = await fixture(t, 'FS-HANDLE-004');
  const saved = await saveFile(f, 'shared.md', 'shared');
  const other = await saveFile(f, 'other.md', 'other');

  const pick = (name: string) => f.app.system.answer('pick.file.readwrite', { files: [`${f.nativeDir}/${name}`] })
    .then(() => f.app.logic.eval(async ({ lx }) => {
      const before = (await lx.fs.handles()).length;
      const result = await lx.pick.file({ mode: 'readwrite' });
      if (result.status !== 'ok') return { status: result.status } as const;
      const listed = await lx.fs.handles();
      return {
        status: result.status,
        id: result.file.id,
        name: result.file.name,
        grew: listed.length - before,
        first: listed[0]?.id ?? null,
      } as const;
    }));

  // The re-pick is a use: the handle moves to the front without a second entry.
  expect(await pick('shared.md')).toEqual({ status: 'ok', id: saved.id, name: 'shared.md', grew: 0, first: saved.id });
  expect(await pick('other.md')).toEqual({ status: 'ok', id: other.id, name: 'other.md', grew: 0, first: other.id });
});

test('a forgotten handle is gone for good and its file stays', {
  id: 'FS-HANDLE-005',
  covers: ['FileHandle.forget', 'lx.fs.handle', 'lx.fs.handles'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const f = await fixture(t, 'FS-HANDLE-005');
  const saved = await saveFile(f, 'gone.md', 'kept');

  const result = await f.app.logic.eval(async ({ lx }, id, dir) => {
    const failure = async (operation: () => Promise<unknown>) => {
      try {
        await operation();
        return null;
      } catch (error) {
        const { code, reason } = error as { code?: string; reason?: string };
        return { code: code ?? null, reason: reason ?? null };
      }
    };
    const handle = await lx.fs.handle(id);
    await handle.forget();
    return {
      again: await failure(() => handle.forget()),
      lookup: await failure(() => lx.fs.handle(id)),
      stat: await failure(() => handle.stat()),
      readText: await failure(() => handle.readText()),
      write: await failure(() => handle.write('x', { overwrite: true })),
      listed: (await lx.fs.handles()).some((h) => h.id === id),
      file: await lx.fs.file(`${dir}/gone.md`).text(),
    };
  }, saved.id, f.dir);
  f.owned.delete(saved.id);

  const forgotten = { code: 'E_NOT_FOUND', reason: 'handleForgotten' };
  expect(result).toEqual({
    again: null,
    lookup: forgotten,
    stat: forgotten,
    readText: forgotten,
    write: forgotten,
    listed: false,
    file: 'kept',
  });
});

test('a handle whose file was removed reports it missing and stays listed', {
  id: 'FS-HANDLE-006',
  covers: ['FileHandle.stat', 'FileHandle.readText', 'lx.fs.handle', 'lx.fs.handles'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const f = await fixture(t, 'FS-HANDLE-006');
  const saved = await saveFile(f, 'removed.md', 'soon gone');

  const result = await f.app.logic.eval(async ({ lx }, id, dir) => {
    const failure = async (operation: () => Promise<unknown>) => {
      try {
        await operation();
        return null;
      } catch (error) {
        const { code, reason } = error as { code?: string; reason?: string };
        return { code: code ?? null, reason: reason ?? null };
      }
    };
    await lx.fs.remove(`${dir}/removed.md`);
    const handle = await lx.fs.handle(id);
    return {
      stat: await failure(() => handle.stat()),
      readText: await failure(() => handle.readText()),
      lookup: await failure(() => lx.fs.handle(id)),
      listed: (await lx.fs.handles()).some((h) => h.id === id),
    };
  }, saved.id, f.dir);

  // Missing, not forgotten: the handle outlives its file so the app can say what happened.
  expect(result.stat?.code).toBe('E_NOT_FOUND');
  expect(result.stat?.reason).not.toBe('handleForgotten');
  expect(result.readText?.code).toBe('E_NOT_FOUND');
  expect(result.readText?.reason).not.toBe('handleForgotten');
  expect(result.lookup).toBe(null);
  expect(result.listed).toBe(true);
});

test('multiple picks preserve selection order, names and bytes across a canceled request', {
  id: 'FS-PICK-MULTIPLE', app: SHOWCASE_APP_ID,
  covers: ['lx.pick.files', 'lx.fs.file', 'LxFile.bytes'],
}, async t => {
  const f = await fixture(t, 'FS-PICK-MULTIPLE');
  await f.app.logic.eval(async ({ lx }, dir) => {
    await lx.fs.write(dir + '/a.bin', new Uint8Array([0, 255]));
    // The managed path is a URI. The chooser below returns the native filename.
    await lx.fs.write(dir + '/' + encodeURIComponent('z 文件.bin'), new Uint8Array([128, 0, 42]));
  }, f.dir);
  // Both read-only APIs use the same platform call. Check the multiple flag
  // separately so that a booked answer cannot conceal a single-file request.
  await f.app.system.answer('pick.file', { cancel: true });
  expect(await f.app.logic.eval(async ({ lx }) => (await lx.pick.files()).status)).toBe('canceled');
  await f.app.system.answer('pick.file', { files: [f.nativeDir + '/z 文件.bin', f.nativeDir + '/a.bin'] });
  const picked = await f.app.logic.eval(async ({ lx }) => {
    const result = await lx.pick.files();
    if (result.status !== 'ok') throw new Error('second pick canceled');
    return Promise.all(result.files.map(async file => ({
      name: file.name, size: file.size, bytes: Array.from(await lx.fs.file(file.path).bytes()),
    })));
  });
  expect(picked).toEqual([
    { name: 'z 文件.bin', size: 3, bytes: [128, 0, 42] },
    { name: 'a.bin', size: 2, bytes: [0, 255] },
  ]);
  const calls = (await f.app.system.requests()).filter(c => c.kind === 'pick.file');
  expect(calls.map(c => c.request.multiple)).toEqual([true, true]);
});

test('booked file, library and camera choices return the selected image bytes in order', {
  id: 'FS-PICK-IMAGES', app: SHOWCASE_APP_ID,
  covers: ['lx.pick.file', 'lx.pick.media', 'lx.pick.capture', 'lx.fs.file', 'LxFile.bytes'],
}, async t => {
  const f = await fixture(t, 'FS-PICK-IMAGES');
  const images = [
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC',
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  ];
  const { expected, camera } = await f.app.logic.eval(async ({ lx }, dir, images) => {
    const expected = [];
    for (const [index, image] of images.entries()) {
      const path = dir + '/' + index + '.png';
      await lx.fs.write(path, image, { encoding: 'base64' });
      const bytes = Array.from(await lx.fs.file(path).bytes());
      expected.push({ bytes, type: 'image/png', size: bytes.length });
    }
    return { expected, camera: lx.supports('pick.camera') };
  }, f.dir, images);
  const paths = images.map((_, index) => f.nativeDir + '/' + index + '.png');
  await f.app.system.answer('pick.file', { files: [paths[0]] });
  await f.app.system.answer('pick.media', { files: [paths[1], paths[0]] });
  if (camera) await f.app.system.answer('pick.capture', { files: [paths[1]] });
  const actual = await f.app.logic.eval(async ({ lx }) => {
    const read = async (file: { path: string; size: number; type: string }) => ({
      bytes: Array.from(await lx.fs.file(file.path).bytes()), type: file.type, size: file.size,
    });
    const single = await lx.pick.file();
    const library = await lx.pick.media({ kinds: ['image'], limit: 2 });
    if (single.status !== 'ok' || library.status !== 'ok') throw Error('booked image selection canceled');
    const files = await Promise.all(library.files.map(read));
    const capture = await lx.pick.capture({ kind: 'image' }).then(
      async result => result.status === 'ok' ? read(result.file) : 'canceled',
      error => error.code,
    );
    return { single: await read(single.file), files, capture };
  });
  expect(actual.single).toEqual(expected[0]);
  expect(actual.files).toEqual([expected[1], expected[0]]);
  expect(actual.capture).toEqual(camera ? expected[1] : 'E_NOT_SUPPORTED');
  const calls = await f.app.system.requests();
  expect(calls.map(c => c.kind)).toEqual(camera ? ['pick.file', 'pick.media', 'pick.capture'] : ['pick.file', 'pick.media']);
  expect(calls[0].request.multiple).toBe(false);
});
