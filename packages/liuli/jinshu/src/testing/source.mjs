/** One source alone, as `createJinshuSources` makes it, and its state in the words tests ask in. */
import { internals } from '../source/internal.ts';
import { createJinshuSource as create } from '../source/source.ts';

/** Without a `load`, a test's source starts as `defaultDoc` or `defaultText`, stored as `defaultVersion`. */
export function createJinshuSource({ defaultDoc, defaultText, defaultVersion = 'v1', ...options }) {
  return create(options, { ...(defaultDoc ? { doc: defaultDoc } : {}), ...(defaultText === undefined ? {} : { text: defaultText }), version: defaultVersion });
}

/** Opens the stored document, as the first `open` of its key does. */
export const loadFirst = source => internals(source).load();

/** Answers one page's channel, as `documents.serve` does for its key. */
export const serveOn = (source, params, channel) => (source.serve ?? internals(source).serve)(params, channel);

/** Applies a batch as whoever its `origin` names. */
export const applyBatch = (source, batch) => internals(source).apply(batch);

/** The agent handle of a whole `origin`, as the agent tools hold one. */
export const agentAs = (source, origin) => internals(source).agentAs(origin);

const waitingOf = kind => source => source.getState().waiting.filter(item => item.kind === kind);
export const suggestionsOf = source => waitingOf('suggestion')(source).map(({ suggestion }) => suggestion);
export const conflictOf = source => waitingOf('conflict')(source)[0];
export const asideOf = source => source.getState().waiting.find(({ kind }) => kind === 'displaced-words' || kind === 'aside-draft');
/** Answers the first thing kept aside, or the one with `id`. */
export const answerAside = (source, answer, id = asideOf(source).id) => (asideOf(source)?.kind === 'displaced-words' ? source.answerDisplacedWords(id, answer) : source.answerAsideDraft(id, answer));
export const restoredOf = source => waitingOf('restored-draft')(source)[0];
export const saveRequestOf = source => waitingOf('save-request')(source)[0];
export const wouldDropOf = source => waitingOf('would-drop')(source)[0]?.lines;
export const isSafe = source => source.getState().unsaved !== 'in-memory';

/** Settles the open conflict. */
export const settleConflict = (source, answer, options) => source.answerConflict(conflictOf(source)?.id ?? 'none', answer, options);

/** A page's channel: what the source sent is in `sent`, `emit` sends as the page. Asked for its fields it answers at once, as a page does, but while a field has words it did not send. */
export function fakeChannel() {
  const sent = [];
  const handlers = new Set();
  let isTyping = false;
  let settle;
  const closed = new Promise(resolve => (settle = resolve));
  const emit = msg => {
    if (msg.t === 'typing') isTyping = true;
    if (msg.t === 'ops' || (msg.t === 'flushed' && !msg.isHeld && !msg.isOpen)) isTyping = false;
    [...handlers].forEach(fn => fn(msg));
  };
  return {
    closed,
    sent,
    send(msg) {
      sent.push(msg);
      if (msg.t === 'flush') queueMicrotask(() => isTyping || emit({ t: 'flushed', ask: msg.ask }));
    },
    onData: fn => (handlers.add(fn), () => handlers.delete(fn)),
    emit,
    close: () => (settle({}), closed),
  };
}
