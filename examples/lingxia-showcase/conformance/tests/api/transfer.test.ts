import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { bindFixture, type Caught } from '@lingxia/test/showcase/helpers/poll.js';


/**
 * The fixture server is started outside the runtime (see tests/harness). With
 * no `--arg httpBase=…` these register as pending with the reason, rather than
 * vanishing from the report as if transfer were covered.
 */
const httpBase = (globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {}).httpBase;
test.configure({ skip: httpBase ? undefined : 'needs --arg httpBase' });
const pending = {
  reason: 'needs the HTTP fixture: node tests/harness/http-fixture.mjs, then --arg httpBase=<url>',
};

test('download a body and read the bytes back out of the sandbox', {
  id: 'TRANSFER-DOWNLOAD-001',
  covers: ['lx.network.download', 'DownloadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-DOWNLOAD-001');

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, sourceUrl) => {
    const task = lx.network.download(sourceUrl);
    const awaited = await task.result;
    // task.result settles once, so a second await observes that same
    // transfer rather than starting or re-reporting another one.
    const reawaited = await task.result;
    const stat = await lx.fs.stat(awaited.path);
    const bytes = await lx.fs.file(awaited.path).bytes();
    return {
      byteLength: bytes.length,
      // The HTTP fixture emits a repeating 251-byte sequence.
      firstMismatch: bytes.findIndex((value, index) => value !== index % 251),
      awaitedSize: awaited.size,
      reawaitedSize: reawaited.size,
      sameUri: reawaited.path === awaited.path,
      onDisk: stat.size,
      managed: awaited.path.startsWith('lx://'),
    };
  }, `${httpBase}/file/a.bin?size=4096`);

  expect(result.awaitedSize).toBe(4096);
  expect(result.reawaitedSize).toBe(4096);
  expect(result.sameUri).toBeTruthy();
  // A download the lxapp cannot read back is not a download.
  expect(result.onDisk).toBe(4096);
  expect(result.byteLength).toBe(4096);
  expect(result.firstMismatch).toBe(-1);
  expect(result.managed).toBeTruthy();
});

