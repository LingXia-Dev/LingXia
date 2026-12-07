// The render in progress and the committed page, shared by hooks, resolution and encoding.
export const render = { active: false, candidate: null, scope: null, view: null, lookupLocals: null, collectors: [], site: null, thrown: '',
  // The compiled key path of the hook call now running, from the scope's own root.
  hookPath: [],
  // Memo: committed subtrees to recall, open component frames, and counters subtrees compare.
  recall: null, frames: [], lists: 0, cellReads: 0, contextReads: 0,
  // The providers visible to the component or row factory now running.
  contexts: undefined };
// `pending`: the cells of a frame rendered but not committed, so one that renders again before any commit keeps
// the updates a handler made to them.
export const page = { committed: null, locals: new Map(), pending: new Map(), callbacks: new Map(), updates: new Map(), resources: new Map() };

export function outsideRender(what) {
  if (render.active) throw Error(`VIEW_RENDER: ${what} during render`);
}
