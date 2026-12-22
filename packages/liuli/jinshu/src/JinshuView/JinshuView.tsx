import {
  cx,
  List,
  reveal,
  useChannel,
  useEnv,
  useEvery,
  useId,
  useList,
  useLocal,
  useRef,
  type Child,
  type Video,
  type VisibleChangeEvent,
} from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { Lightbox, type LightboxItem } from '@liulidesign/core/Lightbox';
import { Tooltip } from '@liulidesign/core/Tooltip';
import type { AgentActivity, AgentBatch } from '../source/types';
import { applyDocDelta } from '../source/delta';
import { blockContentHash, findBlockById, listBlocks, plainText, walkBlocks } from '../schema/helpers';
import { validateSrc } from '../schema/validate';
import type {
  DistributiveOmit,
  JinshuBlock,
  FilePolicy,
  HistoryEntry,
  JinshuDocument,
  JinshuProgress,
  MediaPolicy,
  Observation,
} from '../schema/types';
import type { InlineAtomRenderer } from '../internal/InlineRuns';
import { blockElementId, scrollToInPage, setNavJump, setNavReader, type JinshuNavHandle } from '../nav';
import { newReadingState, readVisibility, SHOWN_TICK_MS, type ReadingState } from '../internal/reading';
import { useJinshuChannelContext, type JinshuChannelAction } from '../channel';
import { jinshuText } from '../i18n/text';
import { BlockBody, JinshuSkeleton, type BlockRenderContext, type CustomBlockRenderer, type ResumeMedia } from '../internal/Blocks';
import { selectCost } from '../internal/select';
import { stableCallbacks } from '../internal/stable';
import { shallowMemoObject, topLevelBlockId } from '../internal/topOwners';
import { jinshuViewRecipe as r } from './JinshuView.recipe';
import { MissingFile, missingFileOf } from '../internal/MissingFile';

export { JinshuProvider, type JinshuChannelAction, type JinshuProviderProps } from '../channel';
export type { CustomBlockRenderer, InlineAtomRenderer } from '../renderers';
export { useJinshuNav, type JinshuNavHandle, type JinshuNavState } from '../nav';
// What an `Outline` beside the reader lists, taken out of a document here or in Logic.
export { extractOutline } from '../schema/helpers';
export type { OutlineItem } from '../schema/types';

/** Whether the text can be selected. */
export type JinshuViewUserSelect = 'text' | 'none';

export type JinshuViewFileAction = 'open' | 'download';
export type JinshuViewContentWidth = 'prose' | 'full';