test('abort an in-flight download and reject with E_ABORT', {
  id: 'TRANSFER-ABORT-001',
  covers: ['DownloadTask.cancel'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-ABORT-001');

  const outcome = await app.logic.eval(async ({ lx }, slowUrl): Promise<Caught> => {
    try {
      const task = lx.network.download(slowUrl);
      setTimeout(() => task.cancel(), 300);
      const value = await task.result;
      return { ok: true, value };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  }, `${httpBase}/slow?size=400000&chunks=40&delayMs=100`);

  expect(outcome.ok).toBeFalsy();
  expect(outcome.code).toBe('E_ABORT');
});

test('stream monotonic download progress across pause and resume', {
  id: 'TRANSFER-PROGRESS-001',
  covers: ['DownloadTask.pause', 'DownloadTask.resume', 'DownloadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'TRANSFER-PROGRESS-001');
  const trace = encodeURIComponent(namespace + '-' + Date.now());

  const outcome = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, slowUrl): Promise<Caught> => {
    try {
      const task = lx.network.download(slowUrl);
      const events: { loaded: number; total: number | null; fraction: number | null }[] = [];
      let pausedAt = -1;
      const iterator = task[Symbol.asyncIterator]();
      let next = iterator.next();
      let pausedQuiet = false;
      for (;;) {
        const step = await next;
        if (step.done) {
          const waited = await task.result;
          const bytes = await lx.fs.file(waited.path).bytes();
          const mismatch = bytes.findIndex((byte, index) => byte !== index % 251);
          return { ok: true, value: { events, pausedAt, pausedQuiet, returnedSize: step.value.size,
            waitedSize: waited.size, length: bytes.length, mismatch } };
        }
        events.push({ loaded: step.value.loaded, total: step.value.total ?? null, fraction: step.value.fraction ?? null });
        if (pausedAt < 0 && step.value.loaded > 0 && step.value.fraction !== 1) {
          pausedAt = events.length;
          await task.pause();
          // Keep a read outstanding for ten fixture chunks. A no-op pause
          // would deliver progress (or the final result) during this window.
          next = iterator.next();
          try {
            pausedQuiet = await Promise.race([
              next.then(() => false),
              task.result.then(() => false),
              new Promise<boolean>(resolve => setTimeout(() => resolve(true), 600)),
            ]);
          } finally {
            await task.resume();
          }
        } else {
          next = iterator.next();
        }
      }
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  }, `${httpBase}/slow.bin?size=1200000&chunks=40&delayMs=60&trace=${trace}`);
  if (!outcome.ok) {
    throw new Error(`download progress failed: ${JSON.stringify(outcome)}`);
  }
  const result = outcome.value as {
    events: Array<{ loaded: number; total: number | null; fraction: number | null }>;
    pausedAt: number;
    pausedQuiet: boolean;
    length: number;
    mismatch: number;
    returnedSize: number;
    waitedSize: number;
  };

  // Progress keeps flowing after a pause and resume, and never goes backwards.
  expect(result.pausedAt).toBeGreaterThan(0);
  const resumed = await fetch(`${httpBase}/resume-offset?trace=${trace}`);
  expect(resumed.status).toBe(200);
  const offset = await resumed.json() as number;
  expect(offset, 'resume requested the remaining bytes').toBeGreaterThan(0);
  expect(offset).toBeLessThan(result.waitedSize);
  expect(result.pausedQuiet).toBe(true);
  expect(result.length).toBe(1_200_000);
  expect(result.mismatch).toBe(-1);
  expect(result.events.length).toBeGreaterThan(result.pausedAt + 1);
  expect(result.events.slice(result.pausedAt).some(event => event.loaded > result.events[result.pausedAt - 1].loaded)).toBe(true);
  expect(result.events.every((event, index) =>
    index === 0 || event.loaded >= result.events[index - 1].loaded)).toBeTruthy();
  expect(result.events.every((event) => event.total === 1_200_000)).toBeTruthy();
  expect(result.events.every((event) => event.fraction !== null && event.fraction >= 0 && event.fraction <= 1)).toBeTruthy();
  expect(result.events[result.events.length - 1].fraction).toBe(1);

  // The iteration returns the result the task resolves with.
  expect(result.returnedSize).toBe(1_200_000);
  expect(result.waitedSize).toBe(1_200_000);
});

test('leaving download iteration early cancels the transfer', {
  id: 'TRANSFER-RETURN-001',
  covers: ['DownloadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'TRANSFER-RETURN-001');

  // A page stream that does `return yield* task` closes it the same way when its View cancels.
  const result = await app.logic.eval(async ({ lx }, slowUrl) => {
    const task = lx.network.download(slowUrl);
    const iterator = task[Symbol.asyncIterator]();
    const first = await iterator.next();
    const returned = await iterator.return!();
    const caught = await task.result.then(
      () => 'resolved',
      (error: { code?: string } | null) => String(error?.code || error),
    );
    return { firstLoaded: first.done ? null : first.value.loaded, returnedDone: returned.done ?? false, caught };
  }, `${httpBase}/slow.bin?size=1310720&chunks=40&delayMs=60&case=${encodeURIComponent(namespace)}`);

  expect(typeof result.firstLoaded).toBe('number');
  expect(result.returnedDone).toBeTruthy();
  expect(result.caught).toBe('E_ABORT');
});

test('cancel a download through its promise helpers', {
  id: 'TRANSFER-CANCEL-001',
  covers: ['DownloadTask.cancel', 'DownloadTask.result', 'DownloadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'TRANSFER-CANCEL-001');

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, slowUrl) => {
    const task = lx.network.download(slowUrl);
    let finallyCount = 0;
    const finalized = task.result.finally(() => { finallyCount += 1; }).catch(() => undefined);
    setTimeout(() => task.cancel(), 300);
    const caught = await task.result.then(
      () => ({ code: '', message: 'resolved' }),
      (error: { code?: string; message?: string } | null) => ({
        code: String(error?.code || ''),
        message: String(error?.message || error),
      }),
    );
    await finalized;
    return { caught, finallyCount };
  }, `${httpBase}/slow.bin?size=400000&chunks=40&delayMs=100&case=${encodeURIComponent(namespace)}`);

  expect(result.caught.code).toBe('E_ABORT');
  expect(result.caught.message).toContain('canceled');
  expect(result.finallyCount).toBe(1);
});

test('report the server status a failed download saw', {
  id: 'TRANSFER-STATUS-001',
  covers: ['lx.network.download'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-STATUS-001');

  for (const status of [404, 500, 503]) {
    await t.step(`http ${status}`, async () => {
      const outcome = await app.logic.eval(async ({ lx }, statusUrl, status): Promise<Caught> => {
        try {
          const value = await lx.network.download(`${statusUrl}${status}`).result;
          return { ok: true, value };
        } catch (error) {
          const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
          return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
        }
      }, `${httpBase}/status?code=`, status);
      expect(outcome.ok).toBeFalsy();
      expect(outcome.code).toBe('E_NETWORK');
      // The status has to reach the caller, or a 404 is indistinguishable
      // from a dropped connection.
      expect((outcome.data as { status?: number } | null)?.status).toBe(status);
    });
  }
});

test('upload a managed file as multipart and read the server echo', {
  id: 'TRANSFER-UPLOAD-001',
  covers: ['lx.network.upload', 'UploadTask.result', 'UploadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-001');

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, sourceUrl, uploadUrl) => {
    const source = await lx.network.download(sourceUrl).result;
    const response = await lx.network.upload(uploadUrl, {
      path: source.path,
      field: 'asset',
      fileName: 'up.bin',
      fields: { note: 'spec' },
      headers: { 'x-lx-test': 'echo' },
    }).result;
    return { status: response.status, ok: response.ok, echo: await response.json<Record<string, any>>() };
  }, `${httpBase}/file/up.bin?size=1024`, `${httpBase}/upload`);

  expect(result.status).toBe(200);
  expect(result.ok).toBeTruthy();
  expect(result.echo.ok).toBeTruthy();
  // Every option the caller passed has to survive the multipart envelope.
  expect(result.echo.file.field).toBe('asset');
  expect(result.echo.file.filename).toBe('up.bin');
  expect(result.echo.file.bytes).toBe(1024);
  expect(result.echo.fields).toEqual({ note: 'spec' });
  expect(result.echo.headerEcho).toBe('echo');
});

test('keep the multipart envelope intact whatever the caller heads', {
  id: 'TRANSFER-UPLOAD-002',
  covers: ['lx.network.upload'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-002');

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, sourceUrl, uploadUrl) => {
    const source = await lx.network.download(sourceUrl).result;
    // Content-Type carries the boundary the server parses by, so a caller
    // header must not reach it -- unlike bodyMode 'raw', where it must.
    // user-agent is the runtime's to state, and content-length is derived.
    const response = await lx.network.upload(uploadUrl, {
      path: source.path,
      method: 'PUT',
      headers: {
        'Content-Type': 'text/plain',
        'User-Agent': 'spoofed/1.0',
        'Content-Length': '1',
      },
    }).result;
    return await response.json<Record<string, any>>();
  }, `${httpBase}/file/env.bin?size=512`, `${httpBase}/upload`);

  expect(result.ok).toBeTruthy();
  // method is orthogonal to body shape: PUT with a multipart envelope is legal.
  expect(result.method).toBe('PUT');
  expect(result.contentType.startsWith('multipart/form-data; boundary=')).toBeTruthy();
  expect(result.userAgent).not.toBe('spoofed/1.0');
  expect(result.file?.bytes).toBe(512);
  // A caller Content-Length of 1 would have truncated the body at the server.
  expect(result.received).toBeGreaterThan(512);
});

