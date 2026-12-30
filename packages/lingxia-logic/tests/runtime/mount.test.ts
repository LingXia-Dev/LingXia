import assert from "node:assert/strict";
import { test } from "node:test";
import { definePage, defineStore, derive, lx, LxError, requirePlugin, type, type ActionContext, type PageChannel, type PageLike } from "@lingxia/logic";
import { createChannelMock, createLxMock, liveValue, mount, setLx, type LxMockOverrides } from "@lingxia/logic/testing";
import { lxNow } from "./fixtures/lx-now.mjs";
import attachPage from "./fixtures/attach-page.ts";
import kindsPage, { trace } from "./fixtures/kinds-page.ts";

test("an action that calls lx.pick.file runs against a mock lx", async () => {
  const picks: unknown[] = [];
  const overrides: LxMockOverrides = {
    pick: {
      file: async (options) => {
        picks.push(options);
        return { status: "ok", file: { path: "lx://temp/a.pdf", name: "a.pdf", size: 3, type: "application/pdf" } };
      },
    },
  };
  const lx = createLxMock(overrides);
  const mounted = await mount(attachPage, { lx });
  try {
    assert.equal(await mounted.actions.attach(), "ok");
    assert.equal(mounted.data.attached, "a.pdf");
    assert.deepEqual(picks, [{ filters: [{ extensions: ["pdf"] }] }]);
  } finally {
    await mounted.unmount();
  }
});

test("a member the mock was not given rejects E_NOT_SUPPORTED naming itself", async () => {
  const mounted = await mount(attachPage, { lx: createLxMock() });
  try {
    assert.equal(await mounted.actions.attach(), "failed");
    assert.equal(mounted.data.error, "E_NOT_SUPPORTED");
  } finally {
    await mounted.unmount();
  }
  const lx = createLxMock();
  await assert.rejects(lx.pick.file(), /lx\.pick\.file is not mocked/);
  assert.throws(() => lx.device.screen.get(), (error: { code?: string; message: string }) =>
    error.code === "E_NOT_SUPPORTED" && error.message.startsWith("lx.device.screen.get"));
  assert.throws(() => lx.app.info.appId, /lx\.app\.info\.appId is not mocked/);
});

test("unmount aborts page.signal", async () => {
  const mounted = await mount(attachPage, { lx: createLxMock() });
  const signal = mounted.page.signal;
  assert.equal(signal.aborted, false);
  await mounted.unmount();
  assert.equal(signal.aborted, true);
});

test("actions keep their kind: sync returns, async resolves, an async generator streams and closes", async () => {
  trace.length = 0;
  const mounted = await mount(kindsPage, { lx: createLxMock() });
  try {
    const added: number = mounted.actions.add(2);
    assert.equal(added, 2);
    assert.equal(await mounted.actions.save("a", 3), "ax3");
    const seen: number[] = [];
    for await (const n of mounted.actions.count(5)) {
      seen.push(n);
      if (n === 2) break;
    }
    assert.deepEqual(seen, [1, 2]);
    assert.equal(trace.includes("count closed"), true);
  } finally {
    await mounted.unmount();
  }
});

test("a page that declares errors mounts, and an action throws its app code with data", async () => {
  const shop = definePage({
    errors: type<{ OUT_OF_STOCK: { sku: string } }>(),
    actions: {
      async buy(sku: string) {
        throw new LxError("out of stock", { code: "OUT_OF_STOCK", data: { sku } });
      },
    },
  });
  const mounted = await mount(shop, { lx: createLxMock() });
  try {
    await assert.rejects(mounted.actions.buy("tea"), (error: LxError<"OUT_OF_STOCK", { sku: string }>) =>
      error instanceof LxError && error.code === "OUT_OF_STOCK" && error.data?.sku === "tea");
  } finally {
    await mounted.unmount();
  }
});

test("a member mount cannot host throws an LxError E_NOT_SUPPORTED", async () => {
  const mounted = await mount(kindsPage, { lx: createLxMock() });
  try {
    assert.throws(() => mounted.actions.video(), (error: LxError) =>
      error instanceof LxError && error.code === "E_NOT_SUPPORTED" && /page\.videoStream/.test(error.message));
  } finally {
    await mounted.unmount();
  }
});

test("a hook that throws unmounts the page and puts lx back", async () => {
  const before = createLxMock();
  setLx(before);
  try {
    await assert.rejects(mount(kindsPage, { params: { fail: "boom" }, lx: createLxMock() }), /boom/);
    assert.equal(lxNow(), before);
    const mounted = await mount(kindsPage, { lx: createLxMock() });
    await mounted.unmount();
    await mounted.unmount();
    assert.equal(lxNow(), before);
  } finally {
    setLx(undefined);
  }
});

