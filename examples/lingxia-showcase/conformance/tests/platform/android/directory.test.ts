import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { androidDevice, type AndroidNode } from '@lingxia/test/showcase/helpers/android-device.js';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';

const args = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
test.configure({ skip: args.platform === 'android' ? undefined : 'Android only' });

test('the Android directory chooser returns the selected child and readable bytes', {
  id: 'ANDROID-PICK-DIRECTORY-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  covers: ['lx.pick.directory', 'lx.fs.file', 'LxFile.bytes'],
  requires: { args: ['androidDevice'] }, reason: 'requires Android native input', timeout: 60000,
}, async t => {
  const id = 'ANDROID-PICK-DIRECTORY-001';
  const { app, namespace, defer } = bindFixture(t, id);
  const device = androidDevice(t);
  const dir = 'lx://userdata/' + namespace;
  const done = (n: AndroidNode) => /^(done|完成)$/i.test(n.text || n.description);
  const child = 'Selected folder';
  const marker = 'Inside selection';
  defer(async () => {
    // Back navigates from the child to the chooser root, then dismisses it.
    for (let i = 0; i < 2; i++) {
      const nodes = await device.nodes();
      if (!nodes.some(done) || !nodes.some(n => n.text === child || n.text === marker)) break;
      await device.key('back');
    }
    await app.logic.eval(async ({ lx }, dir, key) => {
      delete (globalThis as Record<string, unknown>)[key];
      await lx.fs.remove(dir, { recursive: true });
    }, dir, namespace);
  });
  await app.logic.eval(async ({ lx }, dir, key, child, marker) => {
    const selected = dir + '/' + encodeURIComponent(child);
    await lx.fs.mkdir(selected + '/' + encodeURIComponent(marker), { recursive: true });
    await lx.fs.write(selected + '/sample.bin', new Uint8Array([255, 0, 42]));
    // The chooser is a separate Activity. Let the test drive it before reading the result.
    const state = globalThis as Record<string, unknown>;
    void lx.pick.directory({ startIn: dir }).then(async result => {
      if (result.status !== 'ok') return result.status;
      const { name, path } = result.directory;
      return { name, bytes: Array.from(await lx.fs.file(path + '/sample.bin').bytes()) };
    }).then(value => { state[key] = value; }, error => { state[key] = String(error); });
  }, dir, namespace, child, marker);
  await device.tapText(child);
  const inside = await t.waitFor(device.nodes, {
    until: nodes => nodes.some(n => n.text === marker) && nodes.some(done), timeout: 15000,
  });
  await device.tap(inside.find(done)!);
  await expect.poll(() => app.logic.eval((_, key) => (globalThis as Record<string, unknown>)[key] ?? null, namespace),
    { timeout: 15000 }).toEqual({ name: child, bytes: [255, 0, 42] });
});