test('stream upload progress that ends at the full body', {
  id: 'TRANSFER-UPLOAD-PROGRESS-001',
  covers: ['lx.network.upload', 'UploadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-PROGRESS-001');

  const result = await app.logic.eval({ timeout: 60_000 }, async ({ lx }, sourceUrl, uploadRawUrl, uploadUrl) => {
    const collect = async (url: string, options: Parameters<typeof lx.network.upload>[1]) => {
      const events: { uploaded: number; total?: number }[] = [];
      const task = lx.network.upload(url, options);
      for await (const event of task) {
        events.push({ uploaded: event.loaded, total: event.total });
      }
      await task.result;
      return events;
    };
    const source = await lx.network.download(sourceUrl).result;
    const raw = await collect(uploadRawUrl, {
      path: source.path,
      method: 'PUT',
      bodyMode: 'raw',
    });
    const multipart = await collect(uploadUrl, {
      path: source.path,
    });
    return { raw, multipart, size: source.size };
  }, `${httpBase}/file/prog.bin?size=1500000`, `${httpBase}/upload-raw`, `${httpBase}/upload`);

  // One shape per mode, so a failure names the property that moved rather than
  // just the assertion that tripped. Progress that goes backwards is worse
  // than no progress at all, and the stream has to end at the full body.
  const shape = (events: { uploaded: number; total?: number }[]) => ({
    streamed: events.length > 1,
    monotonic: events.every((event, i) => i === 0 || Number(event.uploaded) >= Number(events[i - 1].uploaded)),
    finished: events[events.length - 1].uploaded === events[events.length - 1].total,
  });
  const complete = { streamed: true, monotonic: true, finished: true };
  expect(shape(result.raw)).toEqual(complete);
  expect(shape(result.multipart)).toEqual(complete);

  // Raw carries the file and nothing else; multipart also pays for the
  // envelope, so its total runs above the file size.
  expect(result.raw[0].total).toBe(result.size);
  expect(result.multipart[0].total).toBeGreaterThan(result.size);
});

