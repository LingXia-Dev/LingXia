import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fetch, fetchDone, Headers, Request, Response, location, packageFile, createObjectURL, revokeObjectURL, FETCH_BYTES } from '../src/runtime/fetch.js';

/** A host that hands `files` over by source; anything else is not found. */
function host(t, files) {
  const asked = [], arrived = new Map();
  let next = 0;
  globalThis.__lingxiaPackageBase = 'lx://lxapp/demo/';
  const heads = [];
  globalThis.__lingxiaFetch = (source, head) => { asked.push(source); heads.push(head === true); return ++next; };
  globalThis.__lingxiaTakeBytes = id => { const bytes = arrived.get(id) ?? null; arrived.delete(id); return bytes; };
  t.after(() => { for (const name of ['__lingxiaPackageBase', '__lingxiaFetch', '__lingxiaTakeBytes']) delete globalThis[name]; });
  return {
    asked,
    heads,
    /** Answers `id` as the shell does for an http(s) response: `body` with `status` and `type`. */
    respond(id, body, status, type) {
      arrived.set(id, new Uint8Array(body).buffer);
      fetchDone(id, null, status, type);
    },
    answer(id, error) {
      const source = asked[id - 1];
      if (error === undefined && files[source]) arrived.set(id, new Uint8Array(files[source]).buffer);
      fetchDone(id, error ?? (files[source] ? null : { code: 'not-found', message: source }));
    },
  };
}

test('package paths resolve from the root, as location.href names it; nothing climbs above it', t => {
  host(t, {});
  assert.equal(location.href, 'lx://lxapp/demo/');
  assert.deepEqual(packageFile('public/a.png'), { url: 'lx://lxapp/demo/public/a.png', path: 'public/a.png' });
  assert.equal(packageFile('/public/./x/../a.png?v=2#top').path, 'public/a.png');
  assert.equal(packageFile('lx://lxapp/demo/public/a%20b.png').path, 'public/a b.png');
  assert.equal(new Request('models/s.glb').url, 'lx://lxapp/demo/models/s.glb');
  for (const outside of ['../secret', 'https://example.com/a.png', '//example.com/a.png', 'lx://lxapp/other/a.png', 'lx://userdata/a.png', '']) assert.equal(packageFile(outside), null, outside);
});

test('fetch reads a package file as a standard Response, body once', async t => {
  const files = { 'public/level.json': new TextEncoder().encode('{"level":3}') };
  const io = host(t, files);
  const loading = fetch('/public/level.json');
  assert.deepEqual(io.asked, ['public/level.json']);
  io.answer(1);
  const response = await loading;
  assert.equal(response.ok, true);
  assert.equal(response.status, 200);
  assert.equal(response.type, 'basic');
  assert.equal(response.redirected, false);
  assert.equal(response.url, 'lx://lxapp/demo/public/level.json');
  assert.equal(response.headers.get('Content-Type'), 'application/json');
  assert.equal(response.headers.get('content-length'), '11');
  const copy = response.clone();
  assert.deepEqual(await response.json(), { level: 3 });
  assert.equal(response.bodyUsed, true);
  await assert.rejects(response.text(), TypeError);
  const blob = await copy.blob();
  assert.equal(blob.type, 'application/json');
  assert.equal(await blob.text(), '{"level":3}');
});

test('http(s) and lx:// URLs go to the host as given; HEAD answers without a body', async t => {
  const io = host(t, { 'https://cdn.example.com/m.glb?v=1': [1, 2], 'lx://userdata/save.json': [123, 125] });
  const remote = fetch('https://cdn.example.com/m.glb?v=1');
  const managed = fetch('lx://userdata/save.json', { method: 'HEAD' });
  assert.deepEqual(io.asked, ['https://cdn.example.com/m.glb?v=1', 'lx://userdata/save.json']);
  assert.deepEqual(io.heads, [false, true], 'HEAD asks the shell for headers alone');
  io.answer(1);
  io.answer(2);
  const got = await remote;
  assert.equal(got.headers.get('content-type'), 'model/gltf-binary');
  assert.deepEqual([...new Uint8Array(await got.arrayBuffer())], [1, 2]);
  const head = await managed;
  assert.equal(head.headers.get('content-length'), '2');
  assert.equal((await head.arrayBuffer()).byteLength, 0);
});

test('a missing file answers 404 from its code; too large, network and refused reject as TypeErrors', async t => {
  const io = host(t, {});
  const missing = fetch('public/none.bin');
  io.answer(1);
  const response = await missing;
  assert.equal(response.ok, false);
  assert.equal(response.status, 404);
  const large = fetch('public/huge.bin');
  io.answer(2, { code: 'too-large', message: 'image resource exceeds 8 MiB' });
  await assert.rejects(large, error => error instanceof TypeError && error.message.includes(`larger than ${FETCH_BYTES >> 20} MiB`));
  const offline = fetch('https://example.com/a.json');
  io.answer(3, { code: 'network', message: 'offline' });
  await assert.rejects(offline, /network error: offline/);
  const refused = fetch('https://blocked.example.com/a.json');
  io.answer(4, { code: 'refused', message: 'image URL is not allowed' });
  await assert.rejects(refused, /refused: image URL is not allowed/);
  // A message that merely names a code is not that code.
  const named = fetch('public/odd.bin');
  io.answer(5, { code: 'refused', message: 'IMAGE_NOT_FOUND: no' });
  await assert.rejects(named, TypeError);
  await assert.rejects(fetch('ftp://example.com/a.png'), /cannot be fetched/);
  await assert.rejects(fetch('public/a.json', { method: 'POST' }), TypeError);
  assert.equal(io.asked.length, 5, 'nothing else reached the host');
});

