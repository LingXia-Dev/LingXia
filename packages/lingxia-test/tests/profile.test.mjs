import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createWorld, installFakeHost, startWaits } from "./helpers/fake-host.mjs";
import { test as lxTest } from "../dist/index.js";
import { reset, run } from "../dist/runner.js";

afterEach(() => {
  reset();
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  delete globalThis.lx;
});

/** Mirrors the host: an isolated app's data, closed-copy checkpoints. */
function fakeProfile(world, options = {}) {
  const profile = {
    data: { value: 0 },
    checkpoints: new Map(),
    calls: [],
    async checkpoint() {
      profile.calls.push(["checkpoint", world.navCalls.length]);
      const id = `cp-${profile.checkpoints.size + 1}`;
      profile.checkpoints.set(id, structuredClone(profile.data));
      return id;
    },
    async restore(id, restoreOptions) {
      profile.calls.push(restoreOptions === undefined ? ["restore", id] : ["restore", id, restoreOptions]);
      if (options.failRestore) throw Object.assign(new Error("reopen failed"), { code: "E_INTERNAL" });
      // Keys the globs match keep their current state (exact names here).
      const keep = restoreOptions?.keep ?? [];
      const current = profile.data;
      profile.data = structuredClone(profile.checkpoints.get(id));
      for (const key of keep) {
        if (key in current) profile.data[key] = current[key];
        else delete profile.data[key];
      }
      if (options.oldHost) return undefined;
      return { kept: keep.filter((key) => key in current) };
    },
    async drop(id) {
      profile.calls.push(["drop", id]);
      profile.checkpoints.delete(id);
    },
  };
  world.app.profile = profile;
  return profile;
}

