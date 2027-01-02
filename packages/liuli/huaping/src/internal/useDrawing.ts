import { useAbortSignal, useChannel, useEvery, useLocal, useRef, useTimer } from '@lingxia/view';
import type { HuapingChannelAction } from '../channel';
import { newId } from '../edit/create';
import { type Applied, type DrawingOp, applyOps, asKnown } from '../schema/ops';
import type { Drawing, Problem } from '../schema/types';
import { beginning, goOn, leftOf } from '../source/began';
import { applyPersons } from '../source/late';
import { overLimit } from '../source/limits';
import { type Change, changeOf, harmOf, missingFrom, othersWork, takingBack } from '../source/net';
import { report } from '../source/report';
import type { BoardProblem, ChannelRole, ClientMessage, DraftState, HuapingMissingReason, Origin, KeptShape, PersonsHand, PickedFile, ServerMessage, Suggestion } from '../source/types';
import { epochNow } from './clock';
import { MOST_BYTES, bytesOf, idsThatFit, isSendable, messagesOf } from './messages';

/** Messages sent ahead of an answer. View holds 256 messages of a page's; after a long time without Logic there may be more. */
const MOST_AHEAD = 32;

/** What a board asks to be taken back or brought back. The page gives it the id by which it hears of the answer. */
type Turn = { readonly t: 'undo' | 'redo' } | { readonly t: 'undo-batch'; readonly batch: string };
/** What a board tells Logic. */
export type Said = Exclude<ClientMessage, { readonly t: Turn['t'] }> | Turn;

interface Pending {
  readonly id: string;
  readonly step: string;
  readonly ops: readonly DrawingOp[];
  readonly at: number;
  /** What this page had heard of by then. */
  readonly seen: number;
  readonly page: string;
  /** The drawing it was made on and what it gave; still right when nothing else landed in between. */
  readonly base: Drawing;
  readonly result: Drawing;
  readonly touched: Applied['touched'];
  readonly inverse: Applied['inverse'];
}

export interface AgentBatch {
  readonly id: string;
  readonly origin: Origin;
  /** What it put on the drawing or changed. */
  readonly ids: readonly string[];
}

export interface LiveDrawing {
  /** With the page's own edits already in it, before Logic has answered. Null until it is loaded. */
  readonly drawing: Drawing | null;
  readonly suggestions: readonly Suggestion[];
  readonly state: DraftState | null;
  readonly hasFailed: boolean;
  /** Logic does not answer now. The drawing stays, and what is drawn waits to be sent. */
  readonly isLost: boolean;
  /** There is no such drawing: trying again would not help. */
  readonly isMissing: boolean;
  readonly missing?: HuapingMissingReason;
  /** The app removed the drawing; nothing brings the connection back. */
  readonly isGone: boolean;
  /** Logic has not said yet that it has all that was drawn, here or on a drawing the page showed before. */
  readonly hasUnsent: boolean;
  /** The stored drawing a conflict is with, once `read-remote` has brought it. */
  readonly remote: Drawing | null;
  /** The last copy that was saved: `mine` in a conflict, where the other version is shown now, or a `copy` of what is shown. */
  readonly copied: 'mine' | 'copy' | null;
  /** Whether `read-clipboard` will be answered. */
  readonly isServed: boolean;
  /** Why the last edit was refused. */
  readonly problem: BoardProblem | null;
  /** What the app says about it, in the person's language. */
  readonly problemNotice?: string;
  /** Goes on without the words that were missing. */
  readonly again?: ClientMessage;
  /** Words that could not go on a drawing, for the person to copy. */
  readonly lostWords: string | null;
  /** The latest change an agent made at once that still stands. */
  readonly agentBatch: AgentBatch | null;
  /** Shows a change at once and sends it; changes with one `step` are undone together. Returns why it could not be made. */
  commit(ops: readonly DrawingOp[], step?: string): BoardProblem | null;
  say(message: Said): void;
  /** Saves, and tells whether everything is stored. */
  save(): Promise<boolean>;
  /** Has Logic keep the elements that are copied, for every board; what the clipboard does not take, under the words that stand for it there. False when it did not. */
  keepClip(name: string, ids: readonly string[], isCut: boolean): Promise<boolean>;
  /** Shows why something could not be done, as for an edit that was refused. */
  tell(problem: BoardProblem): void;
  dismiss(): void;
  keepWords(words: string): void;
  dropWords(): void;
  retry(): Promise<void>;
  /** The drawing as it is now, for handlers that run before the next render. */
  now(): Drawing | null;
}