test('a guard denial gives fetch a permission error as its cause', async t => {
  const io = host(t, {});
  const denied = fetch('https://erp.corp.example.com/');
  io.answer(1, { code: 'E_PERMISSION_DENIED', message: 'private address' });
  await assert.rejects(denied, error => error instanceof TypeError && error.cause.name === 'LxError'
    && error.cause.code === 'E_PERMISSION_DENIED' && error.cause.message === 'private address');
});

test('fetch takes a Request and its headers, and an abort rejects it with the reason', async t => {
  const io = host(t, { 'a.bin': [1, 2, 3] });
  const controller = new AbortController();
  const request = new Request('a.bin', { headers: new Headers({ Accept: '*/*' }), signal: controller.signal });
  assert.equal(request.headers.get('accept'), '*/*');
  const loading = fetch(request);
  controller.abort(Error('gone'));
  await assert.rejects(loading, /gone/);
  io.answer(1);
  await assert.rejects(fetch('a.bin', { signal: AbortSignal.abort() }), { name: 'AbortError' });
});

test('data: URLs decode without the host, base64 or percent-encoded', async () => {
  const png = await fetch('data:image/png;base64,iVBORw0K');
  assert.equal(png.headers.get('content-type'), 'image/png');
  assert.deepEqual([...new Uint8Array(await png.arrayBuffer())], [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a]);
  assert.equal(await (await fetch('data:,a%20b')).text(), 'a b');
  await assert.rejects(fetch('data:;base64,%%%'), TypeError);
});

test('a blob: URL fetches its Blob until revoked, without the host', async t => {
  const io = host(t, {});
  const url = createObjectURL(new Blob([new Uint8Array([137, 80])], { type: 'image/png' }));
  assert.match(url, /^blob:null\/[0-9a-f-]+$/);
  assert.notEqual(createObjectURL(new Blob([])), url);
  const response = await fetch(url);
  assert.equal(response.headers.get('content-type'), 'image/png');
  assert.equal(response.headers.get('content-length'), '2');
  const blob = await response.blob();
  assert.deepEqual([...new Uint8Array(await blob.arrayBuffer())], [137, 80]);
  revokeObjectURL(url);
  await assert.rejects(fetch(url), /not a live object URL/);
  assert.throws(() => createObjectURL('not a blob'), TypeError);
  assert.equal(io.asked.length, 0);
});

test('Response wraps any body, a Blob read when the body is', async () => {
  const response = new Response('hi', { status: 201 });
  assert.equal(response.headers.get('content-type'), 'text/plain;charset=UTF-8');
  assert.equal(response.type, 'default');
  assert.equal(await response.text(), 'hi');
  const typed = new Response(new Blob(['ab'], { type: 'text/csv' }));
  assert.equal(typed.headers.get('content-type'), 'text/csv');
  assert.equal(await typed.text(), 'ab');
  assert.throws(() => new Response(null, { status: 99 }), RangeError);
  const headers = new Headers([['B', '1'], ['a', '2']]);
  headers.append('b', '3');
  assert.deepEqual([...headers], [['a', '2'], ['b', '1, 3']]);
});

test('an http(s) answer keeps the status and type the origin gave', async t => {
  const io = host(t, {});
  const failing = fetch('https://api.example.com/levels.json');
  io.respond(1, new TextEncoder().encode('busy'), 503, 'text/plain');
  const response = await failing;
  assert.equal(response.status, 503);
  assert.equal(response.ok, false);
  assert.equal(response.headers.get('content-type'), 'text/plain');
  assert.equal(await response.text(), 'busy');
});

test('what this fetch would not send rejects instead of going unsaid', async t => {
  const io = host(t, {});
  await assert.rejects(fetch('https://api.example.com/me', { headers: { Authorization: 'Bearer x' } }), error => error instanceof TypeError && /authorization header is never sent.*Logic/.test(error.message));
  await assert.rejects(fetch('https://api.example.com/me', { credentials: 'include' }), /credentials are never sent/);
  await assert.rejects(fetch('https://api.example.com/me', { method: 'POST' }), /POST is not supported.*useAction/);
  assert.equal(io.asked.length, 0);
  // What engines' loaders pass: no headers, Accept, the default credentials.
  fetch('public/a.bin', { headers: {}, credentials: 'same-origin' });
  fetch('public/b.bin', { headers: new Headers({ Accept: '*/*' }), credentials: 'omit' });
  assert.deepEqual(io.asked, ['public/a.bin', 'public/b.bin']);
});