test('leaving upload iteration cancels it, and a refusal resolves with its status', {
  id: 'TRANSFER-UPLOAD-HELPERS-001',
  covers: ['UploadTask.result'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'TRANSFER-UPLOAD-HELPERS-001');

  const result = await app.logic.eval({ timeout: 60_000 }, async ({ lx }, sourceUrl, uploadUrl, uploadRawUrl) => {
    const source = await lx.network.download(sourceUrl).result;

    const leaving = lx.network.upload(uploadUrl, { path: source.path });
    const iterator = leaving[Symbol.asyncIterator]();
    const first = await iterator.next();
    const returned = await iterator.return!();
    const canceled = await leaving.result.then(
      () => 'resolved',
      (error: { code?: string } | null) => String(error?.code || error),
    );

    const refused = await lx.network.upload(uploadRawUrl, {
      path: source.path,
      method: 'PUT',
      bodyMode: 'raw',
    }).result;

    return {
      firstLoaded: first.done ? null : first.value.loaded,
      returnedDone: returned.done ?? false,
      canceled,
      refused: { ok: refused.ok, status: refused.status },
    };
  }, `${httpBase}/file/helpers.bin?size=1500000&case=${encodeURIComponent(namespace)}`, `${httpBase}/upload?holdMs=500&case=${encodeURIComponent(namespace)}`, `${httpBase}/upload-raw?reject=403&case=${encodeURIComponent(namespace)}`);

  expect(typeof result.firstLoaded).toBe('number');
  expect(result.returnedDone).toBeTruthy();
  expect(result.canceled).toBe('E_ABORT');
  // An HTTP refusal is the server's answer, not a transport failure.
  expect(result.refused).toEqual({ ok: false, status: 403 });
});

