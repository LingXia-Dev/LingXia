import { expect, test } from '@lingxia/test';
import type { NetworkRouteHandler, ScenarioInput } from '@lingxia/logic/automation';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import outage from '../fixtures/network/outage.json';
import status from '../scenarios/route/status.json';

// Public host: the Showcase keeps the default public-network grant, and a
// route never fulfills a host the app's policy would refuse.
const BASE = 'https://api.example.com/lingxia-showcase/route';

test("route Logic fetch to a faked error and a transport failure", {
  id: "AUT-NET-001",
  covers: ['NetworkDriver.route', 'NetworkDriver.requests', 'NetworkRoute.requests', 'NetworkRoute.unroute'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-001");

  const patch = await app.network.route(
    { url: `${BASE}/devices/*`, method: 'PATCH', times: 1 },
    { status: 501, json: { error: 'not_implemented' } },
  );
  await app.network.route(`${BASE}/clients`, { abort: 'failed' });
  await app.network.route(`${BASE}/icon`, { body: new Uint8Array([137, 80, 78, 71]), contentType: 'image/png' });
  await app.network.route(`${BASE}/slow`, { status: 202, delayMs: 200 });

  const result = await app.logic.eval(async (_scope, base) => {
    const patched = await fetch(`${base}/devices/d1`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json', 'X-Request-Id': 'r-1' },
      body: JSON.stringify({ name: 'Office' }),
    });
    const icon = await fetch(`${base}/icon`);
    const iconBytes = Array.from(new Uint8Array(await icon.arrayBuffer()));
    const slowStarted = Date.now();
    const slow = await fetch(`${base}/slow`);
    const slowElapsed = Date.now() - slowStarted;
    let failure: { name: string; message: string; cause?: string } | null = null;
    try {
      await fetch(`${base}/clients`);
    } catch (error) {
      const { name, message, cause } = error as Error & { cause?: { code?: string } };
      failure = { name, message, cause: cause?.code };
    }
    return {
      status: patched.status,
      contentType: patched.headers.get('content-type'),
      body: await patched.json() as { error: string },
      failure,
      iconBytes,
      slowStatus: slow.status,
      slowElapsed,
    };
  }, BASE);

  expect(result.status).toBe(501);
  expect(result.contentType).toBe('application/json');
  expect(result.body.error).toBe('not_implemented');
  expect(result.failure).toEqual({ name: 'TypeError', message: 'fetch failed', cause: 'E_IO' });
  expect(result.iconBytes).toEqual([137, 80, 78, 71]);
  expect(result.slowStatus).toBe(202);
  expect(result.slowElapsed >= 150).toBeTruthy();

  // The call the route answered, already made: waitForCall hands it out.
  const call = await patch.waitForCall();
  expect([call.method, call.url, call.answeredBy, call.status]).toEqual(['PATCH', `${BASE}/devices/d1`, 'route', 501]);
  expect(call.headers?.['x-request-id']).toBe('r-1');
  expect(call.body).toEqual({ name: 'Office' });
  expect(await patch.calls()).toEqual([call]);
  const all = await app.network.calls();
  // In the order the app sent them: PATCH, icon, slow, then the aborted read.
  expect(all.map((entry) => [entry.answeredBy, entry.status])).toEqual([
    ['route', 501], ['route', 200], ['route', 202], ['route', null],
  ]);

  // `times: 1` already retired the PATCH route; removing it again is no error.
  expect(await patch.remove()).toBeUndefined();
});

