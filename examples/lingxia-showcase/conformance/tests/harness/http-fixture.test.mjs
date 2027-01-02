import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { request } from 'node:http';
import { text } from 'node:stream/consumers';
import { after, before, test } from 'node:test';
import { createFixtureServer, digest } from './http-fixture.mjs';

let base;
let server;

before(async () => {
  server = createFixtureServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  base = `http://127.0.0.1:${server.address().port}`;
});

after(() => server.close());

test('serves deterministic bytes with a matching digest', async () => {
  const response = await fetch(`${base}/bytes?size=4096`);
  const bytes = Buffer.from(await response.arrayBuffer());
  assert.equal(response.status, 200);
  assert.equal(bytes.length, 4096);
  assert.equal(response.headers.get('etag'), `"${digest(4096)}"`);

  const again = Buffer.from(await (await fetch(`${base}/bytes?size=4096`)).arrayBuffer());
  assert.ok(bytes.equals(again), 'the same request must produce the same bytes');
  const file = Buffer.from(await (await fetch(`${base}/file/a.bin?size=4096`)).arrayBuffer());
  assert.equal(file.length, 4096);
  assert.equal(file.findIndex((value, index) => value !== index % 251), -1);
});

test('trickles a slow stream so progress is observable', async () => {
  const started = Date.now();
  const response = await fetch(`${base}/slow?size=4096&chunks=4&delayMs=40`);
  const bytes = Buffer.from(await response.arrayBuffer());
  assert.equal(bytes.length, 4096);
  assert.ok(Date.now() - started >= 120, 'the stream must not arrive at once');
});

test('resumes a slow stream from an HTTP byte range', async () => {
  const initial = await fetch(`${base}/slow?size=4096&chunks=4&delayMs=1`);
  const etag = initial.headers.get('etag');
  await initial.body.cancel();

  const resumed = await fetch(`${base}/slow?size=4096&chunks=4&delayMs=1`, {
    headers: { range: 'bytes=1024-', 'if-range': etag },
  });
  const bytes = Buffer.from(await resumed.arrayBuffer());
  assert.equal(resumed.status, 206);
  assert.equal(resumed.headers.get('content-range'), 'bytes 1024-4095/4096');
  assert.equal(bytes.length, 3072);
  assert.equal(bytes[0], 1024 % 251);
  assert.equal(bytes[bytes.length - 1], 4095 % 251);
});

test('only a successful range request supplies a single-use resume offset for its transfer', async () => {
  const url = base + '/slow.bin?trace=a&size=4096&delayMs=0';
  const offset = async id => (await fetch(base + '/resume-offset?trace=' + id)).json();
  await (await fetch(url)).arrayBuffer();
  assert.equal(await offset('a'), 0);
  await (await fetch(url, { headers: { range: 'bytes=1024-', 'if-range': '"other"' } })).arrayBuffer();
  assert.equal(await offset('a'), 0);
  await (await fetch(url, { headers: { range: 'bytes=1024-' } })).arrayBuffer();
  assert.equal(await offset('b'), 0);
  assert.equal(await offset('a'), 1024);
  assert.equal(await offset('a'), 0);
});

test('truncates a body that promised more', async () => {
  await assert.rejects(async () => {
    const response = await fetch(`${base}/truncated?size=4096`);
    await response.arrayBuffer();
  });
});

test('answers any requested status', async () => {
  for (const code of [204, 404, 500, 503]) {
    assert.equal((await fetch(`${base}/status?code=${code}`)).status, code);
  }
});

test('reports the multipart parts it received', async () => {
  const form = new FormData();
  form.set('file', new Blob([Buffer.alloc(1024, 7)], { type: 'image/png' }), 'shot.png');
  form.set('note', 'from a spec');
  const response = await fetch(`${base}/upload`, {
    method: 'POST',
    body: form,
    headers: { 'x-lx-test': 'echo-me' },
  });

  assert.equal(response.status, 200);
  const body = await response.json();
  assert.equal(body.ok, true);
  assert.deepEqual(body.file, {
    field: 'file',
    filename: 'shot.png',
    type: 'image/png',
    bytes: 1024,
  });
  assert.deepEqual(body.fields, { note: 'from a spec' });
  assert.equal(body.headerEcho, 'echo-me');
  // The envelope carries the file plus its boundaries and headers.
  assert.ok(body.received > 1024, `envelope should exceed the file: ${body.received}`);
});

test('rejects a body that is not multipart', async () => {
  const response = await fetch(`${base}/upload`, {
    method: 'POST',
    body: 'plain',
    headers: { 'content-type': 'text/plain' },
  });
  assert.equal(response.status, 415);
});