/** A step taken back before it was ever sent. */
interface UndoneHere {
  readonly step: string;
  readonly parts: readonly (readonly DrawingOp[])[];
  /** What taking it back took out and put in. */
  readonly change: Change;
}

interface Model {
  readonly key: string;
  confirmed: Drawing | null;
  pending: readonly Pending[];
  /** Batches sent over the connection there is now. */
  sent: Set<string>;
  /** What is left to send of the batch that goes next. */
  going: { readonly id: string; readonly messages: ClientMessage[] } | null;
  /** The pieces that have come of a large message. */
  coming: string[];
  /** Pieces of large batches that Logic has not taken in yet. */
  pieces: number;
  /** What was said meanwhile, each behind the last batch there was by then. */
  outbox: { readonly message: ClientMessage; readonly behind: string | undefined }[];
  /** Pictures that were dropped and are nowhere else until Logic says that it has them, by the id of their message. */
  readonly dropped: Map<string, ClientMessage>;
  /** The drawing came over the connection there is now: Logic is listening. */
  isServed: boolean;
  selection: ClientMessage | null;
  isTyping: boolean;
  suggestions: readonly Suggestion[];
  state: DraftState | null;
  remote: Drawing | null;
  copied: 'mine' | 'copy' | null;
  problem: BoardProblem | null;
  problemNotice: string | undefined;
  again: ClientMessage | undefined;
  /** Logic took changes of this page, and has not said yet how the drawing stands with them. */
  isStateOld: boolean;
  agentBatches: readonly AgentBatch[];
  /** Who waits for a save to end, by the id it was asked with. */
  saves: Map<string, (isSaved: boolean) => void>;
  /** Who waits for Logic to have what the clipboard could not take, by its name. */
  clips: Map<string, (isKept: boolean) => void>;
  /** Batches that went out at least once: Logic may have them, also when no answer came. */
  tried: Set<string>;
  /** What to bring back, newest last: steps Logic never knew of, and for each that it took back after them the id it was asked with, or null when that was elsewhere. */
  undone: (UndoneHere | string | null)[];
  /** What this page asked Logic to take back or bring back and has no answer to, by id. */
  asked: Map<string, 'undo' | 'redo'>;
  seen: number;
  page: string;
}

const emptyModel = (key: string): Model => ({
  key, confirmed: null, pending: [], sent: new Set(), going: null, coming: [], pieces: 0, outbox: [], dropped: new Map(), isServed: false, selection: null, isTyping: false, suggestions: [], state: null, remote: null, copied: null, problem: null, problemNotice: undefined, again: undefined, isStateOld: false, agentBatches: [], saves: new Map(), clips: new Map(), tried: new Set(), undone: [], asked: new Map(), seen: 0, page: newId(),
});
const isTurn = (message: Said): message is Turn => ['undo', 'redo', 'undo-batch'].includes(message.t);
const isHere = (step: UndoneHere | string | null | undefined): step is UndoneHere => typeof step === 'object' && step !== null;
const tooMuch: Problem = { code: 'BAD_OP', message: 'What was asked for is too large for one message.' };
const nowhere: Problem = { code: 'NOT_OPEN', message: 'The drawing that was shown before is gone, and what was last drawn on it had not been sent.' };
const unsendable: Problem = { code: 'BAD_OP', message: 'It holds something that cannot be sent, and was left out.' };

