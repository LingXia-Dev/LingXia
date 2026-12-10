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
