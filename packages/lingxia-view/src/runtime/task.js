// Page tasks: once its module has evaluated, every entry the host makes into a page, and the
// microtasks it drains there, runs as that page's task. Module top level runs as no page's.
let evaluated = false;

export const inPageTask = () => evaluated;

/** The host's mark around a module's evaluation: false before it runs, true once it has. */
export function setPageTasks(on) { evaluated = on === true; }

// `scheduler.yield()`: resolves on the page's next task, which the host runs on its next turn,
// hidden or not, ahead of the next frame.
let yields = [];
export const scheduler = Object.freeze({
  yield() {
    return new Promise(resolve => {
      if (!yields.length) globalThis.__lingxiaYield?.();
      yields.push(resolve);
    });
  },
});

/** Host: this page's next task. Resolves every yield asked before it. */
export function runYields() {
  const due = yields;
  yields = [];
  for (const resolve of due) resolve();
  return due.length;
}

/** Native, after a page task ran past 1 s. */
export function longTask(ms) {
  globalThis.__lingxiaWarn?.(`VIEW_PERF: a page task ran ${Math.round(ms)} ms, past 1 s: yield with scheduler.yield() or setTimeout between chunks`);
}

// Pending `onContext` calls: while one is, the page's tasks get the longer window to load in.
let loading = 0;
export function contextLoading(delta) {
  const was = loading > 0;
  loading = Math.max(0, loading + delta);
  if (was !== loading > 0) globalThis.__lingxiaTaskWindow?.(loading > 0);
}