test("reject a route handler that mixes fulfill and abort", {
  id: "AUT-NET-003",
  covers: ['NetworkDriver.route'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-003");

  // The typings already refuse this shape; the host refuses it at runtime too.
  const mixed = { status: 500, abort: 'failed' } as unknown as NetworkRouteHandler;
  let message = '';
  try {
    await app.network.route(`${BASE}/mixed`, mixed);
  } catch (error) {
    message = String((error as Error)?.message ?? error);
  }
  expect(message).toContain('choose one of fulfill, abort, continue, or hang');
});

test("reject network routes from inside app Logic", {
  id: "AUT-NET-002",
  covers: ['NetworkDriver.route'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-002");

  const rejection = await app.logic.eval(async ({ lx }) => {
    // Reading the driver works; only calls reject outside a host run. Logic's
    // typings leave `network` out for that reason, so the probe reaches past them.
    const driver = lx.automation().lxapp() as unknown as {
      network: { route(pattern: string, handler: { status: number }): Promise<unknown> };
    };
    const network = driver.network;
    try {
      await network.route('**', { status: 200 });
      return { readable: typeof network.route === 'function', rejected: false };
    } catch (error) {
      const failure = error as { code?: string; message?: string } | null;
      return {
        readable: typeof network.route === 'function',
        rejected: true,
        code: String(failure?.code || ''),
        reason: String((error as { reason?: string } | null)?.reason || ''),
        message: String(failure?.message || error),
      };
    }
  });

  expect(rejection.readable).toBe(true);
  expect(rejection.rejected).toBeTruthy();
  expect(rejection.code).toBe('E_INVALID_STATE');
  expect(rejection.reason).toBe('hostRunRequired');
  expect(rejection.message).toContain('host automation run');
});

test("serve a scenario file with a sequence, relative times and file-order precedence", {
  id: "AUT-NET-004",
  covers: [
    'LxAppDriver.mock',
    'MockDriver.use',
    'Scenario.name',
    'Scenario.variant',
    'Scenario.rules',
    'Scenario.calls',
    'Scenario.unroute',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-004");

  const scenario = await t.scenario.use(outage);
  expect(scenario.name).toBe('showcase-outage');
  expect(scenario.variant).toBe(null);
  expect(scenario.rules.map((rule) => rule.target)).toEqual(outage.rules.map((rule) => rule.http));

  const result = await app.logic.eval(async (_scope, base) => {
    const statuses: number[] = [];
    let recovered: { up: boolean; checkedAt: string } | null = null;
    for (let i = 0; i < 4; i += 1) {
      const response = await fetch(base + '/status');
      statuses.push(response.status);
      if (response.ok) recovered = await response.json() as { up: boolean; checkedAt: string };
    }
    const device = await (await fetch(base + '/devices/d1')).json() as {
      id: string; lastSeen: string; lastSeenMs: string; expires: string;
    };
    const special = (await fetch(base + '/devices/special')).status;
    return { statuses, recovered, device, special, now: Date.now() };
  }, BASE);

  // Answers follow call order; the last one repeats.
  expect(result.statuses).toEqual([503, 502, 200, 200]);
  expect(result.recovered?.up).toBe(true);
  const near = (iso: string, offsetMs: number) => Math.abs(Date.parse(iso) - (result.now + offsetMs)) < 120_000;
  expect(near(result.recovered?.checkedAt ?? '', 0)).toBeTruthy();
  expect(near(result.device.lastSeen, -2 * 3600_000)).toBeTruthy();
  expect(near(result.device.expires, 30 * 60_000)).toBeTruthy();
  expect(Math.abs(Number(result.device.lastSeenMs) - (result.now - 2 * 3600_000)) < 120_000).toBeTruthy();
  expect(result.special).toBe(418);

  expect(scenario.rules.map((rule) => rule.hits)).toEqual([4, 1, 1]);
  const statusCalls = await scenario.calls({ http: `GET ${BASE}/status` });
  expect(statusCalls.map((call) => call.status)).toEqual([503, 502, 200, 200]);
  expect(statusCalls.every((call) => call.answeredBy === 'rule' && call.rule === 1)).toBeTruthy();
  // Successive waits hand out successive calls to the target.
  const first = await scenario.waitForCall({ http: `GET ${BASE}/status` });
  const second = await scenario.waitForCall({ http: `GET ${BASE}/status` });
  expect([first.status, second.status]).toEqual([503, 502]);
  expect((await scenario.calls()).length).toBe(6);
  expect(await scenario.remove()).toBeUndefined();
});

test("reject a scenario the host cannot install, naming the rule", {
  id: "AUT-NET-006",
  covers: ['MockDriver.use'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-006");
  await t.reject(
    () => t.scenario.use({ rules: [{ http: `GET ${BASE}/x`, stauts: 200 }] }),
    { message: "rules[0]: unknown route handler option 'stauts'" },
  );
  await t.reject(
    () => t.scenario.use(status, { variant: 'degraded' }),
    { message: "no variant 'degraded' (variants: " },
  );
  // Function rules need a companion that answers them; this session has
  // none, so nothing of the scenario is installed.
  const previous = await t.scenario.use({ rules: [{ http: `GET ${BASE}/status`, status: 207 }] });
  await t.reject(
    () => t.scenario.use({
      rules: [
        { http: `GET ${BASE}/status`, status: 200 },
        { function: 'orders.submit', fault: 'unknown' },
      ],
    }),
    { message: '1 function rule (rule 2 function orders.submit) cannot be installed' },
  );
  const response = await app.logic.eval(async (_, url) => (await fetch(url)).status, `${BASE}/status`);
  expect(response).toBe(207);
  expect((await previous.calls()).length).toBe(1);
  await previous.remove();

});

test("switch a scenario's variant mid-spec and answer renames by their JSON body", {
  id: "AUT-NET-007",
  covers: ['MockDriver.use', 'Scenario.variant', 'Scenario.calls', 'Scenario.rules'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-007");
  // Below the scenario's rules: a rename no rule matches lands here instead
  // of the real network.
  await app.network.route({ url: `${BASE}/devices/*`, method: 'PATCH' }, { status: 404, json: { error: 'unmatched' } });

  const readStatus = () => app.logic.eval(async (_scope, url) => {
    const response = await fetch(url);
    return { status: response.status, up: (await response.json() as { up: boolean }).up };
  }, `${BASE}/status`);

  const online = await t.scenario.use(status, { variant: 'online' });
  expect(online.variant).toBe('online');
  expect(online.rules.map((rule) => rule.target)[0]).toBe(`GET ${BASE}/status`);
  expect(await readStatus()).toEqual({ status: 200, up: true });

  // The next call answers from the other variant.
  const offline = await t.scenario.use(status, { variant: 'offline' });
  expect(await readStatus()).toEqual({ status: 503, up: false });

  const result = await app.logic.eval(async (_scope, base) => {
    const rename = async <T>(body: object): Promise<[number, T]> => {
      const response = await fetch(base + '/devices/d1', {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      return [response.status, await response.json() as T];
    };
    const device = await (await fetch(base + '/devices/d1')).json() as { online: boolean; lastSeen: string };
    return {
      device,
      taken: await rename<{ error: string }>({ name: 'Office', floor: 3 }),
      lab: await rename<{ renamed: boolean }>({ name: 'Lab-12', tags: ['lab', 'floor-2'] }),
      // One tag short: arrays match exactly.
      missed: await rename<{ error: string }>({ name: 'Lab-12', tags: ['lab'] }),
      now: Date.now(),
    };
  }, BASE);
  expect(result.device.online).toBe(false);
  expect(Math.abs(Date.parse(result.device.lastSeen) - (result.now - 6 * 3600_000)) < 120_000).toBeTruthy();
  expect(result.taken).toEqual([409, { error: 'name_taken' }]);
  expect(result.lab).toEqual([200, { renamed: true }]);
  expect(result.missed).toEqual([404, { error: 'unmatched' }]);

  const renames = await offline.calls({ http: `PATCH ${BASE}/devices/*` });
  expect(renames.map((call) => [call.answeredBy, call.rule])).toEqual([['rule', 3], ['rule', 4], ['route', undefined]]);
  expect(renames[0].body).toEqual({ name: 'Office', floor: 3 });
  expect(renames[2].noMatch ?? '').toContain('rule 4 match.json.tags: expected an array of 2, got 1');
  // Variant rules come first: rule 1 is offline's status rule.
  expect(offline.rules.map((rule) => [rule.index, rule.hits])).toEqual([[1, 1], [2, 1], [3, 1], [4, 1]]);
});

test("stream SSE answers to fetch and to lx.network.sse, which reconnects with Last-Event-ID", {
  id: "AUT-NET-005",
  covers: ['lx.network.sse', 'NetworkDriver.route', 'NetworkRoute.requests'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-005");

  await app.network.route(`${BASE}/feed`, {
    sse: [
      { event: 'ready', data: { n: 1 }, id: '1' },
      { comment: 'keepalive' },
      { delayMs: 150 },
      { data: 'bye' },
      { drop: true },
    ],
  });
  const live = await app.network.route(`${BASE}/live`, {
    sequence: [
      // Dropped after two events: a GET stream reconnects with Last-Event-ID.
      { sse: [{ data: 'one', id: 'e1' }, { data: { two: 2 }, id: 'e2', retry: 20 }, { drop: true }] },
      // No drop: stays open like a live server until the spec ends.
      { sse: [{ event: 'late', data: 'three', id: 'e3' }] },
    ],
  });

  const result = await app.logic.eval(async ({ lx }, base) => {
    const started = Date.now();
    const feed = await fetch(base + '/feed');
    const feedType = feed.headers.get('content-type');
    const feedText = await feed.text();
    const feedMs = Date.now() - started;

    const stream = lx.network.sse(base + '/live', { reconnect: { baseDelayMs: 10, maxDelayMs: 100 } });
    const events: (string | null)[][] = [];
    for await (const message of stream) {
      events.push([message.event, message.data, message.id ?? null]);
      if (events.length === 3) break;
    }
    return { feedType, feedText, feedMs, events, url: stream.url };
  }, BASE);

  expect(result.feedType).toBe('text/event-stream');
  expect(result.feedText).toBe('event: ready\nid: 1\ndata: {"n":1}\n\n: keepalive\ndata: bye\n\n');
  expect(result.feedMs >= 120).toBeTruthy();
  expect(result.url).toBe(`${BASE}/live`);
  expect(result.events).toEqual([
    ['message', 'one', 'e1'],
    ['message', '{"two":2}', 'e2'],
    ['late', 'three', 'e3'],
  ]);

  const connections = await live.calls();
  expect(connections.length).toBe(2);
  expect(connections[0].headers?.['accept']).toBe('text/event-stream');
  expect(connections[0].headers?.['last-event-id']).toBe(undefined);
  expect(connections[1].headers?.['last-event-id']).toBe('e2');
});

test("post a JSON body to lx.network.sse, and fail at once on an error status", {
  id: "AUT-NET-010",
  covers: ['lx.network.sse', 'NetworkDriver.route', 'NetworkRoute.requests'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, "AUT-NET-010");

  const chat = await app.network.route({ url: `${BASE}/chat`, method: 'POST' }, {
    sse: [{ data: 'Hel' }, { data: 'lo' }, { event: 'done', data: 'end' }, { drop: true }],
  });
  const refused = await app.network.route(`${BASE}/refused`, { status: 401, json: { error: 'expired' } });

  const result = await app.logic.eval(async ({ lx }, base) => {
    const chunks: string[] = [];
    for await (const { event, data } of lx.network.sse(base + '/chat', {
      method: 'POST',
      headers: { 'X-Request-Id': 'c-1' },
      body: { prompt: 'Hi', n: 2 },
    })) {
      if (event === 'done') break;
      chunks.push(data);
    }
    let failure: { code?: string; reason?: string; data?: unknown } | null = null;
    try {
      for await (const _ of lx.network.sse(base + '/refused')) break;
    } catch (error) {
      const { code, reason, data } = error as { code?: string; reason?: string; data?: unknown };
      failure = { code, reason, data };
    }
    return { text: chunks.join(''), failure };
  }, BASE);

  expect(result.text).toBe('Hello');
  const [call] = await chat.calls();
  expect(call.method).toBe('POST');
  expect(call.body).toEqual({ prompt: 'Hi', n: 2 });
  expect(call.headers?.['content-type']).toBe('application/json');
  expect(call.headers?.['x-request-id']).toBe('c-1');
  expect(result.failure?.code).toBe('E_NETWORK');
  expect(result.failure?.reason).toBe('serverErrorStatus');
  const data = result.failure?.data as { status: number; headers: Record<string, string>; body: string };
  expect(data.status).toBe(401);
  expect(JSON.parse(data.body)).toEqual({ error: 'expired' });
  // An error status is never retried, even on a GET.
  expect((await refused.calls()).length).toBe(1);
});

test('a pre-aborted lx.network.webSocket never opens a resource', {
  id: 'LOGIC-SOCKET-ABORT-001',
  covers: ['lx.network.webSocket'],
  app: SHOWCASE_APP_ID,
}, async t => {
  const { app } = bindFixture(t, 'LOGIC-SOCKET-ABORT-001');
  const code = await app.logic.eval(async ({ lx }) => {
    const controller = new AbortController();
    controller.abort();
    return lx.network.webSocket('wss://example.com', { signal: controller.signal }).then(
      () => 'unexpected success',
      (error: unknown) => (error as { code: string }).code,
    );
  });
  expect(code).toBe('E_ABORT');
});