test("pages mounted concurrently can share one lx or isolate distinct lx and plugin mocks", async () => {
  const shared = createLxMock();
  const first = await mount(kindsPage, { lx: shared });
  try {
    const second = await mount(kindsPage, { lx: shared });
    await second.unmount();
    assert.equal(lxNow(), shared, "the first page keeps its lx");
  } finally {
    await first.unmount();
  }

  const makeLx = (name: string) =>
    createLxMock({
      pick: {
        file: async () => {
          await new Promise<void>(resolve => setTimeout(resolve, 10));
          return { status: "ok", file: { path: `lx://temp/${name}`, name, size: 1, type: "application/pdf" } };
        },
      },
    });
  const pluginPage = definePage({
    data: { file: "", tag: "" },
    actions: page => ({
      async run() {
        const picked = await lx.pick.file();
        const pay = await requirePlugin("pay");
        const res = await pay.tag();
        page.set({
          file: picked.status === "ok" ? picked.file.name : "none",
          tag: String(res),
        });
      },
    }),
  });
  const [a, b] = await Promise.all([
    mount(pluginPage, { lx: makeLx("a.pdf"), plugins: { pay: { tag: () => "alpha" } } }),
    mount(pluginPage, { lx: makeLx("b.pdf"), plugins: { pay: { tag: () => "beta" } } }),
  ]);
  try {
    await Promise.all([a.actions.run(), b.actions.run()]);
    assert.deepEqual(a.data, { file: "a.pdf", tag: "alpha" });
    assert.deepEqual(b.data, { file: "b.pdf", tag: "beta" });
  } finally {
    await Promise.all([a.unmount(), b.unmount()]);
  }
});

test("unmount aborts the signal before onUnload and stops the page's timers", async () => {
  trace.length = 0;
  const mounted = await mount(kindsPage, { lx: createLxMock() });
  await new Promise<void>(resolve => setTimeout(() => resolve(), 20));
  await mounted.unmount();
  const ticks = trace.filter(entry => entry === "tick").length;
  assert.equal(ticks > 0, true);
  assert.equal(trace.includes("unload aborted=true"), true);
  await new Promise<void>(resolve => setTimeout(() => resolve(), 20));
  assert.equal(trace.filter(entry => entry === "tick").length, ticks);
});

const sleep = (ms: number) => new Promise<void>(resolve => setTimeout(() => resolve(), ms));

test("a timer the test started while a page is mounted survives unmount", async () => {
  const mounted = await mount(kindsPage, { lx: createLxMock() });
  const done = sleep(30);
  await mounted.unmount();
  await done;
});

test("unmounting one page leaves another page's interval running", async () => {
  trace.length = 0;
  const lx = createLxMock();
  const a = await mount(kindsPage, { lx });
  const b = await mount(kindsPage, { lx });
  try {
    a.actions.poll("a");
    b.actions.poll("b");
    await a.unmount();
    const before = trace.filter(entry => entry === "b").length;
    await sleep(30);
    assert.equal(trace.filter(entry => entry === "b").length > before, true);
  } finally {
    await b.unmount();
  }
});

test("a timer the page left running fails unmount, naming where it started, and is stopped", async () => {
  trace.length = 0;
  const mounted = await mount(kindsPage, { lx: createLxMock() });
  await mounted.actions.later();
  await assert.rejects(mounted.unmount(), (error: Error) =>
    /pages\/page\/index left 1 timeout running/.test(error.message) &&
    /timeout started at .*kinds-page\.ts:\d+/.test(error.message) &&
    /stop it when `page\.signal` aborts/.test(error.message));
  await sleep(40);
  assert.equal(trace.includes("late"), false);
});

test("leakedTimers: 'allow' resolves unmount and still stops the interval", async () => {
  trace.length = 0;
  const mounted = await mount(kindsPage, { lx: createLxMock(), leakedTimers: "allow" });
  mounted.actions.leak();
  await mounted.unmount();
  const leaks = trace.filter(entry => entry === "leak").length;
  await sleep(30);
  assert.equal(trace.filter(entry => entry === "leak").length, leaks);
});

// A helper in `logic/` takes the page structurally, without `any`.
function clearList(page: PageLike<{ list: number[] }>) {
  page.set({ list: [] });
}

test("page.set assigns whole keys, leaves the others, and refuses inside page.update", async () => {
  const setPage = definePage({
    data: { n: 0, label: "a", list: [1, 2] as number[] },
    actions: page => ({
      assign() { page.set({ n: 2, label: "b" }); },
      clear() { clearList(page); },
      nested() { page.update(() => { page.set({ n: 3 }); }); },
      notAnObject() { (page.set as (patch: unknown) => void)([1]); },
    }),
  });
  const mounted = await mount(setPage, { lx: createLxMock() });
  try {
    mounted.actions.assign();
    assert.deepEqual(mounted.data, { n: 2, label: "b", list: [1, 2] });
    mounted.actions.clear();
    assert.deepEqual(mounted.data.list, []);
    assert.throws(() => mounted.actions.nested(), /page\.set cannot be called inside page\.update/);
    assert.throws(() => mounted.actions.notAnObject(), /page\.set takes an object/);
    assert.equal(mounted.data.n, 2);
  } finally {
    await mounted.unmount();
  }
});