export interface Left extends Pick<Model, 'pending' | 'tried' | 'page' | 'dropped'> {
  /** The drawing it was made on. */
  readonly on: Drawing | null;
}
/** What boards that went away had no answer for, by the page's action and the drawing's key: the next board of the drawing sends it. */
const left = new WeakMap<HuapingChannelAction, Map<string, Left>>();
const isAnyLeft = (action: HuapingChannelAction) => (left.get(action)?.size ?? 0) > 0;
function leave(action: HuapingChannelAction, { key, confirmed, pending, tried, page, dropped }: Model) {
  const all = left.get(action) ?? new Map<string, Left>();
  const before = all.get(key);
  left.set(action, all.set(key, { pending: [...(before?.pending ?? []), ...pending], tried: new Set([...(before?.tried ?? []), ...tried]), page, dropped: new Map([...(before?.dropped ?? []), ...dropped]), on: confirmed ?? before?.on ?? null }));
}
function takeUp(action: HuapingChannelAction, current: Model) {
  const waiting = left.get(action)?.get(current.key);
  if (!waiting) return;
  left.get(action)!.delete(current.key);
  // What is drawn from here on has seen all of that, as if it were one page.
  if (!current.pending.length) current.page = waiting.page;
  current.pending = [...waiting.pending, ...current.pending];
  current.tried = new Set([...waiting.tried, ...current.tried]);
  for (const [id, message] of waiting.dropped) {
    current.dropped.set(id, message);
    current.outbox.push({ message, behind: undefined });
  }
}

/** Words that could not go on a drawing, which the page's next board shows if this one went away. */
const lost = new WeakMap<HuapingChannelAction, string>();
const keep = (action: HuapingChannelAction, words: string) => {
  if (words.trim()) lost.set(action, [...(lost.has(action) ? [lost.get(action)] : []), words].join('\n\n'));
};
/** What was written in changes that did not go in. */
const wordsIn = (changes: readonly { readonly ops: readonly DrawingOp[] }[]) =>
  changes.flatMap(({ ops }) => ops.flatMap((op): readonly object[] => (op.op === 'add' ? op.elements : op.op === 'update' ? [op.set] : []))).flatMap(each => {
    const { originalText, name } = each as { readonly originalText?: unknown; readonly name?: unknown };
    return [originalText, name].filter((words): words is string => typeof words === 'string' && words.trim() !== '');
  }).join('\n\n');

export interface LiveEvents {
  /** Logic put something on the drawing that the page asked for. */
  readonly onAdded?: (ids: readonly string[]) => void;
  /** The drawing changed from outside the page, an undo included. */
  readonly onChanged?: () => void;
  /** Whether there is something to undo or redo may have changed. */
  readonly onHistory?: (history: { readonly canUndo: boolean; readonly canRedo: boolean }) => void;
  /** What is on the clipboard, asked for with `read-clipboard`; null when it could not be read, with the name of what Logic `kept`. */
  readonly onClipboard?: (text: string | null, picture?: PickedFile, kept?: string) => void;
  readonly onHand?: (hand: PersonsHand) => void;
  /** My shapes, after `read-shapes` and with every change since; without any, some were just dropped on the board. */
  readonly onShapes?: (shapes?: readonly KeptShape[]) => void;
  /** Somebody saves: the words being typed are to go on the drawing, and typing goes on. */
  readonly onTakeWords?: () => void;
  /** The board goes away; what is put on its drawing now still counts. */
  readonly onLeave?: () => void;
}

/** Whether one drawing goes on from another, whatever key it has by now: ids are chance, so it has those of the other. */
function isGoneOnFrom(drawing: Drawing, before: Drawing | null): boolean {
  const ids = new Set(drawing.elements.map(({ id }) => id));
  const known = before?.elements.filter(({ id, isDeleted }) => !isDeleted && ids.has(id)).length ?? 0;
  return known > 0 && known * 2 >= before!.elements.filter(({ isDeleted }) => !isDeleted).length;
}

/**
 * What boards of other drawings on this page drew and had no answer for when they went away: each `key` is to be
 * connected with `useUnsent` until `done`. What was drawn on a drawing that is there under another key goes on the one that `board` shows.
 */
