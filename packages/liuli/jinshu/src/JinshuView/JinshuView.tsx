import {
  cx,
  List,
  reveal,
  useChannel,
  useEditor,
  useElement,
  useEnv,
  useEvery,
  useId,
  useKeyCommand,
  useList,
  useLocal,
  useRef,
  useTimer,
  type Child,
  type Video,
  type VisibleChangeEvent,
} from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { Lightbox, type LightboxItem } from '@liulidesign/core/Lightbox';
import { Tooltip } from '@liulidesign/core/Tooltip';
import type { AgentActivity } from '../source/types';
import type { AgentBatch } from '../source/wire';
import { applyDocDelta, patchList } from '../source/delta';
import { blockContentHash, documentTitle, findBlockById, listBlocks, plainText, walkBlocks } from '../schema/helpers';
import type {
  JinshuBlock,
  FilePolicy,
  HistoryEntry,
  JinshuDocument,
  JinshuProgress,
  MediaPolicy,
  Observation,
} from '../schema/types';
import type { InlineAtomRenderer } from '../internal/InlineRuns';
import { MOST_SHOWN, READER_FRAME, screenOf, shape, shapeOf, type Screen } from '../internal/cost';
import { scaleOf, startLoad, useLoad } from '../internal/load';
import { planRows, rowsFrom, type Plan } from '../internal/plan';
import { cellElement, landOn, landOnHit, type Drawn } from '../internal/landing';
import { openedIn, usePresses, type OpenedMemo } from '../internal/presses';
import { nearRows, Rows, useNearCell, type RowAim } from '../internal/Rows';
import { blockElementId, insideNav, revealTargetId, type JinshuNavHandle } from '../nav';
import { FIND_CAP, FindBar } from '../internal/FindBar';
import { isInToggle, markedBlock } from '../internal/findMarks';
import { findHits, findPattern, type FindHit } from '../internal/textTools';
import { newReadingState, readVisibility, SHOWN_TICK_MS, type ReadingState } from '../internal/reading';
import { useJinshuChannel, type JinshuChannelAction, type WireAction } from '../channel';
import { lineOf } from '../internal/longText';
import { nameOf, nameWith } from '../internal/names';
import { headOf } from '../internal/wholeText';
import { jinshuText } from '../i18n/text';
import { BlockBody, JinshuSkeleton, safeResolveSrc, withSmall, type BlockRenderContext, type ResumeMedia } from '../internal/Blocks';
import { sameIds, stableCallbacks } from '../internal/stable';
import { shallowMemoObject, topLevelBlockId } from '../internal/topOwners';
import { isTightTitle } from '@liulidesign/core/internal/title';
import { jinshuViewRecipe as r } from './JinshuView.recipe';
import { soundDocument } from '../schema/sound';
import { Unavailable } from '../internal/Unavailable';

export { JinshuProvider, type JinshuChannelAction, type JinshuProviderProps } from '../channel';
import type { CustomBlocks, JinshuFileAction } from '../renderers';
export type { CustomBlockView, CustomBlockInsert, CustomBlockRenderer, CustomBlocks, InlineAtomRenderer, JinshuFileAction } from '../renderers';
import { readingOf } from '../schema/upgrade';
import { checkSourceBlocks, customNodesOf, pageRegistry, type PageBlocks } from '../internal/customBlocks';
export { useJinshuNav, type JinshuNavHandle, type JinshuNavState, type JinshuOutline } from '../nav';
// What an `Outline` beside the reader lists, taken out of a document here or in Logic.
export type { OutlineItem } from '../schema/types';

const NO_IDS: readonly string[] = [];

/** Whether the text can be selected. */
export type JinshuViewUserSelect = 'text' | 'none';

/** Lines as wide as reads well, or as the page. */
export type JinshuViewContentWidth = 'prose' | 'full';

/** What a reader shows: a document the page holds, or one of the app's sources, which it follows live. */
export type JinshuViewSubject =
  | ({
      /** A document the page holds; null while it is not here yet, as `useRead`'s `value` is. When it cannot be read, the page says so in the reader's place. A block whose id is missing, malformed or taken twice gets one. */
      readonly doc: JinshuDocument | null;
      /** Whether files may show inline or only as attachments. A source has this in its own options. */
      readonly filePolicy?: FilePolicy;
      readonly docKey?: never;
      readonly channel?: never;
      readonly hasUpdateHighlights?: never;
      readonly hasAgentActivity?: never;
      readonly fallback?: never;
      readonly recoveryActions?: never;
    } & PageBlocks)
  | {
      readonly registry?: never;
      readonly doc?: never;
      /** Which document of the app's sources to show. */
      readonly docKey: string;
      readonly filePolicy?: never;
      /** The page's `syncDoc` action, which Logic answers with `documents.serve`. Defaults to the one of a `JinshuProvider` around it. */
      readonly channel?: JinshuChannelAction;
      /** Tints the blocks a live update changed, briefly. @default false */
      readonly hasUpdateHighlights?: boolean;
      /** Shows what agents do: a mark where one is writing, and a bar naming its latest change, with View and Dismiss, over the blocks it marks. @default true */
      readonly hasAgentActivity?: boolean;
      /** Drawn when the document cannot be shown, in place of why it cannot, Retry and `recoveryActions`. While it loads its shape stands there. */
      readonly fallback?: Child;
      /** The app's own buttons beside why the document cannot be shown: Open again. */
      readonly recoveryActions?: Child;
    };