test("a page is given params while it is open, or loads with those given before its first show", async () => {
  const heard: unknown[] = [];
  const tabPage = definePage({
    params: type<{ item?: string }>(),
    data: {},
    setup: page => ({
      onLoad(params) { heard.push(["load", params.item]); },
      onParams(params) { heard.push(["params", params.item, page.params.item]); },
      onShow(...args: unknown[]) { heard.push(["show", ...args]); },
    }),
  });
  for (const visible of [true, false]) {
    const mounted = await mount(tabPage, { lx: createLxMock(), params: { item: "1" }, visible });
    try {
      if (!visible) await mounted.giveParams({ item: "2" });
      if (!visible) await mounted.show();
      await mounted.giveParams({ item: "3" });
      await mounted.hide();
      await mounted.show();
      const given = visible ? "1" : "2";
      assert.deepEqual(heard.splice(0), [["load", given], ["show"], ["params", "3", "3"], ["show"]]);
    } finally {
      await mounted.unmount();
    }
  }
});

test("a followed store is in the first data, follows each change, refuses page writes and stops at unmount", async () => {
  const session = defineStore({ userId: "u1", plan: "free" as "free" | "pro" }, { name: "session" });
  const seen: string[] = [];
  const page = definePage({
    data: { n: 0 },
    follow: { session, plan: session.pick(s => s.plan) },
    setup: p => {
      seen.push(p.data.plan);
      return {
        actions: {
          upgrade() { session.update(d => { d.plan = "pro"; }); },
          writePlan() { p.update(d => { (d as Record<string, unknown>).plan = "free"; }); },
        },
      };
    },
  });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    assert.deepEqual(seen, ["free"]);
    assert.deepEqual(mounted.data, { n: 0, session: { userId: "u1", plan: "free" }, plan: "free" });
    mounted.actions.upgrade();
    assert.equal(mounted.data.plan, "pro");
    assert.equal(mounted.data.session.plan, "pro");
    assert.throws(() => mounted.actions.writePlan(), /'plan' follows a Live; change its source/);
  } finally {
    await mounted.unmount();
  }
  session.set({ userId: "u2", plan: "free" });
  assert.equal(mounted.data.plan, "pro");
  await assert.rejects(
    mount(definePage({ data: { plan: "x" }, follow: { plan: session.pick(s => s.plan) } } as never), { lx: createLxMock() }),
    /'plan' is in both data and follow/,
  );
});

test("a derived Live recomputes from each source, notifies on a real change, and a page follows it", async () => {
  const override = defineStore(null as string | null, { name: "override" });
  const host = defineStore("en", { name: "host language" });
  let runs = 0;
  const language = derive([override, host], (o, l) => { runs += 1; return o ?? l; });
  assert.equal(language.get(), "en");
  const seen: string[] = [];
  const stop = language.watch(l => seen.push(l));
  host.set("fr");
  override.set("de");
  host.set("es");
  override.set(null);
  assert.deepEqual(seen, ["en", "fr", "de", "es"]);
  stop();
  const before = runs;
  host.set("it");
  assert.equal(runs, before, "an unwatched derive holds no source");
  assert.equal(language.get(), "it");

  const page = definePage({ follow: { language }, actions: {} });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    assert.equal(mounted.data.language, "it");
    override.set("ja");
    assert.equal(mounted.data.language, "ja");
  } finally {
    await mounted.unmount();
  }
});

const tick = () => new Promise<void>(resolve => setTimeout(() => resolve(), 0));

function deferred<T = void>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

test("a persisted store loads once, keeps initial when empty or failing, and a change before the load wins", async () => {
  const empty = defineStore({ n: 0 }, { persist: { load: async () => undefined, save: async () => {} } });
  assert.deepEqual(await empty.ready, { ok: true });
  assert.deepEqual(empty.get(), { n: 0 });

  const boom = new Error("disk");
  let fail = true;
  const failing = defineStore({ n: 0 }, {
    persist: { load: async () => { if (fail) throw boom; return { n: 7 }; }, save: async () => {} },
  });
  assert.deepEqual(await failing.ready, { ok: false, error: boom });
  assert.deepEqual(failing.get(), { n: 0 });
  fail = false;
  assert.deepEqual(await failing.reload(), { ok: true });
  assert.deepEqual(failing.get(), { n: 7 });

  const slow = deferred<{ n: number }>();
  const saves: unknown[] = [];
  const raced = defineStore({ n: 0 }, { persist: { load: () => slow.promise, save: async v => { saves.push(v); } } });
  raced.set({ n: 1 });
  slow.resolve({ n: 9 });
  assert.deepEqual(await raced.ready, { ok: true });
  assert.deepEqual(raced.get(), { n: 1 });
  assert.deepEqual(saves, [{ n: 1 }], "a loaded value is never written back");
});

test("following a derive over a persisted store before its load is no early read, and a failed load is logged", async () => {
  const warnings: unknown[][] = [];
  const warn = console.warn;
  console.warn = (...args: unknown[]) => { warnings.push(args); };
  try {
    const slow = deferred<{ n: number }>();
    const counts = defineStore({ n: 0 }, { persist: { load: () => slow.promise, save: async () => {} }, name: "counts" });
    const doubled = derive([counts], c => c.n * 2);
    const seen: number[] = [];
    const stop = doubled.watch(v => seen.push(v));
    slow.resolve({ n: 2 });
    await counts.ready;
    stop();
    assert.deepEqual(seen, [0, 4]);
    assert.deepEqual(warnings, [], "derive reads its sources through watch");

    const boom = new Error("disk");
    const failing = defineStore(0, { persist: { load: async () => { throw boom; }, save: async () => {} }, name: "failing" });
    await failing.ready;
    assert.equal(warnings.length, 1);
    assert.equal(/failing.*loading failed/.test(String(warnings[0][0])), true);
    assert.equal(warnings[0][1], boom);
  } finally {
    console.warn = warn;
  }
});

