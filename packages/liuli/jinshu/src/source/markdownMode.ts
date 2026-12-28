/** Editors that show the document as Markdown source: the text they type is held and read here, a section at a time from the page. */
import { namedAs, sectionsText, textSections, type TextSection } from '../internal/sections.ts';
import { caretInSource, placeInSource } from '../internal/sourcePlace.ts';
import { standsFor, stopFor, typedOps, type ReadMarkdown } from '../internal/typedMarkdown.ts';
import { diffDocuments, type DocumentDiff } from '../schema/diff.ts';
import { newBlockId } from '../schema/helpers.ts';
import { isSame } from '../schema/same.ts';
import type { AnyJinshuOp, JinshuDocument, Problem } from '../schema/types.ts';
import type { BlockCaret, ChannelClientMessage, ChannelServerMessage, SourceCaret, SourcePlace, SourceStop } from './wire.ts';

/** What source was typed over: a document, and the text it read as then, which in a Markdown file says more than the document does. */
export interface TypedOver {
  readonly doc: JinshuDocument;
  /** Undefined when that is not known any more: `doc` is then the document the text was found beside. */
  readonly text: string | undefined;
}

/** Source as typed; without a change it would stand for `over`, where a block others changed since is as it was. */
export interface TypedSource {
  readonly id: string;
  readonly over: TypedOver;
  readonly sections: readonly TextSection[];
}

interface Session extends TypedSource {
  over: TypedOver;
  sections: readonly TextSection[];
  /** Has text that is not in the document. */
  isTyped: boolean;
  stopped?: SourceStop;
  /** The next `write` puts it into the document. */
  isDue?: boolean;
  /** What the text did to the document, oldest first, and what it was typed over: undone rather than written back once it says that again. */
  applied: readonly { readonly batchId: string; readonly over: TypedOver }[];
}

export interface MarkdownModeHost<Channel> {
  current(): JinshuDocument;
  textOf(doc: JinshuDocument): string;
  read(text: string, entered: JinshuDocument): ReadMarkdown;
  /** Whether the text typed is itself the file, where nothing it says is lost. */
  readonly isFile: boolean;
  /** The document with `ops` applied, nothing kept of it; null when they are refused. */
  preview(ops: readonly AnyJinshuOp[]): JinshuDocument | null;
  /** Applies what the person typed. */
  apply(ops: readonly AnyJinshuOp[], channel: Channel | undefined): { readonly batchId?: string; readonly problems: readonly Problem[] };
  /** Whether `text` changes what makes no block in the file, such as a link definition, where others changed it too. */
  clashes(text: string, over: TypedOver, now: string): boolean;
  /**
   * The text went in, by the step `batchId` where it changed the document. Where it is the document's file, what it
   * changed there besides is saved too. Answers the step to undo for all of it.
   */
  tookIn(text: string, over: TypedOver, now: string, batchId: string | undefined): string | undefined;
  /** Undoes one such batch; false when what came after needs it. */
  takeBack(batchId: string, channel: Channel | undefined): boolean;
  /** Whether what waits here outlives this run. */
  isKept(): boolean;
  /** What waits here changed. */
  changed(): void;
}

type SourceMessage = Extract<ChannelClientMessage, { t: 'source' }>;

/** Sessions remembered after their page went, for one that comes back on a new channel. */
const REMEMBERED = 8;