/** Props of `JinshuView`. */
export type JinshuViewProps = JinshuViewSubject & {
  /** From `useJinshuNav()`, shared with an `Outline` (`{...nav.outline()}`): pressing a heading scrolls the reader to it. Give `nav.onVisibleChange` to the `<scroll>` holding the reader to follow the heading being read and report dwell and position. */
  readonly nav?: JinshuNavHandle;
  /** Saved progress: offers to continue at its position and resumes media where it stopped. Without it, what the source's `progress` store kept. */
  readonly progress?: JinshuProgress;
  /** A top-level block to open at, once: where an agent's change landed (a tool result's `page`). */
  readonly openAt?: string;
  /** What was read and played, in batches: played media ranges and events from custom blocks; dwell per block (while at least half of it, or half the screen, shows and the page is shown) and the reading position once `nav` hears the scroll. Facts only; the app decides what counts as done. Without it, they go to the source's `progress` store. */
  readonly onObserve?: (events: readonly Observation[]) => void;
  /** How media may be scrubbed (`any`, `played-only`, `none`) and the fastest rate offered. */
  readonly mediaPolicy?: MediaPolicy;
  /** Turns a block's `src` into what the page loads: a signed URL, a custom scheme. */
  readonly resolveSrc?: (src: string) => string;
  /** Custom block types, keyed by `x-scope-name`: each its renderer, or `{ renderBlock, insert, maxNodes }`. */
  readonly customBlocks?: CustomBlocks;
  /** Renderers for custom inlines, keyed by `x-scope-name`. */
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  /** Runs with a pressed link's address and, in `details`, its block's id; the app opens it (`lx.openExternal`). Without it only links within the document go anywhere. */
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  /** Runs with a file's address when its Open or Download is pressed, and in `details` its block's id and which; the app opens it (`lx.openFile`) or saves it. Without it a file has no such buttons. */
  readonly onFileClick?: (src: string, details: { readonly blockId: string; readonly action: JinshuFileAction }) => void;
  /** A Copy button on each code block that puts its code on the clipboard. @default true */
  readonly hasCodeCopyButton?: boolean;
  /** A code block's code was copied, with its block's id in `details`: for counting, not for copying. */
  readonly onCodeCopy?: (code: string, details: { readonly blockId: string }) => void;
  /** `text` lets people select and copy everything they can read, however long the document; `none` turns it off. @default 'text' */
  readonly userSelect?: JinshuViewUserSelect;
  /** Finding words with `Mod+F` or `nav.openFind()`: every match is tinted, and Enter goes to the next. @default true */
  readonly hasFind?: boolean;
  /** Shows the document's title above its blocks. @default true */
  readonly hasTitle?: boolean;
  /** `prose` keeps the blocks to a 65-character reading measure; `full` fills the container. @default 'prose' */
  readonly contentWidth?: JinshuViewContentWidth;
  /**
   * Scrolls itself and builds only the blocks near the screen, for documents of hundreds of blocks. Give it a bounded
   * height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>` around it; it hears its own scroll, so `nav`
   * needs no `onVisibleChange` given anywhere. Scrolled to its end, it says so under the last block; one that fits says nothing. Text selection reaches only the blocks built. @default false
   */
  readonly scrollable?: boolean;
  readonly className?: string;
  readonly 'data-testid'?: string;
};


// What a reader keeps outside render state, for as long as `anchor` (one of its cells) lives.
const lives = new WeakMap<object, { readonly reading: ReadingState; readonly players: Map<string, Video>; shownTicks: number; seq: number; session: string; opened?: ListOpen }>();
function liveOf(anchor: object) {
  let live = lives.get(anchor);
  if (!live) lives.set(anchor, (live = { reading: newReadingState(), players: new Map(), shownTicks: 0, seq: 0, session: '' }));
  return live;
}

/** Where a scrollable reader's list opens, by the `openAt` that put it there. */
interface ListOpen {
  readonly key: string | undefined;
  readonly anchor?: { readonly index: number; readonly align: 'start' };
}

// The rows around the blocks: title and resume, and the end mark. Not block ids, which never hold `#`.
const HEAD = Object.freeze({ id: '#head' });
const END = Object.freeze({ id: '#end' });
type Row = typeof HEAD | typeof END | JinshuBlock;
const NO_ROWS: readonly Row[] = Object.freeze([]);
const HEAD_SHAPE = shape({ nodes: 12, px: 60 });
const END_PX = 76;
const END_SHAPE = shape({ nodes: 2, px: END_PX });
const EMPTY_RESUME_MEDIA: Readonly<Record<string, ResumeMedia>> = Object.freeze({});

interface DocViewIndex {
  readonly byId: ReadonlyMap<string, JinshuBlock>;
  readonly topIds: ReadonlySet<string>;
  readonly indexOf: ReadonlyMap<string, number>;
  readonly rows: readonly Row[];
  /** With the end mark, for a reader that scrolls itself. */
  readonly scrolledRows: readonly Row[];
  readonly images: readonly Extract<JinshuBlock, { type: 'image' }>[];
}

const docIndices = new WeakMap<JinshuDocument, DocViewIndex>();
function docIndexOf(doc: JinshuDocument): DocViewIndex {
  let cached = docIndices.get(doc);
  if (cached) return cached;
  const byId = new Map<string, JinshuBlock>();
  const topIds = new Set<string>();
  const indexOf = new Map<string, number>();
  for (let i = 0; i < doc.blocks.length; i++) {
    const b = doc.blocks[i];
    byId.set(b.id, b);
    topIds.add(b.id);
    indexOf.set(b.id, i);
  }
  cached = {
    byId,
    topIds,
    indexOf,
    rows: Object.freeze([HEAD, ...doc.blocks]),
    scrolledRows: Object.freeze([HEAD, ...doc.blocks, END]),
    images: listBlocks(doc, 'image'),
  };
  docIndices.set(doc, cached);
  return cached;
}