test("a persisted store's loaded is null while a load runs, then its result, for every follower", async () => {
  const first = deferred<number>();
  const again = deferred<number>();
  let calls = 0;
  const counter = defineStore(0, { persist: { load: () => (calls++ === 0 ? first.promise : again.promise), save: async () => {} } });
  const seen: unknown[] = [];
  counter.loaded.watch(l => seen.push(l));
  assert.equal(counter.loaded.get(), null);
  first.resolve(1);
  await counter.ready;
  const reloading = counter.reload();
  assert.equal(counter.loaded.get(), null);
  again.reject(new Error("gone"));
  const warn = console.warn;
  console.warn = () => {};
  try { await reloading; } finally { console.warn = warn; }
  assert.deepEqual(seen.map(l => (l === null ? null : (l as { ok: boolean }).ok)), [null, true, null, false]);
});

test("a persisted store saves one at a time with the newest value, and saved reports each finished save", async () => {
  const first = deferred();
  const saves: number[] = [];
  const reports: unknown[] = [];
  const boom = new Error("full");
  let failNext = false;
  const counter = defineStore(0, {
    persist: {
      load: async () => undefined,
      save: async v => {
        saves.push(v);
        if (saves.length === 1) await first.promise;
        if (failNext) throw boom;
      },
    },
  });
  await counter.ready;
  counter.saved.watch(r => reports.push(r));
  counter.set(1);                       // save(1) starts and waits
  await tick();
  counter.set(2);
  counter.set(3);                       // marks dirty; 2 is never saved
  assert.deepEqual(saves, [1]);
  first.resolve();
  await tick();
  assert.deepEqual(saves, [1, 3]);
  assert.deepEqual(reports, [{ ok: true }, { ok: true }, { ok: true }]);
  failNext = true;
  counter.set(4);
  await tick();
  assert.deepEqual(counter.saved.get(), { ok: false, error: boom });
  assert.equal(counter.get(), 4, "the value holds whatever the save did");
});

test("overlapping loads: only the newest publishes, whichever finishes first", async () => {
  const loads: ReturnType<typeof deferred<number>>[] = [];
  const counter = defineStore(0, { persist: { load: () => { const d = deferred<number>(); loads.push(d); return d.promise; }, save: async () => {} } });
  const values: number[] = [];
  counter.watch(v => values.push(v));
  const newer = counter.reload();
  await tick();
  loads[1].resolve(2);
  assert.deepEqual(await newer, { ok: true });
  loads[0].resolve(1);
  assert.deepEqual(await counter.ready, { ok: true });
  assert.equal(counter.get(), 2);
  assert.deepEqual(values, [0, 2]);
  assert.deepEqual(counter.loaded.get(), { ok: true });

  // The newest failing keeps the value; an older success after it publishes nothing.
  const warn = console.warn;
  console.warn = () => {};
  try {
    const older = counter.reload();
    const newest = counter.reload();
    await tick();
    loads[3].reject(new Error("gone"));
    assert.equal((await newest).ok, false);
    loads[2].resolve(9);
    await older;
  } finally { console.warn = warn; }
  assert.equal(counter.get(), 2);
  assert.equal(counter.loaded.get()?.ok, false);
});

test("a reload reads after the queued saves, and keeps a change its save did not store", async () => {
  let stored = 0;
  const saving = deferred();
  let failSave = false;
  const counter = defineStore(0, {
    persist: {
      load: async () => stored,
      save: async v => { await saving.promise; if (failSave) throw new Error("full"); stored = v; },
    },
  });
  await counter.ready;
  counter.set(1);
  const reloading = counter.reload();
  await tick();
  counter.set(2);                       // an edit while the reload waits for the save
  saving.resolve();
  assert.deepEqual(await reloading, { ok: true });
  assert.equal(counter.get(), 2);
  assert.equal(stored, 2);
  assert.deepEqual(counter.saved.get(), { ok: true });

  failSave = true;
  counter.set(3);
  const warn = console.warn;
  console.warn = () => {};
  let result;
  try { result = await counter.reload(); } finally { console.warn = warn; }
  assert.equal(result.ok, false);
  assert.equal(counter.get(), 3, "the unsaved change is kept");
  assert.equal(stored, 2);
});

test("persist: { key } reads and writes one lx.storage key", async () => {
  const stored = new Map<string, unknown>([["theme", "dark"]]);
  setLx(createLxMock({
    storage: {
      get: async (key: string) => stored.get(key),
      set: async (key: string, value: unknown) => { stored.set(key, value); },
    },
  } as never));
  try {
    const theme = defineStore("light", { persist: { key: "theme" } });
    assert.deepEqual(await theme.ready, { ok: true });
    assert.equal(theme.get(), "dark");
    theme.set("light");
    await tick();
    assert.equal(stored.get("theme"), "light");
    assert.throws(() => (theme.update as unknown as (recipe: () => void) => void)(() => {}), /theme: store\.update needs an object/);
  } finally {
    setLx(undefined);
  }
});