test('returns an early raw-upload rejection without resetting the socket', async () => {
  const response = await fetch(`${base}/upload-raw?reject=403`, {
    method: 'PUT',
    body: Buffer.alloc(1024 * 1024, 7),
  });
  assert.equal(response.status, 403);
  assert.equal(await response.text(), 'refused 403');
});

test('stops writing when the client aborts mid-stream', async () => {
  const controller = new AbortController();
  const started = Date.now();
  // 20 chunks x 60ms is 1.2s if the handler ignores the abort.
  const request = fetch(`${base}/slow?size=20480&chunks=20&delayMs=60`, {
    signal: controller.signal,
  }).then(async (response) => {
    for await (const _chunk of response.body) controller.abort();
  });

  await assert.rejects(request, (error) => error.name === 'AbortError');
  // The handler must let go too, or `server.close()` waits on it.
  await new Promise((resolve) => setTimeout(resolve, 200));
  assert.ok(Date.now() - started < 1000, 'the handler kept streaming after the abort');
});

test('survives malformed route parameters', async () => {
  // One fixture serves the whole transfer suite, so a route that crashes the
  // process takes every remaining spec down with connection-refused.
  for (const path of [
    '/truncated?size=abc',
    '/bytes?size=-5',
    '/bytes?size=1e99',
    '/slow?chunks=0&size=abc&delayMs=nope',
    '/status?code=99',
    '/upload?holdMs=abc',
  ]) {
    // `/truncated` closes mid-body by design; only the crash matters here.
    await fetch(`${base}${path}`).then((r) => r.arrayBuffer()).catch(() => {});
  }

  assert.ok(server.listening, 'a malformed request killed the fixture');
  assert.equal((await fetch(`${base}/health`)).status, 200);
});

test('serves the browser fixture pages and host files for uploads', async () => {
  const form = await fetch(`${base}/browser/form.html`);
  assert.equal(form.status, 200);
  assert.match(await form.text(), /<title>Browser page fixture<\/title>/);
  assert.equal((await fetch(`${base}/browser/nav.html`)).status, 200);
  assert.equal((await fetch(`${base}/browser/missing.html`)).status, 404);

  const { files } = await (await fetch(`${base}/browser/files`)).json();
  assert.deepEqual(files.map((path) => path.split(/[\\/]/).pop()), ['a.txt', 'b.png']);
  assert.equal(readFileSync(files[0], 'utf8'), 'hello');
});

/** Opens `path` with Node's own client and waits for its end. */
function exchange(path, { protocols, onOpen } = {}) {
  return new Promise((resolve) => {
    const socket = new WebSocket(base.replace('http:', 'ws:') + path, protocols);
    socket.binaryType = 'arraybuffer';
    const messages = [];
    socket.onopen = () => onOpen?.(socket);
    socket.onmessage = ({ data }) => {
      messages.push(data);
      if (path.startsWith('/echo') && data === 'done') socket.close(1000);
    };
    socket.onclose = ({ code, reason }) => resolve({ messages, code, reason, protocol: socket.protocol });
  });
}

const webSockets = { skip: typeof WebSocket === 'function' ? false : 'this Node has no WebSocket client' };

test('echoes WebSocket text and bytes of every frame size', webSockets, async () => {
  const large = new Uint8Array(70_000).fill(7);
  const { messages, code, protocol } = await exchange('/echo?protocol=chat', { protocols: ['chat'], onOpen: (socket) => {
    for (const message of ['hi', 'x'.repeat(300), large, 'done']) socket.send(message);
  } });
  assert.equal(protocol, 'chat');
  assert.deepEqual([messages[0], messages[1].length, new Uint8Array(messages[2])], ['hi', 300, large]);
  assert.equal(code, 1000);
});

test('ends a WebSocket by code, by loss and after a flood', webSockets, async () => {
  assert.deepEqual(await exchange('/close?code=4001&reason=later'), { messages: ['last'], code: 4001, reason: 'later', protocol: '' });
  assert.equal((await exchange('/drop')).code, 1006);
  const flood = await exchange('/flood?count=50');
  assert.deepEqual([flood.messages.length, flood.code], [50, 4001]);
});

test('streams paced audio frames that count up', webSockets, async () => {
  const { messages, code } = await exchange('/pcm?frames=3');
  const samples = messages.flatMap((bytes) => [...new Int16Array(bytes)]);
  assert.equal(samples.length, 960);
  assert.equal(samples.findIndex((value, at) => value !== at), -1);
  assert.equal(code, 1000);
});

test('refuses a WebSocket handshake with the status in the path', webSockets, async () => {
  const response = await new Promise((resolve, reject) => {
    request(`${base}/401`, { headers: { connection: 'Upgrade', upgrade: 'websocket' } }, resolve).on('error', reject).end();
  });
  assert.equal(response.statusCode, 401);
  assert.equal(response.headers['x-lx-test'], 'refusal');
  assert.equal(await text(response), 'refused 401');
});