test('upload a raw body with PUT for presigned endpoints', {
  id: 'TRANSFER-UPLOAD-RAW-001',
  covers: ['lx.network.upload'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-RAW-001');

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, sourceUrl, uploadRawUrl) => {
    const source = await lx.network.download(sourceUrl).result;
    const response = await lx.network.upload(uploadRawUrl, {
      path: source.path,
      method: 'PUT',
      bodyMode: 'raw',
      type: 'application/x-lingxia-test',
      headers: { 'x-lx-test': 'echo' },
    }).result;
    // A presigned signature covers Content-Type, so an explicit header has
    // to win over type rather than be rewritten by the runtime.
    const overridden = await lx.network.upload(uploadRawUrl, {
      path: source.path,
      method: 'PUT',
      bodyMode: 'raw',
      type: 'application/x-lingxia-test',
      headers: { 'Content-Type': 'image/avif' },
    }).result;
    return {
      status: response.status,
      echo: await response.json<Record<string, any>>(),
      overriddenContentType: (await overridden.json<{ contentType: string }>()).contentType,
    };
  }, `${httpBase}/file/raw.bin?size=2048`, `${httpBase}/upload-raw`);

  expect(result.status).toBe(200);
  expect(result.echo.method).toBe('PUT');
  // Raw means the file bytes and nothing else: no multipart framing overhead,
  // and a Content-Length taken from the file, which presigned PUT endpoints
  // require. The fixture fills byte i with i % 251.
  expect(result.echo.received).toBe(2048);
  expect(result.echo.contentLength).toBe(2048);
  expect(result.echo.firstBytes).toBe('0001020304050607');
  expect(result.echo.contentType).toBe('application/x-lingxia-test');
  expect(result.echo.headerEcho).toBe('echo');
  expect(result.overriddenContentType).toBe('image/avif');
});

