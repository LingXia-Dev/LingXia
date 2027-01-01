import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';

/** Real sockets against `harness/http-fixture.mjs`, the same on every platform. */
const httpBase = (globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {}).httpBase;
test.configure({ skip: httpBase ? undefined : 'needs --arg httpBase' });
const socketBase = httpBase?.replace(/^http/, 'ws') ?? '';
const pending = {
  covers: ['lx.network.webSocket'],
  app: SHOWCASE_APP_ID,
  reason: 'needs the HTTP fixture: node tests/harness/http-fixture.mjs, then --arg httpBase=<url>',
};

interface Failure {
  code?: string;
  reason?: string;
  message?: string;
  data?: {
    status?: number; headers?: Record<string, string>; body?: string;
    code?: number; reason?: string; wasClean?: boolean;
  };
}

test('a WebSocket sends its headers and echoes text and bytes in order', {
  id: 'SOCKET-ECHO-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-ECHO-001');
  const result = await app.logic.eval({ timeout: 20_000 }, async ({ lx }, url) => {
    const socket = await lx.network.webSocket(url, {
      protocols: ['speech', 'chat'],
      headers: { 'X-Lx-Test': 'here' },
    });
    const states: string[] = [];
    socket.state.watch(state => states.push(state));
    const large = new Uint8Array(300_000).map((_, index) => index % 251);
    const sends = ['one', Uint8Array.of(1, 2, 3), '二', large].map(data => socket.send(data));
    await Promise.all(sends);
    const seen: unknown[] = [];
    for await (const message of socket.messages) {
      seen.push(typeof message === 'string'
        ? message
        : { size: message.length, intact: message.every((value, index) => value === (message.length === 3 ? index + 1 : index % 251)) });
      if (seen.length === 5) break;
    }
    const closed = await socket.closed;
    return { protocol: socket.protocol, hello: JSON.parse(seen[0] as string), seen: seen.slice(1), closed, states };
  }, `${socketBase}/echo?headers&protocol=chat`);

  expect(result.protocol).toBe('chat');
  expect(result.hello.headerEcho).toBe('here');
  expect(result.hello.protocols).toBe('speech, chat');
  expect(result.hello.userAgent).toBeTruthy();
  expect(result.seen).toEqual(['one', { size: 3, intact: true }, '二', { size: 300_000, intact: true }]);
  expect(result.closed).toEqual({ code: 1000, reason: '', wasClean: true });
  expect(result.states).toEqual(['open', 'closing', 'closed']);
});

test('a refused WebSocket handshake tells the status, the body and the cause apart', {
  id: 'SOCKET-REFUSED-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-REFUSED-001');
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, base) => {
    const failure = (url: string, options?: { headers?: Record<string, string>; protocols?: string[] }) =>
      lx.network.webSocket(url, options).then(
        (): Failure => ({ code: 'opened' }),
        (error: unknown): Failure => {
          const { code, reason, message, data } = error as Failure;
          return { code, reason, message, ...(data && { data }) };
        },
      );
    return {
      status: await failure(`${base}/401`, { headers: { Authorization: 'Bearer s3cret' } }),
      redirect: await failure(`${base}/302`),
      protocol: await failure(`${base}/echo`, { protocols: ['speech'] }),
      unresolved: await failure('wss://no-such-host.invalid/'),
    };
  }, socketBase);

  expect(result.status.code).toBe('E_NETWORK');
  expect(result.status.reason).toBe('serverErrorStatus');
  const { status, headers, body } = result.status.data ?? {};
  expect([status, headers?.['x-lx-test'], body]).toEqual([401, 'refusal', 'refused 401']);
  expect(JSON.stringify(result.status)).not.toContain('s3cret');
  expect(result.redirect.data?.status).toBe(302);
  for (const failed of [result.protocol, result.unresolved]) {
    expect([failed.code, failed.reason]).toEqual(['E_NETWORK', 'connectionFailed']);
  }
});

test('a peer close and a loss reach the reader and the sender as one error', {
  id: 'SOCKET-ENDED-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-ENDED-001');
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, base) => {
    const ends = [];
    for (const path of ['/close?code=4001', '/close?code=1001', '/close?code=1000', '/drop']) {
      const socket = await lx.network.webSocket(base + path);
      const read: string[] = [];
      let thrown: unknown, sent: unknown;
      try { for await (const message of socket.messages) read.push(String(message)); } catch (error) { thrown = error; }
      try { await socket.send('late'); } catch (error) { sent = error; }
      const { code } = await socket.closed;
      ends.push({
        read, code, state: socket.state.get(), ended: thrown === undefined, same: thrown === sent,
        reason: (sent as Failure).reason ?? null, data: (sent as Failure).data ?? null,
      });
    }
    return ends;
  }, socketBase);

  const info = (code: number) => ({ code, reason: 'bye', wasClean: true });
  const closed = { read: ['last'], state: 'closed', reason: 'connectionClosed' };
  expect(result.slice(0, 3)).toEqual([
    { ...closed, code: 4001, ended: false, same: true, data: info(4001) },
    { ...closed, code: 1001, ended: false, same: true, data: info(1001) },
    // A normal close ends the loop; only the send has something to report.
    { ...closed, code: 1000, ended: true, same: false, data: info(1000) },
  ]);
  const lost = result[3]!;
  expect([lost.read, lost.code, lost.ended, lost.same, lost.reason]).toEqual([['last'], 1006, false, true, 'connectionFailed']);
});