test("page.every waits for each run to end, pauses while hidden and runs a missed beat on show", async () => {
  const runs: number[] = [];
  let release: (() => void) | undefined;
  const page = definePage({
    setup: p => ({
      onLoad() {
        p.every(100, async () => {
          runs.push(runs.length);
          if (runs.length === 2) await new Promise<void>(resolve => { release = resolve; });
        });
      },
    }),
  });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    await mounted.advance(100);
    assert.deepEqual(runs, [0]);
    await mounted.advance(100);
    assert.deepEqual(runs, [0, 1]);
    await mounted.advance(500);
    assert.deepEqual(runs, [0, 1], "a slow run is never overlapped");
    release!();
    await mounted.advance(100);
    assert.deepEqual(runs, [0, 1, 2], "the next wait starts when the run ends");
    await mounted.hide();
    await mounted.advance(1000);
    assert.deepEqual(runs, [0, 1, 2], "paused while hidden");
    await mounted.show();
    await mounted.advance(0);
    assert.deepEqual(runs, [0, 1, 2, 3], "the missed beat runs on show");
    await mounted.advance(100);
    assert.deepEqual(runs, [0, 1, 2, 3, 4]);
  } finally {
    await mounted.unmount();
  }
});

test("page.after runs once, shown or not; whenHidden 'run' keeps every going; a failure is reported and the timer goes on; unload stops both", async () => {
  const seen: string[] = [];
  let late!: { cancel(): void };
  let api!: PageLike<{}> & { after(ms: number, fn: () => void): { cancel(): void } };
  const page = definePage({
    setup: p => {
      api = p as never;
      p.after(50, () => { seen.push("after"); });
      late = p.after(80, () => { seen.push("late"); });
      p.every(100, () => { seen.push("tick"); throw new Error("flaky"); }, { whenHidden: "run" });
      return {};
    },
  });
  const mounted = await mount(page, { lx: createLxMock(), unhandled: "allow" });
  await mounted.hide();
  late.cancel();
  await mounted.advance(250);
  assert.deepEqual(seen, ["after", "tick", "tick"]);
  assert.deepEqual(mounted.failures.map(f => [f.source, f.error.message]), [
    [{ kind: "hook", hook: "every" }, "flaky"],
    [{ kind: "hook", hook: "every" }, "flaky"],
  ]);
  await mounted.unmount();
  await mounted.advance(1000);
  assert.deepEqual(seen, ["after", "tick", "tick"], "unload stops every timer");
  api.after(10, () => { seen.push("after unload"); });
  await mounted.advance(100);
  assert.deepEqual(seen, ["after", "tick", "tick"], "a timer does not start after unload");
});

test("an unhandled hook failure is kept with its page, and unmount names it unless allowed", async () => {
  const page = definePage({
    setup: () => ({
      async onHide() { throw new Error("save draft failed"); },
    }),
  });
  const mounted = await mount(page, { lx: createLxMock(), name: "editor" });
  await assert.rejects(mounted.hide(), /save draft failed/);
  const [failure] = mounted.failures;
  assert.deepEqual(failure.source, { kind: "hook", hook: "onHide" });
  assert.equal(failure.page?.name, "editor");
  assert.equal(typeof failure.page?.instance, "string");
  assert.equal(failure.repeated, 0);
  await assert.rejects(mounted.unmount(), (error: Error) =>
    /pages\/editor\/index had 1 unhandled failure/.test(error.message)
      && /hook onHide: save draft failed/.test(error.message));

  const allowed = await mount(page, { lx: createLxMock(), unhandled: "allow" });
  await assert.rejects(allowed.hide());
  await allowed.unmount();
  assert.equal(allowed.failures.length, 1);
});

test("a store is one value for every page: an action's update reaches another page and a pick", async () => {
  const cart = defineStore({ items: [] as string[] }, { name: "cart" });
  const picks: number[] = [];
  const count = cart.pick(c => c.items.length);
  const stop = count.watch(n => picks.push(n));
  const shop = definePage({
    actions: () => ({
      add(item: string) { cart.update(d => { d.items.push(item); }); },
      clear() { cart.set({ items: [] }); },
    }),
  });
  const writer = definePage({
    data: { n: 0 },
    actions: page => ({
      inRecipe() { page.update(() => { cart.set({ items: ["x"] }); }); },
    }),
  });
  const lx = createLxMock();
  const a = await mount(shop, { lx });
  const b = await mount(writer, { lx });
  try {
    a.actions.add("tea");
    a.actions.add("tea");
    assert.deepEqual(cart.get(), { items: ["tea", "tea"] });
    assert.equal(Object.isFrozen(cart.get().items), true);
    assert.throws(() => b.actions.inRecipe(), /cart: store\.set cannot be called inside a page\.update or store\.update recipe/);
    a.actions.clear();
    assert.deepEqual(picks, [0, 1, 2, 0]);
    stop();
    a.actions.add("milk");
    assert.deepEqual(picks, [0, 1, 2, 0]);
    assert.equal(count.get(), 1);
  } finally {
    await a.unmount();
    await b.unmount();
  }
});