test("restoreProfile rolls a spec's writes back before the next spec", async () => {
  const world = createWorld();
  const profile = fakeProfile(world);
  installFakeHost(world);
  let seenByBodyDefer;
  let seenBySecond;

  lxTest("writes", { restoreProfile: true }, async (t) => {
    profile.data.value = 42;
    t.defer(() => { seenByBodyDefer = profile.data.value; });
  });
  lxTest("reads", async () => {
    seenBySecond = profile.data.value;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(seenByBodyDefer, 42, "the spec's own cleanup runs before the rollback");
  assert.equal(seenBySecond, 0);
  assert.deepEqual(profile.calls.map(([name]) => name), ["checkpoint", "restore", "drop"]);
  assert.equal(profile.checkpoints.size, 0);
  // The checkpoint is taken before the implied relaunch.
  assert.equal(profile.calls[0][1], 0);
  assert.deepEqual(startWaits(world.navCalls.filter(([name]) => name === "reset"), 30_000), [["reset", { page: "home", waitUntil: "ready", timeoutMs: "left" }]],
    "restoreProfile relaunches on the home page");
  const traced = report.cases[0].steps.map((step) => step.name);
  assert.ok(traced.includes("profile.checkpoint") && traced.includes("profile.restore"));
});

test("restoreProfile relaunches on the spec's start page, after the checkpoint", async () => {
  const world = createWorld();
  const profile = fakeProfile(world);
  installFakeHost(world);
  let landed;
  lxTest("on detail", { restoreProfile: true, start: { page: "detail", params: { id: "d1" } } }, async (t) => {
    landed = (await t.app.nav.current()).name;
  });
  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(landed, "detail");
  assert.deepEqual(startWaits(world.navCalls, 30_000), [["reset", { page: "detail", params: { id: "d1" }, waitUntil: "ready", timeoutMs: "left" }]]);
  assert.equal(profile.calls[0][0], "checkpoint");
  assert.equal(profile.calls[0][1], 0, "the checkpoint is taken before the relaunch");
});

test("a failed rollback stops the run instead of leaking data", async () => {
  const world = createWorld();
  const profile = fakeProfile(world, { failRestore: true });
  const { events } = installFakeHost(world);
  let secondRan = false;

  lxTest("writes", { restoreProfile: true }, async () => {});
  lxTest("would see stale data", async () => { secondRan = true; });

  const report = await run();
  assert.equal(secondRan, false);
  assert.equal(report.partial, true);
  assert.equal(report.cases[0].status, "failed");
  assert.equal(report.cases[0].error.phase, "defer");
  assert.equal(report.cases[1].status, "skipped");
  assert.match(report.cases[1].reason, /^Not run: "writes" could not roll the app's data back \(restoreProfile\); a later test would run on its data\. Restart the run\.$/);
  assert.equal(profile.checkpoints.size, 0, "the failed rollback's checkpoint is dropped too");
  const stopped = events.filter((event) => event.type === "diagnostic" && event.phase === "run_stopped");
  assert.equal(stopped.length, 1, JSON.stringify(events.filter((event) => event.type === "diagnostic")));
  assert.equal(stopped[0].message, `"writes" could not roll the app's data back (restoreProfile); a later test would run on its data. The remaining tests are not run.`);
});

test("an abandoned restoreProfile spec stops the run with the abandon reason, not a rollback failure", async () => {
  const world = createWorld();
  const profile = fakeProfile(world);
  const { events } = installFakeHost(world);
  let secondRan = false;

  lxTest("hangs", { restoreProfile: true, timeout: 40, forensics: false }, async () => {
    setInterval(() => {}, 100);
    await new Promise(() => {});
  });
  lxTest("would see its data", async () => { secondRan = true; });

  const report = await run();
  assert.equal(secondRan, false);
  assert.deepEqual(report.cases.map((item) => item.status), ["timeout", "skipped"]);
  // Its cleanup, the rollback included, never ran: the body is still running.
  assert.ok(!profile.calls.some(([name]) => name === "restore"));
  assert.match(report.cases[1].reason, /^Not run: "hangs" left its timed-out body pending: .*interval setInterval 100ms/);
  assert.doesNotMatch(report.cases[1].reason, /could not roll the app's data back/);
  const stopped = events.filter((event) => event.type === "diagnostic" && event.phase === "run_stopped");
  assert.equal(stopped.length, 1, JSON.stringify(events.filter((event) => event.type === "diagnostic")));
  assert.match(stopped[0].message, /^"hangs" left its timed-out body pending: .*The run stopped: abandoned code can resume/);
  assert.doesNotMatch(stopped[0].message, /roll the app's data back/);
});

test("restoreProfile outside an isolated run fails before the body", async () => {
  const world = createWorld();
  world.app.profile = {
    async checkpoint() {
      throw Object.assign(new Error("profile rollback needs an isolated run (lxdev test --profile)"),
        { code: "E_PROFILE_NOT_ISOLATED" });
    },
  };
  installFakeHost(world);
  let bodyRan = false;

  lxTest("needs isolation", { restoreProfile: true }, async () => { bodyRan = true; });

  const report = await run();
  assert.equal(bodyRan, false);
  assert.equal(report.cases[0].status, "failed");
  assert.equal(report.cases[0].error.phase, "beforeEach");
  assert.equal(report.cases[0].error.code, "E_PROFILE_NOT_ISOLATED");
});

test("t.app.profile re-selects the app after a switch", async () => {
  const world = createWorld();
  fakeProfile(world);
  let selections = 0;
  installFakeHost(world);
  const automation = globalThis.lx.automation;
  globalThis.lx.automation = () => {
    const root = automation();
    return { ...root, lxapp: (...args) => { selections += 1; return root.lxapp(...args); } };
  };

  lxTest("manual", async (t) => {
    const before = selections;
    const checkpoint = await t.app.profile.checkpoint();
    assert.deepEqual(checkpoint, { id: "cp-1" });
    assert.deepEqual(await t.app.profile.restore(checkpoint), { kept: [] });
    assert.equal(await t.app.profile.drop(checkpoint), undefined);
    assert.equal(selections - before, 2, "checkpoint and restore each re-select the app");
    // The id alone still names it.
    const again = await t.app.profile.checkpoint();
    await t.app.profile.restore(again.id);
    await t.app.profile.drop(again.id);
    await t.reject(() => t.app.profile.restore({}), { message: /needs the checkpoint t\.app\.profile\.checkpoint\(\) resolved/ });
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
});

test("a saved t.app, and any part of it, follows the app a profile switch reopened", async () => {
  const world = createWorld();
  const profile = fakeProfile(world);
  world.add({ testId: "save" });
  installFakeHost(world);
  // Each selection is a driver of the running instance; a switch reopens the
  // app as a new instance, and the old drivers stop reaching it.
  let instance = 1;
  const reopen = (op) => async (...args) => { const result = await op(...args); instance += 1; return result; };
  profile.checkpoint = reopen(profile.checkpoint);
  profile.restore = reopen(profile.restore);
  const automation = globalThis.lx.automation;
  globalThis.lx.automation = () => {
    const root = automation();
    const lxapp = (...args) => {
      const selected = instance;
      const live = (value) => new Proxy(value, {
        get(target, prop) {
          const member = Reflect.get(target, prop, target);
          if (typeof member === "function") {
            return (...callArgs) => {
              if (selected !== instance && prop !== "checkpoint" && prop !== "restore") {
                return Promise.reject(Object.assign(new Error(`instance ${selected} is closed`), { code: "E_INTERNAL" }));
              }
              return member.apply(target, callArgs);
            };
          }
          return member && typeof member === "object" ? live(member) : member;
        },
      });
      return live(root.lxapp(...args));
    };
    return { ...root, lxapp };
  };
  const seen = {};

  lxTest("follows", async (t) => {
    const app = t.app;
    const { view, logic, nav } = app;
    const save = view.testId("save");
    seen.same = t.automation.lxapp("demo-app") === app;
    const checkpoint = await app.profile.checkpoint();
    await save.click();
    await nav.current();
    await view.screenshot();
    await app.info();
    seen.data = await logic.eval(() => 1);
    await t.automation.lxapp("demo-app").profile.restore(checkpoint);
    await save.click();
    seen.instance = instance;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(seen.same, true, "t.automation.lxapp(id) of the pinned app is t.app");
  assert.equal(seen.instance, 3);
});

test("a fixture app follows the instance lxapps.restart replaced", async () => {
  const world = createWorld();
  // Each selection is a driver of the instance running then; restart starts a
  // new one and the old drivers stop reaching it.
  let instance = 1;
  // Callable, as a Rong host object is.
  const lxapps = Object.assign(function lxapps() {}, { async restart() { instance += 1; } });
  installFakeHost(world, { lxapps });
  const automation = globalThis.lx.automation;
  globalThis.lx.automation = () => {
    const root = automation();
    // Shaped like a Rong driver: `nav` is a getter on the prototype that
    // returns a callable namespace. Each driver reaches only its instance.
    const lxapp = (...args) => {
      const selected = instance;
      const base = root.lxapp(...args);
      const alive = () => {
        if (selected !== instance) throw Object.assign(new Error(`instance ${selected} is closed`), { code: "E_INTERNAL" });
      };
      const proto = {
        get nav() {
          alive();
          return Object.assign(function nav() {}, { current: async () => { alive(); return base.nav.current(); } });
        },
      };
      return new Proxy(Object.create(proto), {
        get: (target, prop, receiver) => prop in proto ? Reflect.get(target, prop, receiver) : Reflect.get(base, prop, base),
      });
    };
    // A getter returning a callable namespace, as the host's tiers are.
    return Object.defineProperty({ lxapp }, "lxapps", { get: () => lxapps, enumerable: true });
  };

  lxTest("follows", { app: "demo-app" }, async (t) => {
    const before = t.app;
    await before.nav.current();
    await t.automation.lxapps.restart({ app: "demo-app" });
    await t.automation.lxapp("demo-app").nav.current();
    await before.nav.current();
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(instance, 2);
});

test("restoreProfile keep carries chosen keys over the rollback", async () => {
  const world = createWorld();
  const profile = fakeProfile(world);
  profile.data.token = "t0";
  installFakeHost(world);
  let seen;

  lxTest("rotates the token", { restoreProfile: { keep: ["token"] } }, async () => {
    profile.data.value = 42;
    profile.data.token = "t1";
  });
  lxTest("reads", async () => {
    seen = { ...profile.data };
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.deepEqual(seen, { value: 0, token: "t1" });
  assert.deepEqual(profile.calls[1], ["restore", "cp-1", { keep: ["token"] }]);
  const restore = report.cases[0].steps.find((step) => step.name === "profile.restore");
  assert.equal(restore.detail, "cp-1 keep token");
});

test("restoreProfile rejects a malformed keep at registration", () => {
  assert.throws(() => lxTest("bad", { restoreProfile: { keep: "auth.*" } }, async () => {}), TypeError);
  assert.throws(() => lxTest("bad", { restoreProfile: { keep: [""] } }, async () => {}), TypeError);
  assert.throws(() => lxTest("bad", { restoreProfile: {} }, async () => {}), TypeError);
});

test("a relaunched app's own reads land before the spec body, and one still running is named, not failed", async () => {
  const world = createWorld();
  fakeProfile(world);
  const idleCalls = [];
  let bodyAfterIdle = false;
  world.app.network = {
    async idle(options) {
      idleCalls.push([options, world.navCalls.length]);
      return { idle: false, waitedMs: 3000, pending: [{ method: "GET", url: "https://api.test/home", ageMs: 3100 }] };
    },
  };
  const host = installFakeHost(world);

  lxTest("relaunches", { restoreProfile: true }, async () => {
    bodyAfterIdle = idleCalls.length === 1;
  });
  lxTest("does not", async () => {});

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.ok(bodyAfterIdle, "the body runs after the wait");
  assert.equal(idleCalls.length, 1, "a spec that does not relaunch does not wait");
  assert.deepEqual(idleCalls[0][0], { timeoutMs: 10_000 });
  assert.ok(world.navCalls.slice(0, idleCalls[0][1]).some(([name]) => name === "reset"), "after the relaunch");
  const named = host.events.filter((event) => event.type === "diagnostic" && event.phase === "network");
  assert.equal(named.length, 1);
  assert.match(named[0].message, /GET https:\/\/api\.test\/home \(3100 ms\)/);
});