/** What agents are doing, as a live reader hears it. */
interface AgentFeedback {
  readonly activities: readonly AgentActivity[];
  /** Not yet dismissed or undone, oldest first. */
  readonly batches: readonly AgentBatch[];
  readonly dismiss: (batchId: string) => void;
}

function LiveJinshuView(props: Extract<JinshuViewProps, { readonly docKey: string }> & { readonly activeChannel: WireAction }) {
  // Until the first snapshot the document is loading, not missing: the skeleton shows, not "unavailable".
  const snapshot = useLocal<{
    docTick: number;
    filePolicy?: FilePolicy;
    highlightedIds: string[];
    activities: AgentActivity[];
    batches: AgentBatch[];
    isOffline?: boolean;
    /** Set once the source says it keeps progress: from then on the View reports what is read. */
    progress?: { readonly kept?: JinshuProgress };
  }>({ docTick: 0, highlightedIds: [], activities: [], batches: [] });
  // Held outside the cell, which copies what it is set to: unchanged blocks keep their identity, so they stay memoised.
  const received = useRef<{ doc: JinshuDocument; revision: number; unreadable?: readonly string[] } | null>(null);
  const steps = useRef<readonly HistoryEntry[]>([]);

  const channel = useChannel(props.activeChannel, {
    params: { doc: props.docKey, role: 'reader' },
    onData(msg) {
      const cur = snapshot.value;
      if (msg.t === 'snapshot' || msg.t === 'delta') {
        const prevDoc = received.current?.doc;
        let nextDoc: JinshuDocument;
        if (msg.t === 'snapshot') nextDoc = msg.doc as JinshuDocument;
        else {
          try {
            if (!prevDoc || received.current?.revision !== msg.base) throw new Error('stale');
            nextDoc = applyDocDelta(prevDoc, msg);
          } catch {
            channel.send({ t: 'open', doc: props.docKey, role: 'reader' });
            return;
          }
        }
        const changed: string[] = [];
        if (props.hasUpdateHighlights && prevDoc) {
          const prevById = new Map(prevDoc.blocks.map(b => [b.id, b]));
          // A delta names what changed; only those are hashed.
          for (const b of msg.t === 'delta' ? msg.blocks : nextDoc.blocks) {
            const was = prevById.get(b.id);
            if (was !== b && (!was || blockContentHash(was) !== blockContentHash(b))) changed.push(b.id);
          }
        }
        checkSourceBlocks(props.customBlocks, nextDoc, msg.unreadable);
        received.current = { doc: nextDoc, revision: msg.revision, unreadable: sameIds(received.current?.unreadable, msg.unreadable) };
        if (props.nav) insideNav(props.nav).showDoc(nextDoc);
        snapshot.set({ ...cur, docTick: cur.docTick + 1, filePolicy: msg.t === 'snapshot' ? msg.policy?.filePolicy : cur.filePolicy, highlightedIds: changed, isOffline: false });
      } else if (msg.t === 'offline') {
        snapshot.set({ ...cur, isOffline: true });
      } else if (msg.t === 'progress') {
        snapshot.set({ ...cur, progress: { kept: msg.progress as JinshuProgress | undefined } });
      } else if (msg.t === 'activity') {
        snapshot.set({ ...cur, activities: msg.activities as AgentActivity[] });
      } else if (msg.t === 'agent-batches') {
        snapshot.set({ ...cur, batches: [...cur.batches, ...(msg.batches as AgentBatch[])] });
      } else if (msg.t === 'history') {
        steps.current = patchList(steps.current, msg, entry => entry.batchId);
        if (cur.batches.length === 0) return;
        // A batch undone from anywhere drops its bar and marks.
        const kept = new Set(steps.current.filter(h => !h.undone).map(h => h.batchId));
        const batches = cur.batches.filter(b => kept.has(b.batchId));
        if (batches.length !== cur.batches.length) snapshot.set({ ...cur, batches });
      }
    },
  });

  const retry = () => {
    snapshot.set({ ...snapshot.value, isOffline: false });
    channel.close();
    void channel.connect();
  };

  const agent: AgentFeedback | undefined =
    props.hasAgentActivity === false
      ? undefined
      : {
          activities: snapshot.value.activities,
          batches: snapshot.value.batches,
          dismiss: batchId => snapshot.set({ ...snapshot.value, batches: snapshot.value.batches.filter(b => b.batchId !== batchId) }),
        };

  return (
    <ControlledJinshuView
      {...props}
      doc={(snapshot.value.docTick > 0 ? received.current?.doc : undefined) ?? null}
      fallback={
        channel.error || snapshot.value.isOffline
          ? (props.fallback ?? <Unavailable error={channel.error} isOffline={!channel.error} onRetry={retry} actions={props.recoveryActions} className={r.unavailable.base} />)
          : undefined
      }
      filePolicy={props.filePolicy ?? snapshot.value.filePolicy}
      unreadable={received.current?.unreadable ?? NO_IDS}
      highlightedIds={snapshot.value.highlightedIds}
      agent={agent}
      progress={props.progress ?? snapshot.value.progress?.kept}
      onObserve={props.onObserve ?? (snapshot.value.progress ? events => channel.send({ t: 'observe', events }) : undefined)}
    />
  );
}

/** Changed top-level blocks in document order. */
function changedTopIds(batches: readonly AgentBatch[], doc: JinshuDocument): string[] {
  const ids = new Set<string>();
  for (const batch of batches) {
    for (const id of batch.blockIds) {
      const top = topLevelBlockId(doc, id);
      if (top) ids.add(top);
    }
  }
  return doc.blocks.filter(b => ids.has(b.id)).map(b => b.id);
}