export function useOthersUnsent(action: HuapingChannelAction, key: string, board: Pick<ReturnType<typeof useDrawing>, 'now' | 'goOn' | 'tell' | 'keepWords'>): { readonly keys: readonly string[]; readonly isAny: () => boolean; readonly done: (key: string, left: Left | null, problem?: BoardProblem | null) => void } {
  const tick = useLocal(0);
  const keys = useRef<readonly string[]>([]);
  const all = left.get(action)?.keys() ?? [];
  keys.current = [...new Set([...keys.current, ...all])].filter(each => each !== key);
  return {
    keys: keys.current,
    isAny: () => keys.current.length > 0,
    done(ended, unsent, problem) {
      const now = board.now();
      // Asked again once the board has a drawing.
      if (!keys.current.includes(ended) || (unsent && !now)) return;
      if (unsent && isGoneOnFrom(now!, unsent.on)) board.goOn(unsent);
      else if (unsent || problem) {
        board.tell(problem ?? nowhere);
        if (unsent) board.keepWords(wordsIn(unsent.pending));
      }
      keys.current = keys.current.filter(each => each !== ended);
      tick.set(tick.value + 1);
    },
  };
}

/** Sends what a board of another drawing left, which is `done` with what is left when there is no such drawing. */
export function useUnsent(action: HuapingChannelAction, key: string, done: (left: Left | null, problem: BoardProblem | null) => void): void {
  const waiting = useRef<Left | null>(null);
  waiting.current = left.get(action)?.get(key) ?? waiting.current;
  const { isMissing, isLost, isAnswered, drawing, problem } = useDrawing(action, key, 'editor');
  // Not while this is rendered: it is another component that hears of it.
  if (isMissing || (drawing !== null && !isLost && isAnswered)) void Promise.resolve().then(() => done(isMissing ? waiting.current : null, problem));
}

/** Ops in one change that go out only once they show. */
const MANY = 100;

/** The first pause before a lost connection is tried again, twice as long each time. */
const RECONNECT_MS = { first: 2_000, most: 30_000 };