test("mount({ plugins }) mocks requirePlugin(alias) for the mounted page and cleans up on unmount", async () => {
  const checkoutPage = definePage({
    data: { status: "idle" as string },
    actions: (page) => ({
      async payOrder(orderId: string) {
        const pay = await requirePlugin("pay");
        const res = await pay.pay({ orderId });
        page.set({ status: String(res.status) });
        return res;
      },
    }),
  });
  const mounted = await mount(checkoutPage, {
    lx: createLxMock(),
    plugins: {
      pay: {
        pay: ({ orderId }: { orderId: string }) => ({ status: "paid", orderId }),
      },
    },
  });
  try {
    const res = await mounted.actions.payOrder("ord_99");
    assert.deepEqual(res, { status: "paid", orderId: "ord_99" });
    assert.equal(mounted.data.status, "paid");
  } finally {
    await mounted.unmount();
  }
  await assert.rejects(requirePlugin("pay"), (error: LxError) => error.code === "E_NOT_SUPPORTED");
});

test("a store watcher that throws or rejects, its first call included, reaches onError as a callback", async () => {
  const reports: unknown[] = [];
  const global = globalThis as { __LX_REPORT_FAILURE__?: unknown };
  const previous = global.__LX_REPORT_FAILURE__;
  global.__LX_REPORT_FAILURE__ = (failure: { source: unknown }) => reports.push(failure.source);
  try {
    const count = defineStore(0, { name: "count" });
    const stop = count.watch((n) => {
      throw new Error(`sync ${n}`);
    });
    const stopPick = count.pick((n) => n * 2).watch(async () => {
      throw new Error("async");
    });
    count.set(1);
    await new Promise<void>((resolve) => setTimeout(resolve, 0));
    stop();
    stopPick();
    // Throws report at once, rejections a microtask later.
    assert.deepEqual(reports, [
      { kind: "callback", api: "defineStore().watch" },
      { kind: "callback", api: "defineStore().watch" },
      { kind: "callback", api: "defineStore().pick().watch" },
      { kind: "callback", api: "defineStore().pick().watch" },
    ]);
  } finally {
    global.__LX_REPORT_FAILURE__ = previous;
  }
});

test("liveValue starts a watcher at its value and calls it once per change", () => {
  const zone = liveValue("Asia/Shanghai");
  const lx = createLxMock({ device: { timeZone: zone } });
  const seen: string[] = [];
  const controller = new AbortController();
  lx.device.timeZone.watch((value) => seen.push(value), { signal: controller.signal });
  zone.set("Asia/Shanghai");
  zone.set("Europe/Berlin");
  assert.equal(lx.device.timeZone.get(), "Europe/Berlin");
  controller.abort();
  zone.set("UTC");
  assert.deepEqual(seen, ["Asia/Shanghai", "Europe/Berlin"]);
});

test("refresh runs onRefresh as a pull does and rejects with its failure", async () => {
  let pulls = 0;
  const page = definePage({
    data: {},
    setup: () => ({
      onRefresh() {
        pulls += 1;
        if (pulls === 2) throw new LxError("offline", { code: "E_NETWORK" });
      },
    }),
  });
  const mounted = await mount(page, { lx: createLxMock(), unhandled: "allow" });
  try {
    await mounted.refresh();
    await assert.rejects(mounted.refresh(), (error: LxError) => error.code === "E_NETWORK");
    assert.equal(pulls, 2);
    // As in the runtime, nobody awaits a pull, so its failure also reaches onError.
    assert.deepEqual(mounted.failures.map((f) => f.source.kind === "hook" && f.source.hook), ["onRefresh"]);
  } finally {
    await mounted.unmount();
  }
});

test("a page without onRefresh refuses a refresh, as a device without pullToRefresh does", async () => {
  const page = definePage({
    data: { n: 0 },
    setup: (api) => ({ actions: { pull: () => api.refresh() } }),
  });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    await assert.rejects(mounted.refresh(), (error: LxError) => error.code === "E_INVALID_STATE");
    await assert.rejects(Promise.resolve().then(() => mounted.actions.pull()), (error: LxError) => error.code === "E_INVALID_STATE");
    // Typed only: never called.
    void (() => {
      // @ts-expect-error mounted.data is read-only, as page.data is
      mounted.data.n = 1;
    });
  } finally {
    await mounted.unmount();
  }
});

test("a mounted action gets { signal } as from the View, or the context the test passes", async () => {
  const heard: unknown[] = [];
  const page = definePage({
    data: {},
    actions: {
      async search(query: string, { signal }: ActionContext) {
        heard.push([query, signal.aborted]);
        await new Promise<void>((resolve) => signal.aborted ? resolve() : signal.addEventListener("abort", () => resolve()));
        heard.push("stopped");
      },
      refresh(_: void, { signal }: ActionContext) {
        heard.push(typeof signal.aborted === "boolean");
      },
    },
  });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    mounted.actions.refresh();
    const controller = new AbortController();
    const running = mounted.actions.search("tea", { signal: controller.signal });
    controller.abort();
    await running;
    assert.deepEqual(heard, [true, ["tea", false], "stopped"]);
  } finally {
    await mounted.unmount();
  }
});