export interface JinshuViewProps {
  /** The document, held by the page: `null` says it is unavailable, `undefined` that it is still loading. Leave it out to read a live `channel`. */
  readonly doc?: JinshuDocument | null;
  /** The page's `syncDoc` action, which Logic answers with `source.serve`: the reader follows the live document. */
  readonly channel?: JinshuChannelAction;
  /** Which document `channel` serves. */
  readonly docKey?: string;
  /** From `useJinshuNav()`, shared with an `Outline`: pressing a heading scrolls the reader to it. Give `nav.onVisibleChange` to the `<scroll>` holding the reader to follow the heading being read and report dwell and position. */
  readonly nav?: JinshuNavHandle;
  /** Saved progress: offers to continue at its position and resumes media where it stopped. On a `channel` whose source has a `progress` store, the source's. */
  readonly resume?: JinshuProgress;
  /** A top-level block to open at, once: where an agent's change landed (a tool result's `page`). */
  readonly openAt?: string;
  /** What was read and played, in batches: played media ranges and events from custom blocks; dwell per block (while at least half of it, or half the screen, shows and the page is shown) and the reading position once `nav` hears the scroll. Facts only; the app decides what counts as done. On a `channel` whose source has a `progress` store, they go to the source. */
  readonly onObserve?: (events: readonly Observation[]) => void;
  /** Whether files may show inline or only as attachments. */
  readonly filePolicy?: FilePolicy;
  /** How media may be scrubbed (`any`, `played-only`, `none`) and the fastest rate offered. */
  readonly mediaPolicy?: MediaPolicy;
  /** Turns a block's `src` into what the page loads: a signed URL, a custom scheme. */
  readonly resolveSrc?: (src: string) => string;
  /** Renderers for the app's own block types, keyed by `x-scope-name`. */
  readonly customBlocks?: Readonly<Record<string, CustomBlockRenderer>>;
  /** Renderers for the app's own inline atoms, keyed by `x-scope-name`. */
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  /** Tints the blocks a live update changed, briefly. @default false */
  readonly hasUpdateHighlights?: boolean;
  /** On a live `channel`, shows what agents do: a mark where one is writing, and a bar naming its latest change, with View and Dismiss, over the blocks it marks. @default true */
  readonly hasAgentFeedback?: boolean;
  /** Runs with a pressed link's address and, in `details`, its block's id; the app opens it. In-page links scroll on their own. */
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  /** Runs with a file's address when its Open or Download is pressed, and in `details` its block's id and which; the app opens it in the system viewer (`lx.openFile`) or saves it. Without it, the buttons do nothing. */
  readonly onFileClick?: (src: string, details: { readonly blockId: string; readonly action: JinshuViewFileAction }) => void;
  /** A Copy button on each code block that puts its code on the clipboard. @default true */
  readonly hasCodeCopyButton?: boolean;
  /** A code block's code was copied, with its block's id in `details`: for counting, not for copying. */
  readonly onCopyCode?: (code: string, details: { readonly blockId: string }) => void;
  /** `text` lets people select and copy the text, up to the page's budget of selectable nodes; `none` turns it off. @default 'text' */
  readonly userSelect?: JinshuViewUserSelect;
  /** Shows the document's title above its blocks. @default true */
  readonly hasTitle?: boolean;
  /** `prose` keeps the blocks to a 65-character reading measure; `full` fills the container. @default 'prose' */
  readonly contentWidth?: JinshuViewContentWidth;
  /**
   * Scrolls itself and builds only the blocks near the screen, for documents of hundreds of blocks. Give it a bounded
   * height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>` around it; it hears its own scroll, so `nav`
   * needs no `onVisibleChange` given anywhere. Text selection reaches only the blocks built. @default false
   */
  readonly scrollable?: boolean;
  /** Drawn in place of the document when it is unavailable. Defaults to one line in the page's language, or for a file that is gone or unreachable, what happened with `fileActions`. */
  readonly fallback?: Child;
  /** As on JinshuEditor: the app's way back to a file that is gone or unreachable. */
  readonly fileActions?: Child;
  readonly className?: string;
  readonly 'data-testid'?: string;
}


// What a reader keeps outside render state, for as long as `anchor` (one of its cells) lives.
const lives = new WeakMap<object, { readonly reading: ReadingState; readonly players: Map<string, Video>; shownTicks: number; opened?: ListOpen }>();
function liveOf(anchor: object) {
  let live = lives.get(anchor);
  if (!live) lives.set(anchor, (live = { reading: newReadingState(), players: new Map(), shownTicks: 0 }));
  return live;
}

/** Where a scrollable reader's list opens, by the `openAt` that put it there. */
interface ListOpen {
  readonly key: string | undefined;
  readonly anchor?: { readonly index: number; readonly align: 'start' };
}

// The row before the blocks: title and resume. Not a block id, which never holds `#`.
const HEAD = Object.freeze({ id: '#head' });
type Row = typeof HEAD | JinshuBlock;
const EMPTY_RESUME_MEDIA: Readonly<Record<string, ResumeMedia>> = Object.freeze({});

interface DocViewIndex {
  readonly byId: ReadonlyMap<string, JinshuBlock>;
  readonly topIds: ReadonlySet<string>;
  readonly indexOf: ReadonlyMap<string, number>;
  readonly rows: readonly Row[];
  readonly images: readonly Extract<JinshuBlock, { type: 'image' }>[];
  readonly selectableAt: readonly number[];
}