export function createMarkdownMode<Channel extends object>(host: MarkdownModeHost<Channel>, send: (channel: Channel, message: ChannelServerMessage) => void) {
  const byChannel = new Map<Channel, Session>();
  const byId = new Map<string, Session>();
  /** Typed on pages that are gone and not in the document: the next editors show it, one each. */
  let left: readonly Session[] = [];

  /** Shows what earlier pages left to editors that have no typed text of their own. */
  const offer = (channels: Iterable<Channel>) => {
    for (const channel of channels) {
      if (left.length === 0) return;
      if (byChannel.get(channel)?.isTyped) continue;
      byChannel.delete(channel);
      join(channel);
    }
  };
  const start = (session: Session, channel?: Channel): Session => {
    byId.set(session.id, session);
    for (const id of [...byId.keys()].slice(0, -REMEMBERED)) if (![...byChannel.values(), ...left].includes(byId.get(id)!)) byId.delete(id);
    if (channel) byChannel.set(channel, session);
    return session;
  };
  const show = (session: Session, channel: Channel, at?: BlockCaret, isDiscarded = false) => {
    const caret = at && caretInSource(session.sections, host.read(sectionsText(session.sections), session.over.doc).original, at);
    send(channel, {
      t: 'source',
      answer: 'open',
      session: session.id,
      sections: session.sections,
      ...(session.isTyped ? { unfinished: true } : {}),
      ...(isDiscarded ? { discarded: true } : {}),
      ...(session.stopped ? { stopped: session.stopped } : {}),
      ...(caret ? { caret } : {}),
    });
  };
  /** The document as it stands, to type in. */
  const showFresh = (channel: Channel, at?: BlockCaret, isDiscarded = false) => {
    const doc = host.current();
    const text = host.textOf(doc);
    show(start({ id: newBlockId('src'), over: { doc, text }, sections: textSections(text, index => `s${index}`), isTyped: false, applied: [] }, channel), channel, at, isDiscarded);
  };
  /** The block of the document as it is now that has the caret. */
  const placeOf = (session: Session, caret: SourceCaret): SourcePlace | undefined => {
    const place = placeInSource(session.sections, host.read(sectionsText(session.sections), session.over.doc).original, caret);
    return place && host.current().blocks.some(block => block.id === place.id) ? place : undefined;
  };

  /** What is typed as read, and the ops that bring it into the document. */
  const reading = ({ sections, over: { doc: entered } }: Session, isForced: boolean) => {
    const read = host.read(sectionsText(sections), entered);
    return { read, ops: typedOps(read, entered, host.current(), isForced) };
  };
  /** What applying the text with `includeStopped` would change; absent when the text cannot be applied. */
  const compare = (session: Session): DocumentDiff | undefined => {
    const { read, ops } = reading(session, true);
    if (read.problems.some(problem => problem.severity === 'error')) return undefined;
    const now = host.current();
    const after = ops.length === 0 ? now : host.preview(ops);
    return after ? diffDocuments(now, after) : undefined;
  };

  /** Undoes what the text did to the document since it last said what it says now. */
  function stepBack(session: Session, channel: Channel | undefined): void {
    if (session.applied.length === 0) return;
    const text = sectionsText(session.sections);
    if (!session.applied.some(({ over }) => over.text === text)) return;
    for (let step = session.applied[session.applied.length - 1]; host.takeBack(step.batchId, channel); step = session.applied[session.applied.length - 1]) {
      session.applied = session.applied.slice(0, -1);
      session.over = step.over;
      if (step.over.text === text) return;
    }
  }

  /** Puts what is typed into the document; `stopped` says what kept it out, unless the person said to go on. */
  function put(session: Session, channel: Channel | undefined, isForced = false): void {
    session.stopped = undefined;
    stepBack(session, channel);
    const now = host.current();
    const { over } = session;
    const text = sectionsText(session.sections);
    const nowText = host.isFile ? host.textOf(now) : '';
    const { read, ops } = reading(session, isForced);
    const stop = stopFor(read, ops, over.doc, now, isForced, host.isFile);
    const isElsewhere = !isForced && (over.text === undefined || (host.isFile && host.clashes(text, over, nowText)));
    session.stopped = isElsewhere && stop?.reason !== 'refused' ? { reason: 'stale', problems: [] } : stop;
    if (!session.stopped) {
      const result = ops.length === 0 ? { problems: [] } : host.apply(ops, channel);
      const errors = result.problems.filter(problem => problem.severity === 'error');
      if (errors.length > 0) session.stopped = { reason: 'refused', problems: errors };
      else {
        session.over = { doc: standsFor(read, ops, over.doc, now, host.current()), text };
        session.isTyped = false;
        const batchId = host.isFile ? host.tookIn(text, over, nowText, result.batchId) : result.batchId;
        if (batchId !== undefined && over.text !== undefined) session.applied = [...session.applied, { batchId, over }];
      }
    }
    host.changed();
  }

  function answer(session: Session, channel: Channel, ask?: number, isForced = false): void {
    put(session, channel, isForced);
    const to = ask === undefined ? {} : { ask };
    send(channel, session.stopped ? { t: 'source', answer: 'stopped', ...to, stopped: session.stopped } : { t: 'source', answer: 'applied', ...to });
  }

  function write(channel: Channel, msg: Extract<SourceMessage, { action: 'write' }>): void {
    let session = byChannel.get(channel);
    const isBefore = session !== undefined && msg.session !== session.id;
    if (msg.session !== session?.id) {
      const shown = session;
      session = byId.get(msg.session);
      // The page goes on with its own, so the one it was shown waits for another editor.
      if (shown?.isTyped) {
        byChannel.delete(channel);
        left = [...left, shown];
      }
      if (session) {
        byChannel.set(channel, session);
        left = left.filter(other => other !== session);
      }
    }
    const news = new Map(msg.sections.map(section => [section.id, section]));
    if (!session) {
      if (!msg.order) return;
      session = start({ id: msg.session, over: { doc: host.current(), text: undefined }, sections: [], isTyped: true, applied: [] }, channel);
    }
    const held = new Map(session.sections.map(section => [section.id, section]));
    session.sections = (msg.order ?? [...held.keys()]).flatMap(id => news.get(id) ?? held.get(id) ?? []);
    if (msg.sections.length > 0 || msg.order) {
      session.isTyped = sectionsText(session.sections) !== session.over.text;
      session.stopped = undefined;
    }
    host.changed();
    // The text it passed over for what it had typed is news again.
    if (isBefore && !session.isTyped) follow(channel);
  }

  /** This editor changed the document past its text, which then says what the document says now; what is on its way from there was typed over the text before, so that session stays as it was. */
  function follow(channel: Channel): void {
    const before = byChannel.get(channel);
    if (!before || before.isTyped) return;
    const doc = host.current();
    const text = host.textOf(doc);
    const sections = namedAs(before.sections, textSections(text, String), () => newBlockId('s'));
    const session = start({ id: newBlockId('src'), over: { doc, text }, sections, isTyped: false, applied: [] }, channel);
    send(channel, { t: 'source', answer: 'changed', session: session.id, sections });
  }

  /** Shows an editor what an earlier one left. */
  function join(channel: Channel): void {
    const [session] = left;
    if (!session || byChannel.has(channel)) return;
    left = left.slice(1);
    byChannel.set(channel, session);
    show(session, channel);
  }

  return {
    join,
    /** Every text that is not in the document yet. */
    typed: (): readonly TypedSource[] => [...new Set([...byChannel.values(), ...left])].filter(session => session.isTyped),
    /** Puts text back that was kept or discarded: the next editor shows it, or one of `channels` at once. */
    restore(typed: TypedSource, channels: Iterable<Channel> = []): void {
      left = [...left, start({ ...typed, isTyped: true, applied: [] })];
      offer(channels);
    },
    /** Forgets every text, and tells no one. */
    clear(): void {
      left = [];
      byChannel.clear();
      byId.clear();
    },
    /** Drops every text that is not in the document, or what is still as in `these`; who sees one sees the document instead. Answers what went. */
    discard(these?: readonly TypedSource[]): readonly TypedSource[] {
      const goes = (session: Session) => session.isTyped && (!these || these.some(({ id, sections }) => id === session.id && isSame(sections, session.sections)));
      const gone = [...new Set([...byChannel.values(), ...left])].filter(goes).map(({ id, over, sections }) => ({ id, over, sections }));
      left = left.filter(session => !goes(session));
      for (const [channel, session] of [...byChannel]) if (goes(session)) showFresh(channel, undefined, true);
      host.changed();
      return gone;
    },
    /** The person left, and this run may end: unless it is kept, what the next `write` brings goes into the document. */
    expectLast(channel: Channel): void {
      const session = byChannel.get(channel);
      if (session && !host.isKept()) session.isDue = true;
    },
    /** Puts all that is typed into the document; false when something was kept out, which one of `channels` then shows. */
    settle(channels: Iterable<Channel>): boolean {
      for (const [channel, session] of [...byChannel]) if (session.isTyped && !session.stopped) answer(session, channel);
      for (const session of left) if (!session.stopped) put(session, undefined);
      left = left.filter(session => session.isTyped);
      offer(channels);
      return left.length === 0 && [...byChannel.values()].every(session => !session.isTyped);
    },
    /** Only `apply` changes the document: source half typed, such as an open fence, reads as another document. */
    take(channel: Channel, msg: SourceMessage): void {
      if (msg.action === 'open') {
        const typed = byChannel.get(channel);
        if (typed?.isTyped) return show(typed, channel, msg.at);
        // What an earlier page left comes before new text.
        if (left.length > 0) {
          byChannel.delete(channel);
          return join(channel);
        }
        showFresh(channel, msg.at);
        return;
      }
      if (msg.action === 'close') {
        const session = byChannel.get(channel);
        byChannel.delete(channel);
        host.changed();
        const at = session && msg.caret && placeOf(session, msg.caret);
        if (msg.caret) send(channel, { t: 'source', answer: 'closed', ...(at ? { at } : {}) });
        return;
      }
      if (msg.action === 'compare') {
        const shown = byChannel.get(channel);
        const diff = shown && compare(shown);
        send(channel, { t: 'comparison', of: 'source', ...(diff ? { diff } : {}) });
        return;
      }
      if (msg.action === 'write') write(channel, msg);
      const session = byChannel.get(channel);
      if (!session || (msg.action === 'write' && !(session.isDue && session.isTyped))) return;
      session.isDue = false;
      const ask = msg.action === 'apply' ? msg.ask : undefined;
      if (session.isTyped) answer(session, channel, ask, msg.action === 'apply' && msg.includeStopped);
      else send(channel, { t: 'source', answer: 'unchanged', ...(ask === undefined ? {} : { ask }) });
    },
    /** Whether this editor shows the document as Markdown. */
    isOpen: (channel: Channel): boolean => byChannel.has(channel),
    /** Whether this editor has text the document could not take: an undo or redo would part the two. */
    isHeldUp: (channel: Channel): boolean => byChannel.get(channel)?.isTyped === true,
    follow,
    /** The channel closed with text not applied, so it was cut off: the text waits for the next editor, or goes into the document when nothing would keep it. */
    leave(channel: Channel): void {
      const session = byChannel.get(channel);
      byChannel.delete(channel);
      if (!session?.isTyped) return;
      // What the document cannot hold is not dropped unasked, not even where nothing keeps the text for long.
      if (!host.isKept() && !session.stopped) put(session, channel);
      if (session.isTyped) left = [...left, session];
      host.changed();
    },
  };
}
