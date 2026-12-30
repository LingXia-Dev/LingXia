import { expect, test } from '@lingxia/test';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';
import type { TestApp } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';

test('round-trip text, empty clipboard, and typed image items', {
  id: 'LOGIC-CLIPBOARD-001',
  covers: [
    'lx.clipboard.writeText',
    'lx.clipboard.readText',
    'lx.clipboard.write',
    'lx.clipboard.read',
    'lx.clipboard.clear',
    'lx.clipboard.kinds',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'LOGIC-CLIPBOARD-001');
  const marker = `lx-clipboard-${namespace}`;
  if (await runtimePlatform(app) === 'harmony') {
    await expectHarmonyReadsDenied(app, marker, namespace);
    return;
  }

  const result = await app.logic.eval(async ({ lx }, namespace, marker) => {
    const files = lx.fs;
    const root = lx.fs.userCache + '/' + namespace;
    const fixture = root + '/clipboard.png';
    const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
    await files.mkdir(root, { recursive: true });
    try {
      await lx.clipboard.writeText(marker);
      const written = await lx.clipboard.readText();
      const afterWrite = await lx.clipboard.kinds();
      const typed = await lx.clipboard.read({ kind: 'text' });
      const all = await lx.clipboard.read();

      await lx.clipboard.write({ kind: 'text', text: '' });
      const emptyString = await lx.clipboard.readText();

      await files.write(fixture, png, { encoding: 'base64' });
      await lx.clipboard.write({ kind: 'image', path: fixture });
      const imageTypes = await lx.clipboard.kinds();
      const imageRead = await lx.clipboard.read({ kind: 'image' });
      const imageItem = imageRead.status === 'ok' ? imageRead.items.find((item) => item.kind === 'image') : null;
      const imageInfo = imageItem?.kind === 'image'
        ? await lx.media.imageInfo(imageItem.path)
        : null;

      await lx.clipboard.clear();
      const afterClear = await lx.clipboard.readText();
      const emptyText = await lx.clipboard.read({ kind: 'text' });
      const emptyRead = await lx.clipboard.read();
      const emptyTypes = await lx.clipboard.kinds();

      return {
        writtenCanceled: (written.status === 'canceled'),
        writtenEmpty: (written.status === 'canceled') ? null : written.text === undefined,
        writtenText: written.status !== 'canceled' ? written.text ?? null : null,
        afterWriteTypes: afterWrite,
        allText: all.status === 'ok' ? all.items.find(item => item.kind === 'text')?.text ?? null : null,
        typedEmpty: (typed.status === 'canceled') ? true : typed.items.length === 0,
        typedText: typed.status !== 'canceled'
          ? typed.items.find((item) => item.kind === 'text')?.text ?? null
          : null,
        emptyStringEmpty: (emptyString.status === 'canceled') ? null : emptyString.text === undefined,
        emptyStringText: emptyString.status !== 'canceled' ? emptyString.text ?? null : null,
        imageTypes,
        imageEmpty: (imageRead.status === 'canceled') ? true : imageRead.items.length === 0,
        imageWidth: imageInfo && imageInfo.width,
        imageHeight: imageInfo && imageInfo.height,
        afterClearEmpty: (afterClear.status === 'canceled') ? null : afterClear.text === undefined,
        emptyRead: emptyRead.status === 'ok' && emptyRead.items.length === 0,
        emptyText: emptyText.status === 'ok' && emptyText.items.length === 0,
        emptyTypes,
      };
    } finally {
      await files.remove(root, { recursive: true }).catch(() => {});
    }
  }, namespace, marker);

  expect(result.writtenCanceled).toBe(false);
  expect(result.writtenEmpty).toBe(false);
  expect(result.writtenText).toBe(marker);
  expect(result.afterWriteTypes).toContain('text');
  expect(result.typedEmpty).toBe(false);
  expect(result.typedText).toBe(marker);
  expect(result.allText).toBe(marker);
  expect(result.emptyStringEmpty).toBe(false);
  expect(result.emptyStringText).toBe('');
  expect(result.imageTypes).toContain('image');
  expect(result.imageEmpty).toBe(false);
  expect(result.imageWidth).toBe(1);
  expect(result.imageHeight).toBe(1);
  expect(result.afterClearEmpty).toBe(true);
  expect(result.emptyRead).toBe(true);
  expect(result.emptyText).toBe(true);
  expect(result.emptyTypes).toEqual([]);
});

/**
 * HarmonyOS reads need `ohos.permission.READ_PASTEBOARD`, an ACL permission an
 * ordinary app — Showcase included — does not hold. Everything that needs no
 * permission still works, and a read is a clear permission rejection rather
 * than an empty clipboard, even while the permission-free peek sees text.
 */
async function expectHarmonyReadsDenied(
  app: TestApp,
  marker: string,
  namespace: string,
): Promise<void> {
  const result = await app.logic.eval(async ({ lx }, namespace, marker) => {
    const files = lx.fs;
    const root = lx.fs.userCache + '/' + namespace;
    const fixture = root + '/clipboard.png';
    const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
    const rejection = async (call: () => Promise<unknown>) => {
      try {
        await call();
        return 'resolved';
      } catch (error) {
        const failure = error as { code?: string; data?: { code?: string } } | null;
        return String(failure?.code ?? failure?.data?.code ?? error);
      }
    };
    await files.mkdir(root, { recursive: true });
    try {
      await lx.clipboard.writeText(marker);
      const textTypes = await lx.clipboard.kinds();
      const readText = await rejection(() => lx.clipboard.readText());
      const read = await rejection(() => lx.clipboard.read({ kind: 'text' }));
      const readAll = await rejection(() => lx.clipboard.read());

      await files.write(fixture, png, { encoding: 'base64' });
      await lx.clipboard.write({ kind: 'image', path: fixture });
      const imageTypes = await lx.clipboard.kinds();
      const readImage = await rejection(() => lx.clipboard.read({ kind: 'image' }));

      await lx.clipboard.clear();
      const afterClear = await lx.clipboard.readText();
      const emptyText = await lx.clipboard.read({ kind: 'text' });
      const emptyRead = await lx.clipboard.read();
      const emptyTypes = await lx.clipboard.kinds();
      return {
        textTypes,
        readText,
        read,
        readAll,
        imageTypes,
        readImage,
        afterClearEmpty: (afterClear.status === 'canceled') ? null : afterClear.text === undefined,
        emptyRead: emptyRead.status === 'ok' && emptyRead.items.length === 0,
        emptyText: emptyText.status === 'ok' && emptyText.items.length === 0,
        emptyTypes,
      };
    } finally {
      await files.remove(root, { recursive: true }).catch(() => {});
    }
  }, namespace, marker);

  expect(result.textTypes).toContain('text');
  expect(result.readText).toBe('E_PERMISSION_DENIED');
  expect(result.read).toBe('E_PERMISSION_DENIED');
  expect(result.readAll).toBe('E_PERMISSION_DENIED');
  expect(result.imageTypes).toContain('image');
  expect(result.readImage).toBe('E_PERMISSION_DENIED');
  // An empty clipboard is answered before any read, so it needs no permission.
  expect(result.afterClearEmpty).toBe(true);
  expect(result.emptyRead).toBe(true);
  expect(result.emptyText).toBe(true);
  expect(result.emptyTypes).toEqual([]);
}