test("a channel action runs against createChannelMock, played from the View's side", async () => {
  const page = definePage({
    data: {},
    actions: {
      async echo(params: { prefix: string }, channel: PageChannel<string, string>) {
        channel.onData((text) => {
          if (text === "bye") channel.close({ code: "E_INVALID_STATE", message: "done" });
          else channel.send(`${params.prefix}${text}`);
        });
      },
    },
  });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const mock = createChannelMock<string, string>();
    await mounted.actions.echo({ prefix: "> " }, mock.channel);
    mock.push("hi");
    assert.deepEqual(mock.sent, ["> hi"]);
    mock.push("bye");
    assert.equal(mock.isClosed, true);
    assert.equal(mock.error?.code, "E_INVALID_STATE");
    assert.equal((await mock.channel.closed).error?.code, "E_INVALID_STATE");
    assert.throws(() => mock.push("late"), (error: { code: string }) => error.code === "BRIDGE_STREAM_CLOSED");
  } finally {
    await mounted.unmount();
  }
});

test("env starts as mount says and a set reaches page.env watchers", async () => {
  const seen: string[] = [];
  const page = definePage({
    data: {},
    setup(page) {
      page.env.watch((env) => seen.push(`${env.sizeClass} ${env.canDock}`));
      return {};
    },
  });
  const mounted = await mount(page, { lx: createLxMock(), env: { canDock: true } });
  try {
    assert.deepEqual(mounted.page.env.get(), { sizeClass: "compact", canDock: true });
    mounted.env.set({ ...mounted.env.get(), sizeClass: "regular" });
    assert.deepEqual(mounted.page.env.get(), { sizeClass: "regular", canDock: true });
    assert.deepEqual(seen, ["compact true", "regular true"]);
  } finally {
    await mounted.unmount();
  }
  mounted.env.set({ sizeClass: "compact", canDock: false });
  assert.deepEqual(seen, ["compact true", "regular true"], "the page's watcher ends with it");
});

test("disposing a mounted page unmounts it", async () => {
  trace.length = 0;
  const mounted = await mount(kindsPage, { lx: createLxMock() });
  await mounted[Symbol.asyncDispose]();
  assert.equal(trace.includes("unload aborted=true"), true);
  await mounted.unmount();
});

test("a page used before setup returns throws an LxError, as in the runtime", async () => {
  let thrown: unknown;
  const page = definePage({
    data: {},
    setup(page) {
      try {
        void page.flush();
      } catch (error) {
        thrown = error;
      }
      return {};
    },
  });
  const mounted = await mount(page, { lx: createLxMock() });
  await mounted.unmount();
  assert.equal(thrown instanceof LxError && thrown.code === "E_INVALID_STATE", true);
});

test("store.update preserves frozen reference identity of untouched subtrees and rejects post-recipe draft writes", () => {
  const store = defineStore({
    kept: { deep: [1, 2, 3] },
    changed: { count: 0 },
  }, { name: "cow" });
  const beforeKept = store.get().kept;
  const beforeChanged = store.get().changed;
  let leakedDraft!: { count: number };

  store.update(d => {
    leakedDraft = d.changed;
    d.changed.count = 1;
  });

  assert.equal(store.get().kept, beforeKept, "untouched subtree keeps its exact reference");
  assert.equal(store.get().changed === beforeChanged, false);
  assert.equal(store.get().changed.count, 1);
  assert.equal(Object.isFrozen(store.get().changed), true);
  assert.throws(() => { leakedDraft.count = 2; }, /only usable inside the recipe/);
});

test("definePlugin validates plugin methods, freezes the API, and brands it", async () => {
  const { definePlugin } = await import("@lingxia/logic");
  const api = definePlugin({
    ping: () => "pong",
  });
  assert.equal(Object.isFrozen(api), true);
  assert.equal((api as Record<symbol, unknown>)[Symbol.for("lingxia.plugin")], true);
  assert.throws(() => definePlugin([] as never), /definePlugin takes an object/);
  assert.throws(() => definePlugin({ bad: 123 } as never), /'bad' must be a function/);
});

test("mount supports page.close(result), opener, surface, navigationBar, and orientation", async () => {
  const sent: unknown[] = [];
  const dialog = definePage({
    result: type<{ saved: boolean }>(),
    messages: type<{ out: { ping: string }; in: { pong: string } }>(),
    actions: page => ({
      configureChrome() {
        void page.navigationBar.update({ title: "Edit" });
        page.orientation.lock("landscape");
      },
      notifyOpener() {
        page.opener?.send({ ping: "ready" });
      },
      finish() {
        page.close({ saved: true });
      },
    }),
  });
  const mounted = await mount(dialog, {
    lx: createLxMock(),
    opener: { send: msg => sent.push(msg) },
    surface: { kind: "page", placement: "float" },
  });
  try {
    assert.equal(mounted.closed, false);
    assert.equal(mounted.result, null);
    assert.equal(mounted.page.surface?.placement, "float");
    mounted.actions.configureChrome();
    await tick();
    assert.deepEqual(mounted.navigationBar, [{ title: "Edit" }]);
    assert.equal(mounted.orientation, "landscape");
    mounted.actions.notifyOpener();
    assert.deepEqual(sent, [{ ping: "ready" }]);
    mounted.actions.finish();
    await tick();
    assert.equal(mounted.closed, true);
    assert.deepEqual(mounted.result, { status: "ok", value: { saved: true } });
  } finally {
    await mounted.unmount();
  }
});