test('a WebSocket nobody reads answers pings and sees the close, then gives up every message', {
  id: 'SOCKET-UNREAD-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-UNREAD-001');
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, url) => {
    const socket = await lx.network.webSocket(url);
    // Settles with nothing read: 4001 is the fixture saying its ping was answered.
    const { code } = await socket.closed;
    const read: unknown[] = [];
    try { for await (const message of socket.messages) read.push(message); } catch { /* 4001 */ }
    return { code, count: read.length, inOrder: read.every((message, index) => message === String(index)) };
  }, `${socketBase}/flood?count=2000`);
  expect(result).toEqual({ code: 4001, count: 2000, inOrder: true });
});

test('a server that says nothing is lost after idleTimeoutMs, and one that answers pings is not', {
  id: 'SOCKET-IDLE-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-IDLE-001');
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, base) => {
    const quiet = await lx.network.webSocket(`${base}/echo`, { idleTimeoutMs: 1000 });
    const silent = await lx.network.webSocket(`${base}/silent`, { idleTimeoutMs: 2500 });
    const started = Date.now();
    const closed = await silent.closed;
    const after = Date.now() - started;
    const state = quiet.state.get();
    quiet.close();
    return { closed, after, state };
  }, socketBase);
  expect(result.closed).toEqual({ code: 1006, reason: '', wasClean: false });
  expect(result.after >= 2300 && result.after < 10_000).toBeTruthy();
  expect(result.state).toBe('open');
});

test('WebSocket sends are bounded by waiting bytes, and abort ends them', {
  id: 'SOCKET-SEND-LIMIT-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-SEND-LIMIT-001');
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }, base) => {
    const outcome = (sending: Promise<void>) => sending.then(
      () => 'sent',
      (error: unknown) => [(error as Failure).code, (error as Failure).reason].filter(Boolean).join(' '),
    );
    const many = await lx.network.webSocket(`${base}/echo`);
    const counted = await Promise.all(Array.from({ length: 100 }, (_, index) => outcome(many.send(String(index)))));
    many.close();

    const controller = new AbortController();
    const held = await lx.network.webSocket(`${base}/silent`, { signal: controller.signal });
    const block = new Uint8Array(4 * 1024 * 1024);
    // More than the limit and what the network's own buffers take.
    const waiting = Array.from({ length: 12 }, () => outcome(held.send(block)));
    const tooLarge = await outcome(held.send(new Uint8Array(4 * 1024 * 1024 + 1)));
    controller.abort();
    const ends = await Promise.all(waiting);
    return {
      counted: counted.every(end => end === 'sent'),
      tooLarge,
      refused: ends.filter(end => end === 'E_QUOTA messageBacklogFull').length > 0,
      aborted: ends.filter(end => end === 'E_ABORT').length > 0,
      others: ends.filter(end => !['sent', 'E_ABORT', 'E_QUOTA messageBacklogFull'].includes(end)),
      late: await outcome(held.send('x')),
    };
  }, socketBase);
  expect(result).toEqual({
    counted: true, tooLarge: 'E_INVALID_ARG', refused: true, aborted: true, others: [], late: 'E_ABORT',
  });
});

test('paced audio frames arrive whole and in order', {
  id: 'SOCKET-PCM-001', ...pending,
}, async (t) => {
  const { app } = bindFixture(t, 'SOCKET-PCM-001');
  const result = await app.logic.eval({ timeout: 20_000 }, async ({ lx }, url) => {
    const socket = await lx.network.webSocket(url);
    let samples = 0, wrong = 0;
    for await (const message of socket.messages) {
      if (typeof message === 'string') throw new Error('expected bytes');
      const view = new DataView(message.buffer, message.byteOffset, message.byteLength);
      for (let at = 0; at < message.byteLength; at += 2, samples += 1) {
        if (view.getInt16(at, true) !== samples) wrong += 1;
      }
    }
    return { samples, wrong, code: (await socket.closed).code };
  }, `${socketBase}/pcm?frames=50`);
  expect(result).toEqual({ samples: 16_000, wrong: 0, code: 1000 });
});
