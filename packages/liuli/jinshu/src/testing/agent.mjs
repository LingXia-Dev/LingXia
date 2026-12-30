import { createJinshuTools } from '../source/index.ts';

/** A `JinshuToolCall` as a host would fill it in. */
export function agentCall(overrides = {}) {
  return {
    caller: { appId: 'helper', name: 'Helper' },
    conversation: 'conv-1',
    agent: 'Codex',
    language: 'en-US',
    signal: new AbortController().signal,
    ...overrides,
  };
}

/** Tools over fixed sources, called the way the host calls them: assess, then run. */
export function toolsOver(sources, options = {}) {
  const tools = createJinshuTools({
    documents: { open: async key => sources[key] ?? null, peek: key => sources[key] },
    list: query => Object.entries(sources)
      .filter(([, s]) => (s.getState().doc.title ?? '').includes(query))
      .map(([key, s]) => ({ key, title: s.getState().doc.title ?? '' })),
    pageOf: key => `pages/doc?key=${key}`,
    ...options,
  });
  const call = (name, args, as = agentCall()) => tools.find(t => t.name === name).run(args, as);
  return {
    tools,
    assess: (name, args, as = agentCall()) => tools.find(t => t.name === name).assess(args, as),
    call,
    /** Edits as an agent that has just read the whole document. */
    async edit(args, as) {
      await call('jinshu_read', { key: args.key, since: 0 }, as);
      return call('jinshu_edit', args, as);
    },
  };
}