test('reject multipart-only options when the body is raw', {
  id: 'TRANSFER-UPLOAD-RAW-002',
  covers: ['lx.network.upload'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-RAW-002');

  // Dropping these silently would leave the lxapp believing they were sent.
  const rejectedFormData = await app.logic.eval(async ({ lx }, sourceUrl, uploadRawUrl): Promise<Caught> => {
    try {
      const source = await lx.network.download(sourceUrl).result;
      // Multipart-only options under a raw body: the typings refuse them on purpose.
      const value = await (lx.network.upload as (url: string, options: object) => ReturnType<typeof lx.network.upload>)(uploadRawUrl, {
        path: source.path,
        method: 'PUT',
        bodyMode: 'raw',
        fields: { note: 'spec' },
      }).result;
      return { ok: true, value };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  }, `${httpBase}/file/raw.bin?size=64`, `${httpBase}/upload-raw`);
  const rejectedName = await app.logic.eval(async ({ lx }, sourceUrl, uploadRawUrl): Promise<Caught> => {
    try {
      const source = await lx.network.download(sourceUrl).result;
      // Multipart-only options under a raw body: the typings refuse them on purpose.
      const value = await (lx.network.upload as (url: string, options: object) => ReturnType<typeof lx.network.upload>)(uploadRawUrl, {
        path: source.path,
        method: 'PUT',
        bodyMode: 'raw',
        field: 'asset',
      }).result;
      return { ok: true, value };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  }, `${httpBase}/file/raw.bin?size=64`, `${httpBase}/upload-raw`);

  expect(rejectedFormData.ok).toBeFalsy();
  expect(String(rejectedFormData.code)).toBe('E_INVALID_ARG');
  expect(rejectedName.ok).toBeFalsy();
  expect(String(rejectedName.code)).toBe('E_INVALID_ARG');
});

test('resolve with the refusing status when a raw upload is rejected mid-body', {
  id: 'TRANSFER-UPLOAD-RAW-003',
  covers: ['lx.network.upload'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-RAW-003');

  // How a presigned URL refuses a signature: answer, then hang up before the
  // body is done. The status has to survive that, or the lxapp cannot tell a
  // rejected signature from a flaky network.
  const outcome = await app.logic.eval(async ({ lx }, sourceUrl, uploadRawUrl) => {
    const source = await lx.network.download(sourceUrl).result;
    const response = await lx.network.upload(uploadRawUrl, {
      path: source.path,
      method: 'PUT',
      bodyMode: 'raw',
    }).result;
    return { ok: response.ok, status: response.status };
  }, `${httpBase}/file/reject.bin?size=8000000`, `${httpBase}/upload-raw?reject=403`);

  expect(outcome).toEqual({ ok: false, status: 403 });
});

test('accept PATCH and an empty file as a raw body', {
  id: 'TRANSFER-UPLOAD-RAW-004',
  covers: ['lx.network.upload'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-RAW-004');

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, sourceUrl, uploadRawUrl) => {
    // Zero bytes is only reachable with a raw body -- multipart always has an
    // envelope -- and it must still be a well-formed request, not a hang.
    const empty = await lx.network.download(sourceUrl).result;
    const response = await lx.network.upload(uploadRawUrl, {
      path: empty.path,
      method: 'PATCH',
      bodyMode: 'raw',
    }).result;
    return { status: response.status, ok: response.ok, echo: await response.json<Record<string, any>>() };
  }, `${httpBase}/file/empty.bin?size=0`, `${httpBase}/upload-raw`);

  expect(result.status).toBe(200);
  expect(result.echo.method).toBe('PATCH');
  expect(result.echo.received).toBe(0);
  expect(result.echo.contentLength).toBe(0);
  // No type was given, so the runtime states the neutral default.
  expect(result.echo.contentType).toBe('application/octet-stream');
});

test('deny downloads and uploads to a host the lxapp never trusted', {
  id: 'TRANSFER-UPLOAD-AUTH-001',
  covers: ['lx.network.download', 'lx.network.upload'],
  app: 'lingxia-showcase-web',
  timeout: 45_000,
  ...pending,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'TRANSFER-UPLOAD-AUTH-001');

  const denied = await app.logic.eval(async ({ lx }) => {
    try {
      await lx.network.download('https://not-trusted.example/file.bin').result;
      return 'accepted';
    } catch (error) {
      return (error as { code?: string }).code;
    }
  });
  expect(denied).toBe('E_PERMISSION_DENIED');

  // A LAN fixture is outside this app's loopback grant. Seed a readable file
  // locally so the denial can only come from the upload under test.
  const path = 'lx://userdata/' + namespace + '.bin';
  defer(() => app.logic.eval(async ({ lx }, path) => { await lx.fs.remove(path); }, path));
  const bytes = await app.logic.eval(async ({ lx }, path) => {
    await lx.fs.write(path, new Uint8Array([0, 42, 255]));
    return Array.from(await lx.fs.file(path).bytes());
  }, path);
  expect(bytes).toEqual([0, 42, 255]);
  const outcome = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, path): Promise<Caught> => {
    try {
      const value = await lx.network.upload('https://not-trusted.example/upload', {
        path,
        method: 'PUT',
        bodyMode: 'raw',
      }).result;
      return { ok: true, value };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  }, path);

  expect(outcome.ok).toBeFalsy();
  expect(String(outcome.code)).toBe('E_PERMISSION_DENIED');
});

test('cancel an upload and reject rather than resolve', {
  id: 'TRANSFER-UPLOAD-CANCEL-001',
  covers: ['UploadTask.cancel'],
  app: SHOWCASE_APP_ID,
  ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'TRANSFER-UPLOAD-CANCEL-001');

  const outcome = await app.logic.eval(async ({ lx }, sourceUrl, uploadUrl): Promise<Caught> => {
    try {
      const source = await lx.network.download(sourceUrl).result;
      // holdMs keeps the request open long enough for a cancel to be meaningful.
      const task = lx.network.upload(uploadUrl, {
        path: source.path,
      });
      setTimeout(() => task.cancel(), 200);
      const value = await task.result;
      return { ok: true, value };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  }, `${httpBase}/file/big.bin?size=2000000`, `${httpBase}/upload?holdMs=3000`);

  expect(outcome.ok).toBeFalsy();
  // A cancel that reports as a connection error is indistinguishable from the
  // network dropping, so E_NETWORK is not an acceptable answer here.
  expect(String(outcome.code)).toBe('E_ABORT');
});