test("visible: false mounts a preloaded tab, and its first show enters it", async () => {
  const calls: string[] = [];
  const page = definePage({
    setup(page) {
      page.visible.watch((v) => calls.push(`visible ${v}`));
      page.focused.watch((f) => calls.push(`focused ${f}`));
      return {
        onLoad(params) { calls.push(`load ${JSON.stringify(params)}`); },
        onShow() { calls.push("show"); },
        onReady() { calls.push("ready"); },
      };
    },
  });
  const mounted = await mount(page, { visible: false, focused: false, params: { tab: 1 } });
  assert.deepEqual(calls, ["visible false", "focused false"]);
  await mounted.show();
  assert.deepEqual(calls.slice(2), ['load {"tab":1}', "visible true", "show", "ready"]);
  mounted.setFocused(true);
  await mounted.show();
  assert.deepEqual(calls.slice(6), ["focused true", "show"]);
  await mounted.unmount();
});

test("store.update commits moved children and validates inserted objects even after a read", () => {
  const rows = defineStore([{ info: { n: 1 } }, { info: { n: 2 } }]);
  rows.update(d => { d[0].info.n = 9; d.reverse(); });
  assert.deepEqual(rows.get().map(row => row.info.n), [2, 9]);
  const external = { info: { n: 3 } };
  rows.update(d => { d.push(external); void d[2].info.n; });
  external.info.n++;
  assert.equal(rows.get()[2].info.n, 3);
  assert.equal(Object.isFrozen(rows.get()[2].info), true);
  assert.throws(() => rows.update(d => { d.push(new Date() as never); void d[3]; }), /JSON data/);
  const bag = defineStore({} as Record<string, { n: number }>);
  bag.update(d => { d.a = { n: 1 }; d.a.n++; d.b = d.a; });
  assert.deepEqual(bag.get(), { a: { n: 2 }, b: { n: 2 } });
});

test("nested writes supersede stale notifications and respect unsubscription", () => {
  const count = defineStore(0);
  let stop = () => {};
  count.watch(n => {
    if (n === 1) count.set(2);
    if (n === 2) stop();
  });
  const calls: number[] = [];
  stop = count.watch(n => calls.push(n));
  const total = count.pick(n => n * 10);
  const doubled = derive([total], n => n * 2);
  const values: number[] = [];
  doubled.watch(n => values.push(n));
  count.set(1);
  assert.deepEqual(calls, [0]);
  assert.deepEqual(values, [0, 40]);
  assert.equal(total.get(), 20);
  assert.equal(doubled.get(), 40);
});

test("follow keeps the latest value after a synchronous nested write", async () => {
  const count = defineStore(0);
  count.watch(n => { if (n === 1) count.set(2); });
  const page = definePage({ follow: { count, total: count.pick(n => n * 10) }, actions: {} });
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    count.set(1);
    assert.equal(mounted.data.count, 2);
    assert.equal(mounted.data.total, 20);
  } finally {
    await mounted.unmount();
  }
});

test("array mutators keep returning draft rows through moves and chained edits", () => {
  const rows = defineStore([{ info: { n: 2 } }, { info: { n: 1 } }]);
  rows.update(d => {
    d.reverse()[0].info.n = 5;
    d.sort((a, b) => a.info.n - b.info.n);
    const [removed] = d.splice(1, 1);
    removed.info.n++;
    d.unshift(removed);
  });
  assert.deepEqual(rows.get().map(row => row.info.n), [6, 2]);
  assert.equal(Object.isFrozen(rows.get()[0].info), true);
});

test("a nested write publishes only the committed draft to later subscribers", () => {
  const queue = defineStore({ rows: [{ n: 0 }, { n: 1 }] });
  const original = queue.get();
  const seen: number[] = [];
  const before: number[] = [];
  const early = queue.watch(({ rows }) => before.push(rows[0].n));
  const stop = queue.watch(({ rows }) => {
    if (rows[0].n === 1) queue.update(draft => {
      const moved = draft.rows.shift()!;
      moved.n++;
      draft.rows.unshift(moved);
    });
  });
  const observe = (value: typeof original) => { seen.push(value.rows[0].n); };
  const spent = queue.watch(observe);
  spent();
  seen.length = 0;
  const off = queue.watch(observe);
  spent();
  queue.update(draft => { draft.rows.reverse(); });
  off();
  stop();
  queue.update(draft => { draft.rows[0].n++; });
  early();
  assert.deepEqual(before, [0, 1, 2, 3]);
  assert.deepEqual(seen, [0, 2]);
  assert.deepEqual(original.rows, [{ n: 0 }, { n: 1 }]);
  assert.deepEqual(queue.get().rows, [{ n: 3 }, { n: 0 }]);
});

test("mock device metadata survives a page data snapshot", () => {
  const info = Object.freeze({ brand: "Acme", model: "M-42" });
  const mock = createLxMock({ device: { info } });
  assert.deepEqual({ ...mock.device.info }, info);
  assert.deepEqual(JSON.parse(JSON.stringify(mock.device.info)), info);
  assert.throws(() => mock.device.info.os, /lx\.device\.info\.os is not mocked/);
});