const docIndices = new WeakMap<JinshuDocument, DocViewIndex>();
function docIndexOf(doc: JinshuDocument): DocViewIndex {
  let cached = docIndices.get(doc);
  if (cached) return cached;
  const byId = new Map<string, JinshuBlock>();
  const topIds = new Set<string>();
  const indexOf = new Map<string, number>();
  let selectLeft = 56;
  const selectableAt: number[] = new Array(doc.blocks.length);
  for (let i = 0; i < doc.blocks.length; i++) {
    const b = doc.blocks[i];
    byId.set(b.id, b);
    topIds.add(b.id);
    indexOf.set(b.id, i);
    selectableAt[i] = selectLeft;
    selectLeft = Math.max(0, selectLeft - selectCost(b));
  }
  cached = {
    byId,
    topIds,
    indexOf,
    rows: Object.freeze([HEAD, ...doc.blocks]),
    images: listBlocks(doc, 'image'),
    selectableAt,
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

function missingFallback(error: unknown, actions: Child | undefined): Child | undefined {
  const reason = missingFileOf(error);
  return reason ? <MissingFile reason={reason} actions={actions} className={r.unavailable.missing} /> : undefined;
}

function LiveJinshuView(props: JinshuViewProps & { readonly activeChannel: JinshuChannelAction; readonly docKey: string }) {
  // Until the first snapshot the document is loading, not missing: the skeleton shows, not "unavailable".
  const snapshot = useLocal<{
    docTick: number;
    filePolicy?: FilePolicy;
    highlightedIds: string[];
    activities: AgentActivity[];
    batches: AgentBatch[];
    /** Set once the source says it keeps progress: from then on the View reports what is read. */
    progress?: { readonly kept?: JinshuProgress };
  }>({ docTick: 0, highlightedIds: [], activities: [], batches: [] });
  // Held outside the cell, which copies what it is set to: unchanged blocks keep their identity, so they stay memoised.
  const received = useRef<{ doc: JinshuDocument; revision: number } | null>(null);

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
        received.current = { doc: nextDoc, revision: msg.revision };
        snapshot.set({ ...cur, docTick: cur.docTick + 1, filePolicy: msg.t === 'snapshot' ? msg.policy?.filePolicy : cur.filePolicy, highlightedIds: changed });
      } else if (msg.t === 'progress') {
        snapshot.set({ ...cur, progress: { kept: msg.progress as JinshuProgress | undefined } });
      } else if (msg.t === 'activity') {
        snapshot.set({ ...cur, activities: msg.activities as AgentActivity[] });
      } else if (msg.t === 'agent-batches') {
        snapshot.set({ ...cur, batches: [...cur.batches, ...(msg.batches as AgentBatch[])] });
      } else if (msg.t === 'history' && cur.batches.length > 0) {
        // A batch undone from anywhere drops its bar and marks.
        const kept = new Set((msg.entries as HistoryEntry[]).filter(h => !h.undone).map(h => h.batchId));
        const batches = cur.batches.filter(b => kept.has(b.batchId));
        if (batches.length !== cur.batches.length) snapshot.set({ ...cur, batches });
      }
    },
  });

  const agent: AgentFeedback | undefined =
    props.hasAgentFeedback === false
      ? undefined
      : {
          activities: snapshot.value.activities,
          batches: snapshot.value.batches,
          dismiss: batchId => snapshot.set({ ...snapshot.value, batches: snapshot.value.batches.filter(b => b.batchId !== batchId) }),
        };

  return (
    <ControlledJinshuView
      {...props}
      doc={(snapshot.value.docTick > 0 ? received.current?.doc : undefined) ?? (channel.error ? null : undefined)}
      fallback={props.fallback ?? missingFallback(channel.error, props.fileActions)}
      filePolicy={props.filePolicy ?? snapshot.value.filePolicy}
      highlightedIds={snapshot.value.highlightedIds}
      agent={agent}
      resume={props.resume ?? snapshot.value.progress?.kept}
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
  resume,
  openAt,
  onObserve,
  filePolicy,
  mediaPolicy,
  resolveSrc,
  customBlocks,
  customInlines,
  highlightedIds,
  agent,
  onLinkClick,
  onFileClick,
  hasCodeCopyButton = true,
  onCopyCode,
  userSelect = 'text',
  hasTitle = true,
  contentWidth = 'prose',
  scrollable = false,
  fallback,
  className,
  'data-testid': testId,
}: JinshuViewProps & { readonly highlightedIds?: readonly string[]; readonly agent?: AgentFeedback }) {
  const ownScope = useId();
  // Driven by a nav, the view takes its scope so the nav's `scrollTo` finds the blocks.
  const scope = nav ? nav.scope : ownScope;
  const obsSeq = useLocal(0);
  const obsSession = useLocal('');
  const lightboxOpen = useLocal(false);
  const lightboxIndex = useLocal(0);
  const resumeDismissed = useLocal(false);
  const openedAt = useLocal('');
  // Without a nav, an in-page link's target, so a fold holding it opens.
  const ownTarget = useLocal<string | null>(null);
  const list = useList();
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
  const live = liveOf(obsSeq);
  const env = useEnv();
  // Timers count only the page's shown time, so these ticks keep a hidden stretch out of dwell.
  useEvery(SHOWN_TICK_MS, () => void live.shownTicks++, { enabled: (nav !== undefined || scrollable) && onObserve !== undefined });

  const rootClass = scrollable ? r.root.scrollable : contentWidth === 'full' ? r.root.wide : r.root.base;

  if (doc === undefined) {
    return (
      <view data-testid={testId} className={cx(rootClass, className)}>
        <JinshuSkeleton />
      </view>
    );
  }

  if (doc === null) {
    return (
      <view data-testid={testId} className={cx(rootClass, className)}>
        {fallback ?? <text className={r.unavailable.base}>{jinshuText('@jinshu.view.unavailable')}</text>}
      </view>
    );
  }

  const docIdx = docIndexOf(doc);

  const highlightedSet = highlightedIds && highlightedIds.length > 0 ? new Set(highlightedIds) : undefined;

  // `at` is the event's time, when it has one.
  const emitObservations = (events: readonly DistributiveOmit<Observation, 'seq' | 'sessionId'>[], at?: number) => {
    if (!onObserve || events.length === 0) return;
    // One session per mount: a reopened page restarts `seq`, which `reduceObservations` must not drop.
    // Named by the first event's time, else by how many sessions `resume` has seen.
    let sessionId = obsSession.value;
    if (!sessionId) {
      sessionId = `${scope}-${at !== undefined ? Math.round(at).toString(36) : `r${Object.keys(resume?.seenSeq ?? {}).length}`}`;
      obsSession.set(sessionId);
    }
    const first = obsSeq.value + 1;
    obsSeq.set(first + events.length - 1);
    onObserve(events.map((event, idx) => ({ ...event, seq: first + idx, sessionId }) as Observation));
  };
  const emitObservation = (event: DistributiveOmit<Observation, 'seq' | 'sessionId'>, at?: number) => emitObservations([event], at);

  // Selection budget is precomputed per document in `docIdx.selectableAt` (56 selectable text nodes).

  // Resume : offer to jump back to the last reading position; media seeks on its own metadata.
  const resumeBlockId = resume?.position?.blockId;
  const resumeTarget = resumeBlockId ? findBlockById(doc, resumeBlockId) : undefined;
  const resumeLabel =
    resumeTarget && (resumeTarget.type === 'heading' || resumeTarget.type === 'paragraph') ? plainText(resumeTarget.runs).slice(0, 24) : '';
  let resumeMedia: Readonly<Record<string, ResumeMedia>> = EMPTY_RESUME_MEDIA;
  const rawMedia = resume?.media;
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

  const target = nav ? nav.state.targetBlockId : ownTarget.value;
  // A scrollable reader's row holding a block: the title row comes first.
  const rowOf = (id: string) => {
    const top = topLevelBlockId(doc, id);
    const idx = top ? docIdx.indexOf.get(top) : undefined;
    return idx !== undefined ? idx + 1 : 0;
  };
  const jump = (id: string) => {
    const row = rowOf(id);
    if (row > 0) list.scrollToIndex(row);
  };
  if (nav && scrollable) setNavJump(nav, jump);
  const scrollToTarget = (id: string) => {
    const resolved = scrollToInPage(doc, id, scope, nav);
    if (resolved && !nav) {
      ownTarget.set(resolved);
      if (scrollable) jump(resolved);
    }
  };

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
      if (headingId !== undefined) nav?.setActiveHeading(headingId);
      emitObservations(facts.map(fact => {
        if (fact.kind !== 'dwell') return fact;
        const block = byId.get(fact.blockId);
        return block ? { ...fact, contentHash: blockContentHash(block) } : fact;
      }), event.timeStamp);
    };
    if (nav) setNavReader(nav, 'view', onShown);
  }

  // Collect all valid image blocks in document order for seamless multi-image Lightbox browsing (memoised per doc & resolveSrc).
  let galleryEntry = galleryMemo.current;
  if (!galleryEntry || galleryEntry.doc !== doc || galleryEntry.resolveSrc !== resolveSrc) {
    const gallery: { blockId: string; item: LightboxItem }[] = [];
    const items: LightboxItem[] = [];
    for (const img of docIdx.images) {
      const resolved = resolveSrc ? resolveSrc(img.src) : img.src;
      if (validateSrc(resolved)) continue;
      const item: LightboxItem = {
        src: resolved,
        alt: img.alt ?? '',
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
    isSelectable: userSelect === 'text',
    hasCodeCopyButton,
    resumeMedia,
    players: live.players,
    targetBlockId: target,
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
      onCopyCode,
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
    <text role="heading" aria-level={1} className={r.docTitle.base}>
      {doc.title}
    </text>
  );
  const agentHeader = (latestBatch || topMarks.length > 0) && (
    <view className={r.agentHeader.base}>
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
          emitObservation({ kind: 'position', blockId: resumeTarget.id, offset: resume?.position?.offset ?? 0 });
        }}
      />
      <IconButton label={jinshuText('@jinshu.view.fromStart')} icon="close" size="sm" onClick={() => resumeDismissed.set(true)} />
    </view>
  );

  const blockAt = (block: JinshuBlock, idx: number) => (
    <BlockBody
      key={block.id}
      block={block}
      prevType={idx > 0 ? doc.blocks[idx - 1].type : null}
      ctx={ctx}
      selectLeft={userSelect === 'text' ? docIdx.selectableAt[idx] : 0}
      isHighlighted={highlightedSet?.has(block.id) === true}
      isAgentChanged={changedSet?.has(block.id) === true}
    />
  );
  const lightbox = galleryEntry.items.length > 0 && (
    <Lightbox
      open={lightboxOpen.value}
      onOpenChange={open => lightboxOpen.set(open)}
      value={lightboxIndex.value}
      onChange={idx => lightboxIndex.set(idx)}
      label={doc.title ? jinshuText('@jinshu.view.imagesOf', { title: doc.title }) : jinshuText('@jinshu.view.images')}
      items={galleryEntry.items}
    />
  );

  if (scrollable) {
    // `openAt` opens the list at the row holding its block; a jump (nav, link, resume, View) moves it from its
    // handler. The index is kept from `openAt`, so blocks a live update adds or removes above do not pull the reader back.
    if (!live.opened || live.opened.key !== openAt) {
      const row = openAt ? rowOf(openAt) : 0;
      live.opened = { key: openAt, anchor: row > 0 ? { index: row, align: 'start' } : live.opened?.anchor };
    }
    const measure = contentWidth === 'full' ? r.rows.wide : r.rows.measure;
    const { indexOf, rows } = docIdx;
    return (
      <view data-testid={testId} className={cx(r.root.scrollable, className)}>
        {agentHeader && <view className={r.rows.row}><view className={measure}>{agentHeader}</view></view>}
        <List
          items={rows}
          getKey={row => row.id}
          renderItem={row => {
            if (row === HEAD) return <view className={r.rows.row}><view className={measure}>{renderTitle()}{renderResumeBar()}</view></view>;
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
          onVisibleChange={nav ? nav.onVisibleChange : onShown}
          data-testid={testId && `${testId}-list`}
          className={r.rows.list}
        />
        {lightbox}
      </view>
    );
  }

  return (
    <view data-testid={testId} className={cx(contentWidth === 'full' ? r.root.wide : r.root.base, className)}>
      {renderTitle()}
      {agentHeader}
      {renderResumeBar()}
      {doc.blocks.flatMap((block, idx) => {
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

/**
 * Publication-grade GPU View renderer for Jinshu documents .
 * Minimal usage: `<JinshuView doc={doc} />`, or live channel sync: `<JinshuView channel={actions.syncDoc} docKey="lesson-42" />`.
 */
export function JinshuView(props: JinshuViewProps) {
  const ctxChannel = useJinshuChannelContext();
  const activeChannel = props.channel ?? ctxChannel;
  if (activeChannel && props.docKey && props.doc === undefined) {
    return <LiveJinshuView key={props.docKey} {...props} activeChannel={activeChannel} docKey={props.docKey} />;
  }
  return <ControlledJinshuView {...props} />;
}
