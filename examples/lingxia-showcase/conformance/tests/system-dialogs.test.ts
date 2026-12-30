// The Android operator owns UiAutomation through run end. Discover these after
// the device fixture specs, which need exclusive access for hierarchy dumps.
import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

// The call returns once the operator has driven the real picker; on HarmonyOS each tap re-proves
// ownership with layout dumps of a second or two.
const DRIVEN = { timeout: 25_000 };

// The suggested-name save needs no typing, so the same spec runs on Android and HarmonyOS. The
// attempt's end deletes the saved document and forgets the handle.
test('a shown save gives a real grant the app reads and writes', {
  id: 'SYSUI-001',
  covers: ['lx.pick.saveFile', 'FileHandle.readText', 'FileHandle.write'],
  app: SHOWCASE_APP_ID,
  requires: { systemDialogs: true },
}, async (t) => {
  // A fresh name: saving over an existing file makes the picker pick another. `crypto.randomUUID`
  // is not in the test context.
  const name = `灵霞测试-${Math.random().toString(36).slice(2, 10)}.md`;
  await t.app.system.answer('pick.saveFile', {}, { shown: true });
  const saved = await t.app.logic.eval(DRIVEN, async ({ lx }, name, data) => {
    const result = await lx.pick.saveFile({ suggestedName: name, data });
    return result.status === 'ok'
      ? { status: result.status, id: result.file.id, name: result.file.name }
      : { status: result.status };
  }, name, '# 真实授权\n');
  expect(saved).toEqual(expect.objectContaining({ status: 'ok', name }));
  if (saved.status !== 'ok') return;

  const after = await t.app.logic.eval(async ({ lx }, id) => {
    const handle = await lx.fs.handle(id);
    const before = await handle.readText();
    const written = await handle.write('写入 after\n', { baseVersion: before.version });
    return { persisted: handle.persisted, before: before.text, outcome: written.outcome, after: (await handle.readText()).text };
  }, saved.id);
  expect(after).toEqual({ persisted: true, before: '# 真实授权\n', outcome: 'saved', after: '写入 after\n' });
});

// The picker lists titles, not ids: the operator opens Downloads and picks the fixture only when it
// is the one document of its name there.
test('a shown open picks the fixture and gives a handle the app reads and writes', {
  id: 'SYSUI-002',
  covers: ['lx.pick.file', 'FileHandle.readText', 'FileHandle.write'],
  app: SHOWCASE_APP_ID,
  requires: { systemDialogs: true },
}, async (t) => {
  const name = `灵霞打开-${Math.random().toString(36).slice(2, 10)}.md`;
  const doc = await t.app.system.documents.create(name, '# 夹具\n');
  await t.app.system.answer('pick.file.readwrite', { files: [doc] }, { shown: true });
  const opened = await t.app.logic.eval(DRIVEN, async ({ lx }) => {
    const result = await lx.pick.file({ mode: 'readwrite' });
    if (result.status !== 'ok') return { status: result.status };
    const handle = result.file;
    const before = await handle.readText();
    const written = await handle.write('写入 opened\n', { baseVersion: before.version });
    return {
      status: result.status,
      name: handle.name,
      persisted: handle.persisted,
      before: before.text,
      outcome: written.outcome,
      after: (await handle.readText()).text,
      // The fixture goes with the attempt; the app forgets its handle.
      forgot: await handle.forget().then(() => true),
    };
  });
  expect(opened).toEqual({
    // The operator may give the fixture its own unguessable name.
    status: 'ok', name: doc.name, persisted: true, before: '# 夹具\n', outcome: 'saved', after: '写入 opened\n', forgot: true,
  });
});