export function useDrawing(action: HuapingChannelAction, key: string, role: ChannelRole, on: LiveEvents = {}): LiveDrawing & { /** Logic answered for all that was drawn. */ readonly isAnswered: boolean; /** Puts on what a board of the same drawing left. */ readonly goOn: (left: Left) => void } {
  const tick = useLocal(0);
  /** How often a lost connection was tried again by itself. */
  const tries = useRef(0);
  const model = useRef<Model>(emptyModel(key));
  if (model.current.key !== key) model.current = emptyModel(key);
  // Before `useChannel`: what goes away ends in this order, and the last words need the channel.
  const signal = useAbortSignal();
  const leaving = useRef<(() => void) | null>(null);
  if (!leaving.current) signal.addEventListener('abort', () => leaving.current!());
  const sending = useTimer();
  const show = () => tick.set(tick.value + 1);
  const now = () => model.current.pending[model.current.pending.length - 1]?.result ?? model.current.confirmed;

  /** Puts what Logic has not answered yet on top of what it has. */
  const replay = () => {
    let base = model.current.confirmed;
    if (!base) return;
    model.current.pending = model.current.pending.map(item => {
      const on = base!;
      if (item.base === on) {
        base = item.result;
        return item;
      }
      const { drawing: result, touched, inverse } = applyPersons(on, item.ops, item.at);
      const next = { ...item, base: on, result, touched, inverse };
      base = next.result;
      return next;
    });
  };
  const endSaves = (isSaved: boolean) => {
    const { saves } = model.current;
    model.current.saves = new Map();
    for (const end of saves.values()) end(isSaved);
  };
  /** What was done to something that was refused itself says less than why that was. */
  const complain = (problem: BoardProblem) => {
    if (problem.code === 'NO_ELEMENT' && model.current.problem) return;
    Object.assign(model.current, { problem, problemNotice: undefined, again: undefined });
  };
  /** It `waits` while the connection is gone or too much is on its way. */
  const send = (message: ClientMessage): 'sent' | 'waits' | 'never' => {
    try {
      channel.send(message);
      return 'sent';
    } catch (error) {
      if (isSendable(message)) return 'waits';
      report('something drawn or asked for on a page could not be sent to Logic', error);
      complain(unsendable);
      return 'never';
    }
  };
  /** Sends what waits, in order, as far as answers have come in; on leaving, as much as goes. */
  const pump = (isLeaving = false) => {
    const { current } = model;
    let ahead = current.pieces + current.pending.filter(({ id }) => current.sent.has(id)).length;
    while (current.isServed) {
      const waiting = current.pending.filter(({ id }) => !current.sent.has(id));
      const [next] = waiting;
      const [said] = current.outbox;
      if (said && !waiting.some(({ id }) => id === said.behind)) {
        // Words begun since are said first of all.
        const message = said.message.t === 'typing' && current.isTyping ? { ...said.message, isOn: true } : said.message;
        const went = send(message);
        if (went === 'waits') return;
        if (went === 'never' && message.t === 'pick-image' && message.id) current.dropped.delete(message.id);
        current.outbox.shift();
        continue;
      }
      if (!next) return;
      const { id, step, ops, at, seen, page } = next;
      if (current.going?.id !== id) current.going = { id, messages: [...messagesOf({ t: 'ops', id, step, ops, at, seen, page })] };
      const { messages } = current.going;
      let went: ReturnType<typeof send> = 'sent';
      for (; messages.length && went !== 'never'; ahead += 1) {
        if (ahead >= MOST_AHEAD && !isLeaving) return;
        went = send(messages[0]);
        if (went === 'waits') return;
        if (messages.shift()!.t === 'piece' && went === 'sent') current.pieces += 1;
      }
      if (went === 'never') {
        // What waits behind it must not wait for good.
        current.pending = current.pending.filter(item => item !== next);
        replay();
        continue;
      }
      current.sent.add(id);
      current.tried.add(id);
    }
  };
  /** A step taken back elsewhere comes before what was taken back here. */
  const turnedElsewhere = (id: string, isRedo = false) => {
    const { asked, undone } = model.current;
    if (asked.has(id)) return;
    if (!isRedo) undone.push(...(undone.length ? [null] : []));
    else if (!isHere(undone[undone.length - 1])) undone.pop();
  };
  /** Nothing went out yet over the connection there is, or will be. */
  const startOver = () => Object.assign(model.current, { sent: new Set(), going: null, pieces: 0 });
  const queue = (said: ClientMessage) => {
    const { pending, outbox, dropped, problem } = model.current;
    const message = said.t === 'pick-image' && said.files ? { ...said, id: newId() } : said;
    if (message.t === 'pick-image' && message.id) dropped.set(message.id, message);
    outbox.push({ message, behind: pending[pending.length - 1]?.id });
    pump();
    if (model.current.problem !== problem) show();
  };
  const disconnected = () => {
    const { current } = model;
    current.isServed = false;
    current.coming = [];
    startOver();
    // Anything else is asked for again by whoever still wants it.
    current.outbox = [...current.dropped.values()].map(message => ({ message, behind: current.pending[current.pending.length - 1]?.id }));
    current.isStateOld = false;
    current.undone = current.undone.filter(isHere);
    current.asked = new Map();
    if (current.saves.size) endSaves(false);
    for (const end of current.clips.values()) end(false);
    current.clips.clear();
  };

  const channel = useChannel(action, {
    params: { drawing: key, role },
    onData(received) {
      let message = received as ServerMessage;
      const { current } = model;
      if (message.t === 'piece') {
        const { data, isLast } = message;
        current.coming.push(data);
        send({ t: 'taken' });
        if (!isLast) return;
        message = JSON.parse(current.coming.join('')) as ServerMessage;
        current.coming = [];
      }
      switch (message.t) {
        case 'drawing': {
          current.confirmed = asKnown(message.drawing);
          current.seen = message.revision;
          // Another drawing was loaded, and Logic has nothing to bring back in it.
          if (message.turn) turnedElsewhere(message.turn.id, message.turn.isRedo);
          else if (!message.refused && !message.landed) current.undone = current.undone.filter(isHere);
          if (message.problems?.length) complain(message.problems[0]);
          if (message.refused) {
            keep(action, wordsIn(current.pending.filter(({ id }) => id === message.refused)));
            current.pending = current.pending.filter(({ id }) => id !== message.refused);
          }
          else current.agentBatches = [];
          if (message.landed) {
            const landed = new Set(message.landed);
            if (role === 'editor') takeUp(action, current);
            current.pending = current.pending.filter(({ id }) => !landed.has(id));
            startOver();
            current.isServed = true;
            if (current.selection) send(current.selection);
            if (current.isTyping) send({ t: 'typing', isOn: true });
          }
          replay();
          pump();
          break;
        }
        case 'batch': {
          if (!current.confirmed) return;
          const [first] = current.pending;
          if (message.ops.length && current.pending.some(({ id }) => id === message.id)) current.isStateOld = true;
          let ids: readonly string[] = [];
          // Drawn or accepted elsewhere: what was taken back here before it stays so.
          if (message.origin.kind === 'person' && !message.takesBack && !current.pending.some(({ id }) => id === message.id)) current.undone = [];
          // With more ops than were sent, Logic made something else of it.
          if (first?.id === message.id && first.base === current.confirmed && !message.lenient && message.ops.length === first.ops.length) {
            current.confirmed = first.result;
            current.pending = current.pending.slice(1);
          } else {
            const { drawing, touched } = applyOps(current.confirmed, message.ops, { at: message.at, lenient: message.lenient });
            current.confirmed = drawing;
            ids = [...touched];
            current.pending = current.pending.filter(({ id }) => id !== message.id);
          }
          current.seen = message.revision;
          replay();
          pump();
          const { takesBack } = message;
          if (takesBack) {
            current.agentBatches = current.agentBatches.filter(({ id }) => !takesBack.includes(id));
            if (message.origin.kind === 'person') turnedElsewhere(message.id, message.isRedo);
          }
          if (message.origin.kind === 'agent') current.agentBatches = [...current.agentBatches, { id: message.id, origin: message.origin, ids }];
          break;
        }
        case 'turned': {
          const asked = current.asked.get(message.id);
          current.asked.delete(message.id);
          if (message.isDone) break;
          if (asked === 'undo') current.undone = current.undone.filter(step => step !== message.id);
          else if (asked === 'redo' && current.undone.length) current.undone.push(null);
          break;
        }
        case 'taken':
          current.pieces -= 1;
          return pump();
        case 'suggestions':
          current.suggestions = [...(message.gone === 'all' ? [] : current.suggestions.filter(({ id }) => !message.gone.includes(id))), ...message.added];
          break;
        case 'state':
          current.state = message.state;
          current.isStateOld = false;
          if (message.state.saveStatus !== 'conflict') {
            current.remote = null;
          } else current.copied = null;
          break;
        case 'save-result':
          if (message.id === undefined) break;
          current.saves.get(message.id)?.(message.saved);
          current.saves.delete(message.id);
          break;
        case 'problem':
          complain(message.problem);
          if (current.problem === message.problem) Object.assign(current, { problemNotice: message.notice, again: message.again });
          break;
        case 'take-words':
          on.onTakeWords?.();
          queue({ t: 'words-taken', id: message.id });
          break;
        case 'remote':
          current.remote = message.drawing;
          if (!message.drawing) current.problem = { code: 'NOT_A_DRAWING', message: 'The stored drawing could not be read.' };
          break;
        case 'hand':
          on.onHand?.(message.hand);
          break;
        case 'shapes':
          on.onShapes?.(message.shapes);
          break;
        case 'shapes-added':
          on.onShapes?.();
          break;
        case 'clipboard':
          on.onClipboard?.(message.text, message.picture, message.kept);
          break;
        case 'copied':
          current.copied = message.what;
          break;
        case 'has-pictures':
          current.dropped.delete(message.id);
          break;
        case 'clip-kept':
          current.clips.get(message.name)?.(true);
          current.clips.delete(message.name);
          break;
        case 'added':
          if (current.problem?.code === 'CLIPBOARD_CLOSED') current.problem = null;
          on.onAdded?.(message.ids);
          break;
      }
      if (message.t === 'drawing' || message.t === 'batch') on.onChanged?.();
      tellHistory();
      show();
    },
  });
  /** Undo and redo come from Logic, or without it from what was drawn since. */
  const history = () => {
    const { isServed, confirmed, state, undone } = model.current;
    const canRedo = undone.some(isHere);
    return confirmed !== null && !isServed ? { canUndo: unsentStep().length > 0, canRedo } : { canUndo: state?.canUndo === true, canRedo: canRedo || state?.canRedo === true };
  };
  const tellHistory = () => on.onHistory?.(history());
  if (channel.status !== 'connected' && model.current.isServed) disconnected();
  const { current } = model;
  const error = channel.status === 'failed' ? channel.error as { code?: unknown; data?: { missing?: unknown } } | null : null;
  const reason = error?.data?.missing;
  const missing = reason === 'access-revoked' || reason === 'not-found' ? reason : undefined;
  const absent = missing ? missing === 'not-found' : error?.code === 'E_NOT_FOUND';
  const isGone = current.confirmed !== null && absent;
  const isMissing = current.confirmed === null && (absent || (!missing && error?.code === 'E_INVALID_ARG'));
  const isLost = current.confirmed !== null && !current.isServed;
  const reconnect = () => {
    disconnected();
    return channel.connect().catch(() => {});
  };
  if (!isLost) tries.current = 0;
  // Logic may be back long before the person thinks of asking.
  useEvery(Math.min(RECONNECT_MS.most, RECONNECT_MS.first * 2 ** tries.current), () => {
    tries.current += 1;
    if (channel.status === 'closed' || channel.status === 'failed') void reconnect();
    show();
  }, { enabled: isLost && !isGone });
  // Nobody is asked about changes to a drawing there is no more.
  if (isMissing) left.get(action)?.delete(key);
  leaving.current = () => {
    on.onLeave?.();
    pump(true);
    if ((model.current.pending.length || model.current.dropped.size) && !isGone) leave(action, model.current);
    disconnected();
  };
  /** Puts ops on top of what there is, all of them or none; ones made for the drawing as it was, `isAgain`, as far as they still fit. */
  const add = (step: string, parts: readonly (readonly DrawingOp[])[], isAgain = false): Problem | null => {
    const { current } = model;
    const before = current.pending;
    for (const part of parts) {
      const base = now()!;
      const at = epochNow();
      const { drawing: result, problems, touched, inverse } = isAgain ? applyPersons(base, part, at) : applyOps(base, part, { at });
      const problem = problems[0] ?? overLimit(result, base, touched);
      if (problem) {
        current.pending = before;
        return problem;
      }
      current.pending = [...current.pending, { id: newId(), step, ops: part, at, base, result, touched, inverse, seen: current.seen, page: current.page }];
    }
    return null;
  };
  /** The latest step, when Logic cannot know of it yet. */
  const unsentStep = (): readonly Pending[] => {
    const { pending, tried } = model.current;
    const last = pending[pending.length - 1];
    let from = pending.length;
    while (from > 0 && pending[from - 1].step === last.step && !tried.has(pending[from - 1].id)) from -= 1;
    return from && last && pending[from - 1]?.step === last.step ? [] : pending.slice(from);
  };
  /** Takes a step off that was gone on with until nothing was left of it. One that Logic hears of it takes off itself. */
  const dropEmpty = () => {
    const { current } = model;
    const step = current.isServed ? [] : unsentStep();
    if (step.length < 2) return;
    const began = beginning(step[0].base);
    for (const { base, touched, inverse } of step) goOn(began, base, { touched, inverse });
    if (leftOf(began, step[step.length - 1].result)) current.pending = current.pending.slice(0, -step.length);
  };
  /** Undo while Logic does not answer: what was drawn since is all the page can take back. And redo of that, then or later. */
  const turnHere = (direction: 'undo' | 'redo') => {
    const { current } = model;
    if (direction === 'undo') {
      const step = unsentStep();
      if (!step.length) return;
      current.undone.push({ step: step[0].step, parts: step.map(({ ops }) => ops), change: changeOf(step[step.length - 1].result, step[0].base) });
      current.pending = current.pending.slice(0, -step.length);
    } else {
      const step = current.undone[current.undone.length - 1];
      if (isHere(step)) {
        const { pending } = current;
        const before = now()!;
        const rights = takingBack([step.change]);
        current.problem = add(step.step, step.parts, true);
        const [lost] = current.problem ? [] : [...harmOf(before, now()!, rights), ...missingFrom(before, now()!, rights)];
        if (lost) {
          current.problem = othersWork(lost, undefined);
          current.pending = pending;
        }
        if (!current.problem) current.undone.pop();
      }
      pump();
    }
    on.onChanged?.();
    tellHistory();
    show();
  };

  const hasUnanswered = current.pending.length > 0 || current.dropped.size > 0;
  const stateNow = (): DraftState | null => {
    const { state } = current;
    // Nothing is stored that Logic does not even have.
    const isAhead = state?.saveStatus === 'saved' && (hasUnanswered || current.isTyping || current.isStateOld);
    return state && (isLost || current.undone.length || isAhead) ? { ...state, ...(isAhead ? { saveStatus: 'dirty' } : {}), ...(isLost || current.undone.length ? history() : {}) } : state;
  };

  return {
    drawing: now(),
    suggestions: current.suggestions,
    state: stateNow(),
    hasFailed: channel.status === 'failed' || (channel.status === 'closed' && current.confirmed === null && tick.value > 0),
    isLost,
    isMissing,
    missing,
    isGone,
    hasUnsent: (!isGone && hasUnanswered) || isAnyLeft(action),
    isAnswered: !hasUnanswered,
    remote: current.remote,
    copied: current.copied,
    isServed: current.isServed,
    problem: current.problem,
    ...(current.problem && current.problemNotice !== undefined ? { problemNotice: current.problemNotice } : {}),
    ...(current.problem && current.again ? { again: current.again } : {}),
    lostWords: lost.get(action) ?? null,
    agentBatch: current.agentBatches[current.agentBatches.length - 1] ?? null,
    now,
    commit(ops, step = newId()) {
      if (!ops.length || !now()) return null;
      const { current } = model;
      const problem = add(step, [ops]);
      if (!problem) {
        current.undone = [];
        dropEmpty();
      }
      current.problem = problem;
      // Much is shown first: to write it out for the way takes longer than a frame.
      if (ops.length > MANY || (ops[0].op === 'add' && ops[0].elements.length > MANY)) sending.after(1, () => pump());
      else pump();
      tellHistory();
      show();
      return problem;
    },
    say(message) {
      const { current } = model;
      if (message.t === 'select') {
        current.selection = { t: 'select', ids: idsThatFit(message.ids) };
        if (current.isServed) send(current.selection);
      } else if (message.t === 'typing') {
        current.isTyping = message.isOn;
        // The first word is known at once, the last only behind the change that has them.
        if (current.isServed && !(message.isOn && send(message) === 'sent')) queue(message);
        show();
      } else if (bytesOf(message) > MOST_BYTES) {
        current.problem = tooMuch;
        show();
      } else if (current.isServed) {
        if (message.t === 'redo' && isHere(current.undone[current.undone.length - 1])) return turnHere('redo');
        if (message.t === 'save-as') current.copied = null;
        if (!isTurn(message)) return queue(message);
        const id = newId();
        if (message.t === 'redo') current.undone.pop();
        else if (current.undone.length) current.undone.push(id);
        current.asked.set(id, message.t === 'redo' ? 'redo' : 'undo');
        queue({ ...message, id });
      } else if (message.t === 'undo' || message.t === 'redo') turnHere(message.t);
    },
    keepClip: (name, ids, isCut) =>
      new Promise(resolve => {
        const { current } = model;
        if (!current.isServed) return resolve(false);
        current.clips.set(name, resolve);
        for (let left = ids, isMore = true; isMore; ) {
          const some = idsThatFit(left);
          left = left.slice(some.length);
          isMore = left.length > 0 && some.length > 0;
          queue({ t: 'keep-clip', name, ids: some, isCut, isMore });
        }
      }),
    save: () =>
      new Promise(resolve => {
        const { current } = model;
        if (!current.isServed) return resolve(false);
        const id = newId();
        current.saves.set(id, isSaved => resolve(isSaved && !isAnyLeft(action)));
        queue({ t: 'save', id });
      }),
    tell(problem) {
      model.current.problem = problem;
      show();
    },
    keepWords(words) {
      keep(action, words);
      show();
    },
    dropWords() {
      lost.delete(action);
      show();
    },
    dismiss() {
      model.current.problem = null;
      model.current.agentBatches = [];
      show();
    },
    retry: reconnect,
    goOn({ pending, dropped }) {
      for (const message of dropped.values()) queue(message);
      for (const { step, ops } of pending) {
        const problem = add(step, [ops], true);
        if (!problem) continue;
        complain(problem);
        keep(action, wordsIn([{ ops }]));
      }
      pump();
      show();
    },
  };
}
