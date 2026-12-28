import type { Mocks as RootMocks } from '../src/index.js';
import { defineMocks, type MockAnswer, type MockHandler, type MockRequest, type PluginGrants } from '../src/mocks.js';

let signedIn = true;
const mocks = defineMocks({
  'POST **/sessions': async (req: MockRequest) => {
    const { email } = await req.json<{ email: string }>();
    if (!email.includes('@')) return { status: 401, json: { reason: 'Check your email.' }, delayMs: 600 };
    signedIn = true;
    return { json: { id: 'me' } };
  },
  'DELETE **/sessions/current': () => {
    signedIn = false;
    return { status: 204 };
  },
  'GET **/devices': () => (signedIn ? { json: [] } : { status: 401 }),
  'GET **/legal': { json: [] },
  'GET **/events': { sse: [{ data: { state: 'done' } }, { drop: true }] },
  'GET **/qoe': { continue: true },
  'GET **/patched': { continue: true, patchJson: { total: 0 } },
  'GET **/proxy': async (_req, ctx) => ({ json: await (await ctx.fetch('https://h/x')).json() }),
});
void mocks;

defineMocks({
  'native account.signIn': async function* (_input, ctx) {
    const document = ctx.grantWebDocument('https://id.example/', { callbackUrl: 'example-app://signed-in' });
    yield { source: document.source };
    const callback: string = await document.result;
    return { callback };
  },
});
const root: RootMocks = mocks;
void root;

// A handler returns one answer per call: a sequence is a scenario field.
// @ts-expect-error sequence is not a mock answer
const sequence: MockAnswer = { sequence: [{ status: 200 }] };
// @ts-expect-error json and body are exclusive
const both: MockAnswer = { json: 1, body: 'x' };
void [sequence, both];
const handler: MockHandler = (req) => ({ json: { method: req.method, path: req.url.pathname } });
void handler;

// A grant names any part of the plugin's `lx`; its own flow and navigation are not the host's.
const grants = { app: {} } satisfies PluginGrants;
void grants;
// @ts-expect-error lx.plugin is the plugin's own flow control
const flow: PluginGrants = { plugin: {} };
// @ts-expect-error lx.nav is the plugin's own page stack
const nav: PluginGrants = { nav: {} };
void [flow, nav];

// An answer key no answer has fails where TypeScript checks no excess
// properties: in what a handler returns, sync or async.
let fast = true;
defineMocks({
  // @ts-expect-error delay is delayMs
  'GET **/a': () => ({ status: 200, delay: 250 }),
  // @ts-expect-error delay is delayMs
  'GET **/b': async () => (fast ? { json: [] } : { status: 503, delay: 250 }),
  // @ts-expect-error delay is delayMs
  'GET **/c': { status: 200, delay: 250 },
  'GET **/d': () => (fast ? { json: [], delayMs: 250 } : { status: 503 }),
});
fast = false;
