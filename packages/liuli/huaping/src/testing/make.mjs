// Small drawings and a page's end of a channel, for tests.
import { applyOps, emptyDrawing } from '../schema/index.ts';
import { DEFAULT_STYLE, newLinear, newShape, newText } from '../edit/create.ts';
import { addOps, textOps } from '../edit/edit.ts';
import { bindTo } from '../geometry/binding.ts';
import { centerOf } from '../geometry/box.ts';
import { roughMeter } from '../geometry/text.ts';

/** Applies ops that must be taken. */
export function run(drawing, ops, options) {
  const { drawing: next, problems } = applyOps(drawing, ops, options);
  if (problems.length) throw new Error(problems.map(({ message }) => message).join('\n'));
  return next;
}

export const byId = (drawing, id) => drawing.elements.find(element => element.id === id);

export const shape = (id, type, x, y, width, height, style = {}) => ({ ...newShape(type, { x, y, width, height }, { ...DEFAULT_STYLE, ...style }), id, seed: 7 });

export const labeled = (drawing, id, text, labelId) =>
  run(drawing, textOps(drawing, id, text, roughMeter, container => ({ ...newText(text, { x: 0, y: 0 }, DEFAULT_STYLE, container), id: labelId, seed: 7 })));

export function arrowBetween(drawing, id, from, to, style = {}) {
  const [a, b] = [byId(drawing, from), byId(drawing, to)];
  const line = newLinear('arrow', [centerOf(a), centerOf(b)], { ...DEFAULT_STYLE, ...style });
  return run(drawing, addOps(drawing, [{ ...line, id, seed: 7, startBinding: bindTo(a, centerOf(a)), endBinding: bindTo(b, centerOf(b)) }], roughMeter));
}

/** Login -> Session, with labels. */
export function flow() {
  let drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('login', 'rectangle', 0, 0, 180, 80), shape('session', 'rectangle', 400, 0, 180, 80)], roughMeter));
  drawing = labeled(drawing, 'login', 'Login', 'login-text');
  drawing = labeled(drawing, 'session', 'Session', 'session-text');
  return arrowBetween(drawing, 'arrow', 'login', 'session');
}

/** A page's end of the channel. It takes the pieces of large messages in and says that it has no words left to give, unless it `isSilent`. */
export function channel({ isSilent = false } = {}) {
  let coming = [];
  let owed = 0;
  const sent = [];
  const handlers = new Set();
  let end;
  const closed = new Promise(resolve => (end = resolve));
  let isClosed = false;
  return {
    sent,
    closed,
    last: t => sent.filter(message => message.t === t).at(-1),
    say: message => handlers.forEach(handler => handler(message)),
    leave: () => { isClosed = true; end({}); },
    send(message) {
      if (isClosed) throw new Error('BRIDGE_STREAM_CLOSED');
      if (message.t !== 'piece' || isSilent) {
        sent.push(structuredClone(message));
        if (message.t === 'take-words' && !isSilent) handlers.forEach(handler => handler({ t: 'words-taken', id: message.id }));
        return;
      }
      coming.push(message.data);
      if (message.isLast) {
        sent.push(JSON.parse(coming.join('')));
        coming = [];
      }
      if (handlers.size) handlers.forEach(handler => handler({ t: 'taken' }));
      else owed += 1;
    },
    onData(handler) { handlers.add(handler); for (; owed > 0; owed--) handler({ t: 'taken' }); return () => handlers.delete(handler); },
    close(error) { isClosed = true; end({ error }); },
  };
}

/** What waits for the person in a source. */
export const waitingOf = (source, kind) => source.getState().waiting.filter(each => each.kind === kind);
export const suggestionsOf = source => waitingOf(source, 'suggestion').map(({ suggestion }) => suggestion);
export const answerConflict = async (source, answer) => source.answerConflict(waitingOf(source, 'conflict')[0]?.id ?? 'none', answer);
export const answerDraft = async (source, answer) => source.answerUnreadDraft(waitingOf(source, 'unread-draft')[0]?.id ?? 'none', answer);

/** An agent that reads all there is before each of its changes. */
export function reader(source, who) {
  const agent = source.agent(who);
  const fresh = call => (...args) => {
    for (let after, isFirst = true; isFirst || after !== undefined; isFirst = false) after = agent.read(after === undefined ? {} : { after }).next;
    return agent[call](...args);
  };
  return { ...agent, edit: fresh('edit'), apply: fresh('apply') };
}
