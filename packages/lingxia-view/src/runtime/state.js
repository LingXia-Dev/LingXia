// The render in progress and the committed page, shared by hooks, resolution and encoding.
import { mark, unmark, LOCAL } from './host-words.js';
export const render = { active: false, candidate: null, scope: null, view: null, lookupLocals: null, collectors: [], site: null, thrown: '',
  // The compiled key path of the hook call now running, from the scope's own root.
  hookPath: [],
  // Dev builds: the hook signature of the component now rendering, which new cells record.
  sig: undefined,
  // Memo: committed subtrees to recall, open component frames, and counters subtrees compare.
  recall: null, frames: [], lists: 0, cellReads: 0, contextReads: 0,
  // The providers visible to the component or row factory now running.
  contexts: undefined };
// The host reads whether a local update or an invalidation waits from its LOCAL mark.
const local = () => { if (page.updates.size > 0 || invalidated) mark(LOCAL); else unmark(LOCAL); };
class Updates extends Map {
  // Counts every write, so a task can tell whether it changed state (the motion guard).
  writes = 0;
  set(cell, value) { super.set(cell, value); this.writes++; mark(LOCAL); return this; }
  delete(cell) { const had = super.delete(cell); local(); return had; }
  clear() { super.clear(); local(); }
}
let invalidated = false;
// `pending`: the cells of a frame rendered but not committed, so one that renders again before any commit keeps
// the updates a handler made to them.
// `swap`: a dev hot swap's scope signatures until the swapped-in module's first commit.
export const page = { committed: null, locals: new Map(), pending: new Map(), callbacks: new Map(), updates: new Updates(), resources: new Map(), swap: null,
  get invalidated() { return invalidated; }, set invalidated(on) { invalidated = on; local(); } };

export function outsideRender(what) {
  if (render.active) throw Error(`VIEW_RENDER: ${what} during render`);
}