function ControlledJinshuView({
  doc,
  nav,
  progress,
  openAt,
  onObserve,
  filePolicy,
  mediaPolicy,
  resolveSrc,
  customBlocks,
  customInlines,
  unreadable,
  highlightedIds,
  agent,
  onLinkClick,
  onFileClick,
  hasCodeCopyButton = true,
  onCodeCopy,
  userSelect = 'text',
  hasFind = true,
  hasTitle = true,
  contentWidth = 'prose',
  scrollable = false,
  fallback,
  className,
  'data-testid': testId,
}: Omit<JinshuViewProps, keyof JinshuViewSubject> & {
  /** Null while it is not here yet, or when a source cannot give it: then `fallback` stands there. */
  readonly doc: JinshuDocument | null;
  readonly filePolicy?: FilePolicy;
  readonly unreadable?: readonly string[];
  readonly fallback?: Child;
  readonly highlightedIds?: readonly string[];
  readonly agent?: AgentFeedback;
}) {
  const ownScope = useId();
  // Driven by a nav, the view takes its scope so the nav's `scrollTo` finds the blocks.
  const inside = nav && insideNav(nav);
  const scope = inside ? inside.scope : ownScope;
  const lightboxOpen = useLocal(false);
  const lightboxIndex = useLocal(0);
  const resumeDismissed = useLocal(false);
  const isEndMarked = useLocal(false);
  const openedAt = useLocal('');
  // Without a nav, an in-page link's target, so a fold holding it opens.
  const ownTarget = useLocal<string | null>(null);
  const list = useList();
  const reading = useElement();
  const findField = useEditor();
  const query = useLocal('');
  const finding = useLocal({ open: false, wasOpen: false, matchCase: false, regex: false, at: 0 });
  // The toggle a match was found in, open until the nav goes elsewhere.
  const aim = useLocal<RowAim | null>(null);
  const foundIn = useLocal<{ readonly id: string; readonly seq: number } | null>(null);
  const foundMemo = useRef<{ doc: JinshuDocument; key: string; hits: readonly FindHit[]; byBlock: ReadonlyMap<string, readonly FindHit[]> } | null>(null);
  const settle = useTimer();
  const canFind = hasFind && doc !== null;
  const openFind = () => {
    if (!canFind) return;
    finding.set({ ...finding.value, open: true, wasOpen: true });
    findField.focus();
    findField.setSelection(0, query.value.length);
  };
  useKeyCommand('Mod+F', openFind, { enabled: canFind });
  useKeyCommand('Mod+G', () => stepFind(1), { enabled: canFind && finding.value.open });
  useKeyCommand('Mod+Shift+G', () => stepFind(-1), { enabled: canFind && finding.value.open });
  if (inside) inside.openFind = openFind;
  // Where View is in the latest batch's changed blocks.
  const changeCursor = useLocal({ batch: '', at: 0 });
  const ctxMemo = useRef<BlockRenderContext | null>(null);
  const resumeMediaMemo = useRef<{ source: JinshuProgress['media']; map: Readonly<Record<string, ResumeMedia>> } | null>(null);
  const galleryMemo = useRef<{
    doc: JinshuDocument;
    resolveSrc: typeof resolveSrc;
    gallery: readonly { readonly blockId: string; readonly item: LightboxItem }[];
    items: readonly LightboxItem[];
  } | null>(null);
  const live = liveOf(lightboxOpen);
  const env = useEnv();
  // Timers count only the page's shown time, so these ticks keep a hidden stretch out of dwell.
  useEvery(SHOWN_TICK_MS, () => void live.shownTicks++, { enabled: (nav !== undefined || scrollable) && onObserve !== undefined });

  const nearCell = useNearCell();
  const load = useLoad();
  const planned = useRef<{ readonly rows: readonly Row[]; readonly screen: Screen; readonly opened: ReadonlySet<string>; readonly scale: number; readonly plan: Plan } | null>(null);
  const presses = usePresses();
  const openedMemo = useRef<OpenedMemo | null>(null);
  const markedRows = useRef<{ readonly rows: readonly Row[]; readonly byBlock: ReadonlyMap<string, readonly FindHit[]>; readonly current: FindHit | undefined; readonly marked: readonly Row[] } | null>(null);

  const rootClass = cx(scrollable ? r.root.scrollable : contentWidth === 'full' ? r.root.wide : r.root.base, userSelect === 'text' && r.selectable);

  if (doc === null && fallback === undefined) {
    return (
      <view data-testid={testId} className={cx(rootClass, className)}>
        <JinshuSkeleton />
      </view>
    );
  }

  if (doc === null) {
    return (
      <view data-testid={testId} className={cx(rootClass, className)}>
        {fallback}
      </view>
    );
  }

  const docIdx = docIndexOf(doc);

  const highlightedSet = highlightedIds && highlightedIds.length > 0 ? new Set(highlightedIds) : undefined;

  // `at` is the event's time, when it has one.
  const emitObservations = (events: readonly Observed[], at?: number) => {
    if (!onObserve || events.length === 0) return;
    // One session per mount: a reopened page restarts `seq`, which `reduceObservations` must not drop.
    // Named by the first event's time, else by how many sessions `progress` has seen.
    let sessionId = live.session;
    if (!sessionId) {
      sessionId = `${scope}-${at !== undefined ? Math.round(at).toString(36) : `r${Object.keys(progress?.seenSeq ?? {}).length}`}`;
      live.session = sessionId;
    }
    const first = live.seq + 1;
    live.seq += events.length;
    onObserve(events.map((event, idx) => ({ ...event, seq: first + idx, sessionId }) as Observation));
  };
  const emitObservation = (event: Observed, at?: number) => emitObservations([event], at);

  // Resume : offer to jump back to the last reading position; media seeks on its own metadata.
  const resumeBlockId = progress?.position?.blockId;
  const resumeTarget = resumeBlockId ? findBlockById(doc, resumeBlockId) : undefined;
  const resumeLabel =
    resumeTarget && (resumeTarget.type === 'heading' || resumeTarget.type === 'paragraph') ? headOf(plainText(resumeTarget.runs).trim(), 25) : '';
  let resumeMedia: Readonly<Record<string, ResumeMedia>> = EMPTY_RESUME_MEDIA;
  const rawMedia = progress?.media;
  if (rawMedia) {
    if (resumeMediaMemo.current && resumeMediaMemo.current.source === rawMedia) {
      resumeMedia = resumeMediaMemo.current.map;
    } else {
      const entries = Object.entries(rawMedia);
      if (entries.length > 0) {
        const built: Record<string, ResumeMedia> = {};
        for (const [id, m] of entries) {
          built[id] = { src: m.src, positionMs: m.positionMs, playedMs: m.played.reduce((most, [, end]) => Math.max(most, end), 0) };
        }
        resumeMedia = built;
      }
      resumeMediaMemo.current = { source: rawMedia, map: resumeMedia };
    }
  }

  const navSeq = inside ? inside.seq : 0;
  const target = foundIn.value?.seq === navSeq ? foundIn.value.id : nav ? nav.state.targetBlockId : ownTarget.value;
  // A scrollable reader's row holding a block: the title row comes first.
  const rowOf = (id: string) => {
    const top = topLevelBlockId(doc, id);
    const idx = top ? docIdx.indexOf.get(top) : undefined;
    return idx !== undefined ? idx + 1 : 0;
  };
  /** Goes to top-level block's row first, then to what is in it, once the row is there. */
  const travel = (topId: string, land: () => void) => {
    const row = scrollable ? rowOf(topId) : 0;
    if (aim.value) aim.set(null);
    if (row > 0) {
      list.scrollToIndex(row);
      near.goTo(row);
    } else land();
    settle.after(80, () => { if (!aim.value) land(); });
  };
  const jump = (id: string) => travel(id, () => landOn(doc, scope, id, aim, drawn));
  if (inside) inside.jump = jump;
  const scrollToTarget = (id: string) => {
    const resolved = revealTargetId(doc, id);
    if (!resolved) return;
    if (nav) {
      nav.scrollTo(resolved);
      return;
    }
    ownTarget.set(resolved);
    foundIn.set(null);
    jump(resolved);
  };

  const hitsOf = (search: { readonly query: string; readonly matchCase: boolean; readonly regex: boolean }) => {
    const key = JSON.stringify([search.query, search.matchCase, search.regex]);
    if (foundMemo.current?.doc === doc && foundMemo.current.key === key) return foundMemo.current;
    const pattern = findPattern(search.query, search);
    const hits = pattern?.ok ? findHits(doc, pattern, FIND_CAP + 1, unreadable) : [];
    const byBlock = new Map<string, FindHit[]>();
    for (const hit of hits.slice(0, FIND_CAP)) {
      const held = byBlock.get(hit.blockId);
      if (held) held.push(hit);
      else byBlock.set(hit.blockId, [hit]);
    }
    return (foundMemo.current = { doc, key, hits, byBlock });
  };
  /** Brings a match on screen: its row or block, out of its toggle, or for one not built yet the block around it. */
  const showHit = (hit: FindHit | undefined) => {
    if (!hit) return;
    const { blockId } = hit.field.target;
    const block = docIdx.byId.get(hit.blockId);
    if (block && isInToggle(block, blockId)) foundIn.set({ id: blockId, seq: navSeq });
    travel(hit.blockId, () => landOnHit(doc, scope, hit, aim, drawn));
  };
  const search = (over: { readonly matchCase?: boolean; readonly regex?: boolean }) => {
    const next = { ...finding.value, ...over, at: 0 };
    finding.set(next);
    showHit(hitsOf({ ...next, query: query.value }).hits[0]);
  };
  const stepFind = (by: 1 | -1) => {
    const { hits } = hitsOf({ ...finding.value, query: query.value });
    const count = Math.min(hits.length, FIND_CAP);
    if (count === 0) return;
    const at = (Math.min(finding.value.at, count - 1) + by + count) % count;
    finding.set({ ...finding.value, at });
    showHit(hits[at]);
  };
  const found = finding.value.open && query.value !== '' ? hitsOf({ ...finding.value, query: query.value }) : null;
  const foundCount = found ? Math.min(found.hits.length, FIND_CAP) : 0;
  const currentHit = found?.hits[Math.min(finding.value.at, foundCount - 1)];
  const shownBlock = (block: JinshuBlock) => {
    const hits = found?.byBlock.get(block.id);
    return hits ? markedBlock(block, hits, currentHit?.blockId === block.id ? currentHit : undefined) : block;
  };
  const docRows = scrollable ? docIdx.scrolledRows : docIdx.rows;
  // The matches' marks take nodes too.
  if (found && (markedRows.current?.rows !== docRows || markedRows.current.byBlock !== found.byBlock || markedRows.current.current !== currentHit)) {
    markedRows.current = { rows: docRows, byBlock: found.byBlock, current: currentHit, marked: docRows.map(row => (row === HEAD || row === END ? row : shownBlock(row as JinshuBlock))) };
  }
  const allRows = found ? markedRows.current!.marked : docRows;
  const screen = screenOf(env, contentWidth === 'full', customNodesOf(customBlocks));
  const targetTop = target ? topLevelBlockId(doc, target) : undefined;
  const opened = openedIn(openedMemo, presses, [targetTop ? doc.blocks[docIdx.indexOf.get(targetTop) ?? -1] : undefined], target ? [target] : []);
  const scale = scaleOf(load, screen);
  if (planned.current?.rows !== allRows || planned.current.screen !== screen || planned.current.opened !== opened || planned.current.scale !== scale) {
    planned.current = { rows: allRows, screen, opened, scale, plan: planRows(allRows.map(row => (row === HEAD ? HEAD_SHAPE : row === END ? END_SHAPE : shapeOf(row as JinshuBlock, screen))), screen, { opened, scale, frame: READER_FRAME, most: MOST_SHOWN, isTold: scrollable, last: planned.current?.plan }) };
  }
  const { plan } = planned.current;
  // What a press opens changes nothing else on a page that holds it all.
  if (!plan.isWhole) void presses.tick.value;
  // In a page's own scroll every block is built, as long as one page can hold them; the title is no row of theirs.
  const ownRows = rowsFrom(plan, 1);
  const drawn: Drawn = { screen, isWhole: plan.isWhole, isInRows: !scrollable && !plan.isWhole };
  startLoad(load, screen, plan, scrollable ? 0 : plan.bareOf(0));
  const near = nearRows(nearCell, allRows.length, scrollable ? plan : undefined, screen.height, load, {
    first: () => {
      const top = openAt ? topLevelBlockId(doc, openAt) : undefined;
      return top ? (docIdx.indexOf.get(top) ?? -1) + 1 : 0;
    },
  });
  const findBar = canFind && finding.value.open && (
    <FindBar
      field={findField}
      query={query}
      matchCase={finding.value.matchCase}
      regex={finding.value.regex}
      isInvalid={findPattern(query.value, finding.value)?.ok === false}
      count={foundCount}
      at={Math.min(finding.value.at, Math.max(0, foundCount - 1))}
      isCapped={found !== null && found.hits.length > FIND_CAP}
      onQueryChange={() => search({})}
      onMatchCaseChange={matchCase => search({ matchCase })}
      onRegexChange={regex => search({ regex })}
      onStep={stepFind}
      onOpenChange={open => {
        finding.set({ ...finding.value, open });
        if (!open) reading.focus();
      }}
    />
  );

  // Agent feedback, read-only: every batch not dismissed or undone marks its blocks; the bar is the latest
  // batch, and dismissing it shows the one before, as in the editor.
  const batches = agent?.batches ?? [];
  const changedSet = batches.length > 0 ? new Set(changedTopIds(batches, doc)) : undefined;
  const latestBatch = batches[batches.length - 1];
  const latestOrder = latestBatch ? changedTopIds([latestBatch], doc) : [];
  // What View steps through, plus blocks the batch deleted.
  const latestCount = latestOrder.length + (latestBatch ? latestBatch.blockIds.filter(id => topLevelBlockId(doc, id) === null).length : 0);
  const nextChange = () => {
    if (!latestBatch || latestOrder.length === 0) return;
    const at = changeCursor.value.batch === latestBatch.batchId ? changeCursor.value.at % latestOrder.length : 0;
    changeCursor.set({ batch: latestBatch.batchId, at: at + 1 });
    scrollToTarget(latestOrder[at]);
  };
  // Only writing: a reader is told the text is changing, not who is looking at it.
  const markByBlock = new Map<string, AgentActivity>();
  const topMarks: AgentActivity[] = [];
  for (const act of agent?.activities ?? []) {
    if (act.kind !== 'writing') continue;
    const top = act.blockIds.length > 0 ? topLevelBlockId(doc, act.blockIds[0]) : null;
    if (top && !markByBlock.has(top)) markByBlock.set(top, act);
    else if (!top) topMarks.push(act);
  }
  const renderActivity = (act: AgentActivity, onBlock: boolean) => (
    <view key={`act-${act.id}`} role="status" className={cx(r.activity.base, onBlock && r.activity.block)}>
      <view aria-hidden className={r.activity.dot} />
      <text className={r.activity.text}>{jinshuText('@jinshu.view.agent.writing', { name: act.origin.label ?? act.origin.id })}</text>
    </view>
  );

  // The page's scroll reports what it shows through the nav, or the reader's own list does; the reader turns
  // that into facts. A list names its rows by key, the block's id.
  let onShown: ((event: VisibleChangeEvent) => void) | undefined;
  if (nav || scrollable) {
    const { topIds, byId } = docIdx;
    const prefix = blockElementId(scope, '');
    onShown = event => {
      const shown = event.items.flatMap(item => {
        const id = item.id.startsWith(prefix) ? item.id.slice(prefix.length) : scrollable ? item.id : '';
        return topIds.has(id) ? [{ id, ratio: item.ratio, top: item.top }] : [];
      });
      const { facts, left, headingId } = readVisibility(live.reading, doc, event.timeStamp, shown, {
        viewportHeight: env.viewport.height,
        shownTicks: live.shownTicks,
      });
      for (const id of left) {
        const block = byId.get(id);
        if (!block) continue;
        walkBlocks([block], b => {
          const player = (b.type === 'video' || b.type === 'audio') && live.players.get(b.id);
          if (player && !player.paused) void player.pause();
        });
      }
      if (headingId !== undefined) inside?.setActiveHeading(headingId);
      emitObservations(facts.map(fact => {
        if (fact.kind !== 'dwell') return fact;
        const block = byId.get(fact.blockId);
        return block ? { ...fact, contentHash: blockContentHash(block) } : fact;
      }), event.timeStamp);
    };
    inside?.readers.set('view', onShown);
  }

  // Collect all valid image blocks in document order for seamless multi-image Lightbox browsing (memoised per doc & resolveSrc).
  let galleryEntry = galleryMemo.current;
  if (!galleryEntry || galleryEntry.doc !== doc || galleryEntry.resolveSrc !== resolveSrc) {
    const gallery: { blockId: string; item: LightboxItem }[] = [];
    const items: LightboxItem[] = [];
    for (const img of docIdx.images) {
      const resolved = safeResolveSrc(img.src, resolveSrc);
      if (resolved === null) continue;
      const item: LightboxItem = {
        src: resolved,
        alt: nameOf(img.alt ?? ''),
        ...(img.caption && img.caption.length > 0 ? { caption: plainText(img.caption) } : {}),
      };
      gallery.push({ blockId: img.id, item });
      items.push(item);
    }
    galleryEntry = { doc, resolveSrc, gallery, items };
    galleryMemo.current = galleryEntry;
  }
  const galleryImages = galleryEntry.gallery;

  // Each block is its own component: its callbacks and context object keep their identity, so a parent's
  // re-render that changed nothing a block shows recalls it with a single Object.is pointer check.
  const ctx = shallowMemoObject<BlockRenderContext>(ctxMemo, {
    mode: 'view',
    idScope: scope,
    testScope: testId,
    filePolicy,
    mediaPolicy,
    customBlocks,
    customInlines,
    unreadable,
    isSelectable: userSelect === 'text',
    isRead: true,
    hasCodeCopyButton,
    resumeMedia,
    players: live.players,
    targetBlockId: target,
    aim,
    presses,
    screen,
    load,
    isWhole: plan.isWhole,
    ...stableCallbacks(lightboxOpen, {
      resolveSrc,
      onLinkClick,
      onInPageLink: scrollToTarget,
      onFileClick,
      onOpenImage: (blockId: string) => {
        const idx = galleryImages.findIndex(g => g.blockId === blockId);
        if (idx >= 0) {
          lightboxIndex.set(idx);
          lightboxOpen.set(true);
        }
      },
      onCodeCopy,
      onEmitBlockEvent: (blockId: string, type: string, data: unknown) => {
        emitObservation({ kind: 'block', blockId, type, data });
      },
      onPlayedSegment: (blockId: string, src: string, range: [number, number], durationMs: number, rate: number, ended?: true, at?: number) => {
        emitObservation({
          kind: 'played',
          blockId,
          src,
          range,
          durationMs,
          rate,
          ...(ended ? { ended: true } : {}),
        }, at);
      },
    }),
  });

  // A virtualized header can re-enter in a later render, when earlier JSX handles are stale.
  const renderTitle = () => hasTitle && doc.title && (
    <text role="heading" aria-level={1} className={cx(r.docTitle.base, r.docTitle.read, isTightTitle(doc.title) && r.docTitle.tight)}>
      {lineOf(doc.title)}
    </text>
  );
  const topBar = (findBar || latestBatch || topMarks.length > 0) && (
    <view className={r.agentHeader.base}>
      {findBar}
      {latestBatch && (
        <view role="status" className={r.agentBar.base} data-testid={testId && `${testId}-agent-bar`}>
          <text className={r.agentBar.text}>
            {jinshuText(latestBatch.away ? '@jinshu.view.agent.changedAway' : '@jinshu.view.agent.changed', {
              name: latestBatch.origin.label ?? latestBatch.origin.id,
              count: latestCount,
            })}
          </text>
          <view className={r.agentBar.actions}>
            {latestOrder.length > 0 && (
              <Button label={jinshuText('@jinshu.view.agent.view')} size="sm" variant="ghost" onClick={nextChange} />
            )}
            <Tooltip content={jinshuText('@jinshu.view.agent.dismiss')} placement="bottom">
              <IconButton label={jinshuText('@jinshu.view.agent.dismiss')} icon="close" size="sm" onClick={() => agent?.dismiss(latestBatch.batchId)} />
            </Tooltip>
          </view>
        </view>
      )}
      {topMarks.map(act => renderActivity(act, false))}
    </view>
  );
  const renderResumeBar = () => resumeTarget && !resumeDismissed.value && (
    <view className={r.resume.base}>
      <text className={r.resumeText.base}>
        {resumeLabel ? jinshuText('@jinshu.view.resumeAt', { heading: resumeLabel }) : jinshuText('@jinshu.view.resumeHere')}
      </text>
      <Button
        label={jinshuText('@jinshu.view.resume')}
        size="sm"
        variant="ghost"
        data-testid={testId && `${testId}-resume`}
        onClick={() => {
          resumeDismissed.set(true);
          scrollToTarget(resumeTarget.id);
          emitObservation({ kind: 'position', blockId: resumeTarget.id, offset: progress?.position?.offset ?? 0 });
        }}
      />
      <IconButton label={jinshuText('@jinshu.view.fromStart')} icon="close" size="sm" onClick={() => resumeDismissed.set(true)} />
    </view>
  );

  const foundField = currentHit?.field.target.field;
  const blockAt = (block: JinshuBlock, idx: number) => (
    <BlockBody
      key={block.id}
      block={shownBlock(block)}
      prevType={idx > 0 ? doc.blocks[idx - 1].type : null}
      ctx={withSmall(ctx, plan.smallIn(idx + 1))}
      isHighlighted={highlightedSet?.has(block.id) === true || (currentHit?.field.mathId !== undefined && currentHit.blockId === block.id)}
      isAgentChanged={changedSet?.has(block.id) === true}
      foundCell={typeof foundField === 'object' && currentHit?.blockId === block.id ? cellElement(foundField.cell) : undefined}
    />
  );
  const lightbox = galleryEntry.items.length > 0 && (
    <Lightbox
      open={lightboxOpen.value}
      onOpenChange={open => lightboxOpen.set(open)}
      value={lightboxIndex.value}
      onChange={idx => lightboxIndex.set(idx)}
      label={doc.title ? nameWith('@jinshu.view.imagesOf', { title: doc.title }) : jinshuText('@jinshu.view.images')}
      items={galleryEntry.items}
    />
  );

  // Where the keyboard is once Find closes; a document not searched is no group of its own.
  const region = canFind && finding.value.wasOpen ? { ref: reading, tabIndex: -1 as const, role: 'group' as const, 'aria-label': nameOf(documentTitle(doc)) || jinshuText('@jinshu.editor.title.untitled') } : undefined;

  if (scrollable) {
    // `openAt` opens the list at the row holding its block; a jump (nav, link, resume, View) moves it from its
    // handler. The index is kept from `openAt`, so blocks a live update adds or removes above do not pull the reader back.
    if (!live.opened || live.opened.key !== openAt) {
      const row = openAt ? rowOf(openAt) : 0;
      live.opened = { key: openAt, anchor: row > 0 ? { index: row, align: 'start' } : live.opened?.anchor };
    }
    const measure = contentWidth === 'full' ? r.rows.wide : r.rows.measure;
    const { indexOf } = docIdx;
    return (
      <view {...region} data-testid={testId} className={cx(rootClass, region && r.root.focus, className)}>
        {topBar && <view className={r.rows.row}><view className={measure}>{topBar}</view></view>}
        <List
          items={docRows}
          getKey={row => row.id}
          renderItem={(row, index) => {
            if (near.formOf(index) === 'box') return near.box(index);
            if (row === HEAD) return <view className={r.rows.row}><view className={measure}>{renderTitle()}{renderResumeBar()}</view></view>;
            if (row === END) {
              return (
                <view className={r.rows.row} aria-hidden={!isEndMarked.value}>
                  <text className={cx(r.endMark.base, !isEndMarked.value && r.endMark.hidden)} data-testid={testId && `${testId}-end`}>{jinshuText('@jinshu.view.end')}</text>
                </view>
              );
            }
            const block = row as JinshuBlock;
            const mark = markByBlock.get(block.id);
            return (
              <view className={r.rows.row}>
                <view className={measure}>
                  {mark && renderActivity(mark, true)}
                  {blockAt(block, indexOf.get(block.id) ?? 0)}
                </view>
              </view>
            );
          }}
          ref={list}
          anchor={live.opened.anchor}
          onVisibleChange={event => {
            near.onVisibleChange(event);
            // None for a document that fits, even where the mark's own room makes it scroll.
            const isStartShown = event.items.some(item => item.index !== undefined && item.index <= 1 && item.top > -END_PX);
            const isEnd = !isStartShown && event.items.some(item => item.index === allRows.length - 1);
            if (isEndMarked.value !== isEnd) isEndMarked.set(isEnd);
            (nav ? nav.onVisibleChange : onShown)?.(event);
          }}
          data-testid={testId && `${testId}-list`}
          className={r.rows.list}
        />
        {lightbox}
      </view>
    );
  }

  return (
    <view {...region} data-testid={testId} className={cx(rootClass, region && r.root.focus, className)}>
      {renderTitle()}
      {topBar}
      {renderResumeBar()}
      {drawn.isInRows ? (
        <>
          {/* Opens at its block, which may not be built yet. */}
          {openAt !== undefined && openedAt.value !== openAt && <view key={openAt} aria-hidden onLayout={() => {
            openedAt.set(openAt);
            jump(openAt);
          }} />}
          <Rows
            isLong
            aim={aim}
            className={r.rows.page}
            items={doc.blocks}
            sizes={ownRows}
            load={load}
            keyOf={block => block.id}
            renderRow={(block, idx) => {
              const mark = markByBlock.get(block.id);
              return <view key={block.id}>{mark && renderActivity(mark, true)}{blockAt(block, idx)}</view>;
            }}
          />
        </>
      ) : doc.blocks.flatMap((block, idx) => {
        // A sibling keyed apart, so the block stays mounted as the mark comes and goes.
        const mark = markByBlock.get(block.id);
        const before = mark ? [renderActivity(mark, true)] : [];
        const node = blockAt(block, idx);
        if (block.id !== openAt) return [...before, node];
        // Scrolls there on its first layout; the flag keeps a later relayout from pulling the reader back.
        return [
          ...before,
          <view key={block.id} id={`jinshu-${scope}-o-${block.id}`} onLayout={() => {
            if (openedAt.value === block.id) return;
            openedAt.set(block.id);
            reveal(`jinshu-${scope}-o-${block.id}`);
          }}>
            {node}
          </view>,
        ];
      })}
      {lightbox}
    </view>
  );
}

/** One not numbered yet. */
type Observed = Observation extends infer T ? (T extends Observation ? Omit<T, 'seq' | 'sessionId'> : never) : never;

/**
 * Draws a Jinshu document for reading: `<JinshuView doc={lesson.value} />` for one the page holds, or
 * `<JinshuView docKey="lesson-42" channel={actions.syncDoc} />` to follow one of the app's sources.
 */
export function JinshuView(props: JinshuViewProps) {
  const channel = useJinshuChannel(props);
  const registry = pageRegistry(props);
  if (props.docKey === undefined || !channel) {
    const doc = props.doc ? soundDocument(props.doc) : null;
    const reading = doc && registry ? readingOf(doc, registry) : null;
    return <ControlledJinshuView {...props} doc={reading?.doc ?? doc} unreadable={reading?.unreadable} />;
  }
  return <LiveJinshuView key={props.docKey} {...props} activeChannel={channel} />;
}
