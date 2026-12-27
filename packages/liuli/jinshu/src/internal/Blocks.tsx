import { cx, useElement, useEnv, useLocal, useVideo, type Child, type RateChangeEvent, type Video, type VideoEvent, type VideoPauseEvent, type VideoTimeEvent } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { CopyButton } from '@liulidesign/core/CopyButton';
import { Details } from '@liulidesign/core/Details';
import { Lightbox } from '@liulidesign/core/Lightbox';
import { Skeleton, SkeletonGroup } from '@liulidesign/core/Skeleton';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
import { plainText, tableColumnCount } from '../schema/helpers';
import { validateSrc } from '../schema/validate';
import type {
  AudioBlock,
  BlockProps,
  CalloutBlock,
  CodeBlock,
  ColumnsBlock,
  DetailsBlock,
  ExtensionBlock,
  FileBlock,
  FilePolicy,
  HeadingBlock,
  ImageBlock,
  JinshuBlock,
  ListBlock,
  MathBlock,
  MediaPolicy,
  MediaSeek,
  ParagraphBlock,
  QuoteBlock,
  TableBlock,
  VideoBlock,
} from '../schema/types';
import { renderInlineRuns, type InlineAtomRenderer } from './InlineRuns';
import { MathFormulaView } from './MathView';
import { renderHighlightedCodeLine } from './codeHighlight';
import { jinshuText } from '../i18n/text';
import { blockElementId } from '../nav';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';

import type { CustomBlockRenderer } from '../renderers';

export type { CustomBlockRenderer };

export interface ResumeMedia {
  readonly src: string;
  readonly positionMs: number;
  /** The furthest point watched. */
  readonly playedMs: number;
}

/** Shared, mutable count of `select-text` nodes still allowed this render (the View caps them per page). */
export interface SelectBudget {
  left: number;
}

export interface BlockRenderContext {
  readonly mode: 'view' | 'edit';
  /** The instance scope for block element ids; without it blocks carry no `id` (a diff's before/after pairs). */
  readonly idScope?: string;
  /** The instance's test id; block test ids hang under it, and without it blocks carry none. */
  readonly testScope?: string;
  readonly resolveSrc?: (src: string) => string;
  readonly filePolicy?: FilePolicy;
  readonly mediaPolicy?: MediaPolicy;
  readonly customBlocks?: Readonly<Record<string, CustomBlockRenderer>>;
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  readonly isSelectable?: boolean;
  /** When set, each selectable text node takes one from it; past zero, text renders unselectable. */
  readonly selectBudget?: SelectBudget;
  readonly targetBlockId?: string | null;
  /** Where to resume media and how far it was watched, by block id; ignored for another `src`. */
  readonly resumeMedia?: Readonly<Record<string, ResumeMedia>>;
  /** Filled with each media block's player, so the reader can pause what scrolls away. */
  readonly players?: Map<string, Video>;
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  readonly onInPageLink?: (targetBlockId: string) => void;
  readonly onFileClick?: (src: string, details: { readonly blockId: string; readonly action: 'open' | 'download' }) => void;
  /** `clicks` counts presses in a row, so a second one can preview. */
  readonly onOpenImage?: (blockId: string, details: { readonly clicks: number }) => void;
  /**
   * Set while an editor's media block is not selected: a press anywhere on video, audio or a file selects
   * it instead of reaching its controls; on the play control, `play` is true, and it plays as well.
   */
  readonly onPressMedia?: (blockId: string, details: { readonly play: boolean }) => void;
  /** The reader's code blocks carry Copy; the editor's and a diff's do not. */
  readonly hasCodeCopyButton?: boolean;
  readonly onCopyCode?: (code: string, details: { readonly blockId: string }) => void;
  readonly onEmitBlockEvent?: (blockId: string, type: string, data: unknown) => void;
  readonly onPlayedSegment?: (blockId: string, src: string, range: [number, number], durationMs: number, rate: number, ended?: true, at?: number) => void;
  readonly onToggleTask?: (blockId: string, itemId: string, checked: boolean) => void;
  readonly onUpdateCustomAttributes?: (blockId: string, attributes: Record<string, unknown>) => void;
  readonly highlightedBlockIds?: ReadonlySet<string>;
  /** Blocks an agent changed, marked at their start edge. */
  readonly agentChangedBlockIds?: ReadonlySet<string>;
}

const TICK_PATH = [
  { d: 'M3.5 8.5l3 3 6-7', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' },
] as const;

function safeResolveSrc(src: string, resolveSrc?: (s: string) => string): string | null {
  const resolved = resolveSrc ? resolveSrc(src) : src;
  const err = validateSrc(resolved);
  return err ? null : resolved;
}

function formatBytes(bytes?: number): string {
  if (bytes === undefined || bytes < 0) return '';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatTimeMs(ms?: number): string {
  if (ms === undefined || ms < 0) return '0:00';
  const totalSec = Math.floor(ms / 1000);
  const min = Math.floor(totalSec / 60);
  const sec = totalSec % 60;
  return `${min}:${sec < 10 ? '0' : ''}${sec}`;
}

function fileExtLabel(block: FileBlock): string {
  const dot = block.name.lastIndexOf('.');
  if (dot >= 0 && dot < block.name.length - 1) {
    return block.name.slice(dot + 1).toUpperCase().slice(0, 6);
  }
  if (block.mimeType) {
    const slash = block.mimeType.indexOf('/');
    return (slash >= 0 ? block.mimeType.slice(slash + 1) : block.mimeType).toUpperCase().slice(0, 6);
  }
  return 'FILE';
}

function containsBlockId(blocks: readonly JinshuBlock[], targetId: string | null | undefined): boolean {
  if (!targetId) return false;
  for (const b of blocks) {
    if (b.id === targetId) return true;
    if ((b.type === 'quote' || b.type === 'callout' || b.type === 'details') && containsBlockId(b.blocks, targetId)) return true;
    if (b.type === 'list' && b.items.some(i => i.id === targetId || (i.blocks && containsBlockId(i.blocks, targetId)))) return true;
    if (b.type === 'columns' && b.columns.some(c => c.id === targetId || containsBlockId(c.blocks, targetId))) return true;
    if (b.type === 'table' && b.rows.some(row => row.id === targetId)) return true;
  }
  return false;
}

function blockTestId(blockId: string, ctx: BlockRenderContext): string | undefined {
  return ctx.testScope && `${ctx.testScope}-block-${blockId}`;
}

function blockDomId(blockId: string, ctx: BlockRenderContext): string | undefined {
  return ctx.idScope === undefined ? undefined : blockElementId(ctx.idScope, blockId);
}

/** Whether this text node may be selectable; consumes one from the page budget. */
function takeSelect(ctx: BlockRenderContext): boolean {
  if (!ctx.isSelectable) return false;
  if (!ctx.selectBudget) return true;
  if (ctx.selectBudget.left <= 0) return false;
  ctx.selectBudget.left -= 1;
  return true;
}

/** The gap above a block, by what precedes it: headings breathe more above than below. */
export function blockTopSpacing(prevType: string | null, currType: string): string | undefined {
  const s = r.spacing;
  if (prevType === null) return undefined;
  if (currType === 'heading') return prevType === 'heading' ? s.headingAfterHeading : s.heading;
  if (prevType === 'heading') return s.afterHeading;
  if (currType === 'divider' || prevType === 'divider') return s.divider;
  if (SPACIOUS.has(currType)) return s.spacious;
  return s.text;
}

const SPACIOUS = new Set(['callout', 'code', 'table', 'image', 'video', 'audio', 'file', 'columns', 'math']);

// LingXia caps one <text> at 256 runs; leave headroom for the trailing newlines.
const CODE_RUN_BUDGET = 220;
const codeLinesCache = new WeakMap<object, { readonly code: string; readonly lines: readonly string[] }>();

function splitCodeLines(block: Pick<CodeBlock, 'code'>): readonly string[] {
  const hit = codeLinesCache.get(block);
  if (hit && hit.code === block.code) return hit.lines;
  const lines = block.code.split('\n');
  codeLinesCache.set(block, { code: block.code, lines });
  return lines;
}

/** A code block's frame, shared by the reader and the editor: one header (file · language, then an action), numbered lines. */
export function CodeFrame({
  block,
  id,
  testId,
  isSelectable = false,
  action,
  className,
}: {
  block: Pick<CodeBlock, 'code' | 'language' | 'filename' | 'highlightLines'>;
  id?: string;
  testId?: string;
  isSelectable?: boolean;
  action?: Child;
  className?: string;
}) {
  const lines = splitCodeLines(block);
  const marked = new Set(block.highlightLines ?? []);
  const hasMarks = marked.size > 0;

  // One <text> for the whole block (one selection, one select budget slot), colored per token.
  let runsLeft = CODE_RUN_BUDGET;
  const body = lines.map((line, idx) => {
    const end = idx < lines.length - 1 ? '\n' : '';
    const highlighted = runsLeft > 8 ? renderHighlightedCodeLine(line, block.language, `l${idx}`) : line || ' ';
    const cost = Array.isArray(highlighted) ? highlighted.length + 1 : 1;
    runsLeft -= cost;
    return (
      <span key={`l-${idx}`}>
        {Array.isArray(highlighted) ? [...highlighted, end] : `${highlighted}${end}`}
      </span>
    );
  });

  return (
    <view id={id} data-testid={testId} className={cx(r.code.root, className)}>
      <view className={r.code.header}>
        <text className={r.code.lang}>{codeTitle(block)}</text>
        {action}
      </view>
      <scroll className={r.code.body}>
        <view className={r.code.lines}>
          {/* Each tint row is `h-[1.5em]` matching `leading-[1.5]` on the same `text-footnote` parent — zero drift at any textScale. */}
          {hasMarks && (
            <view aria-hidden className={r.code.marks}>
              {lines.map((_, idx) => (
                <view
                  key={`hl-${idx}`}
                  className={cx(r.code.mark, marked.has(idx + 1) && r.code.markOn)}
                />
              ))}
            </view>
          )}
          <CodeLineNumbers count={lines.length} testId={testId && `${testId}-numbers`} />
          <text className={cx(r.code.text, isSelectable && r.selectable)}>
            {body}
          </text>
        </view>
      </scroll>
    </view>
  );
}

/** The header title: file and language, or the language alone. */
export function codeTitle(block: Pick<CodeBlock, 'language' | 'filename'>): string {
  const language = block.language || jinshuText('@jinshu.view.code.plainText');
  return block.filename ? `${block.filename} · ${language}` : language;
}

const LINE_NUMBERS_CACHE_MAX = 256;
const lineNumbersCache = new Map<number, string>();
function cachedLineNumbers(count: number): string {
  const n = Math.max(1, count);
  const cached = lineNumbersCache.get(n);
  if (cached !== undefined) return cached;
  const built = Array.from({ length: n }, (_, idx) => `${idx + 1}`).join('\n');
  if (lineNumbersCache.size >= LINE_NUMBERS_CACHE_MAX) {
    const oldest = lineNumbersCache.keys().next().value;
    if (oldest !== undefined) lineNumbersCache.delete(oldest);
  }
  lineNumbersCache.set(n, built);
  return built;
}

/** The line-number gutter; the editor puts the same one beside its field. */
export function CodeLineNumbers({ count, testId }: { count: number; testId?: string }) {
  return (
    <text aria-hidden data-testid={testId} className={r.code.numbers}>
      {cachedLineNumbers(count)}
    </text>
  );
}

function JinshuCodeBlockView({ block, ctx }: { block: CodeBlock; ctx: BlockRenderContext }) {
  const testId = blockTestId(block.id, ctx);
  return (
    <CodeFrame
      block={block}
      id={blockDomId(block.id, ctx)}
      testId={testId}
      isSelectable={takeSelect(ctx)}
      action={
        ctx.hasCodeCopyButton && (
          <CopyButton
            text={block.code}
            label={jinshuText('@jinshu.view.code.copy')}
            variant="ghost"
            onCopy={code => ctx.onCopyCode?.(code, { blockId: block.id })}
            data-testid={testId && `${testId}-copy`}
          />
        )
      }
    />
  );
}

/** A table's frame, shared by the reader and the editor: wider than the frame, the grid scrolls sideways and fades at each edge it runs under. */
export function TableFrame({ table, id, testId, children }: { table: TableBlock; id?: string; testId?: string; children: Child }) {
  const blockId = table.id;
  const frame = useElement();
  const grid = useElement();
  const edges = useLocal({ start: true, end: false });
  const room = frame.box?.width;
  const need = grid.box?.width;
  const overflows = room !== undefined && need !== undefined && need > room + 0.5;
  const under = !edges.value.start && !edges.value.end ? 'both' : !edges.value.start ? 'start' : !edges.value.end ? 'end' : undefined;
  return (
    <view id={id} data-testid={testId} ref={frame} className={r.table.frame}>
      <scroll
        data-testid={testId && `${testId}-scroll`}
        className={cx(r.table.scroll, overflows && under && r.table.more[under])}
        scrollEdgeAction={({ edge, at }) => edges.set({ ...edges.value, [edge]: at })}
      >
        <view ref={grid} className={r.table.grid} style={{ minWidth: tableMinWidth(table) }}>
          {children}
        </view>
      </scroll>
    </view>
  );
}

function JinshuImageBlockView({ block, ctx }: { block: ImageBlock; ctx: BlockRenderContext }) {
  const failed = useLocal(false);
  const retryCount = useLocal(0);
  const lightboxOpen = useLocal(false);
  const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
  const captionText = block.caption ? plainText(block.caption) : undefined;

  const sizeClass = r.image.size[block.size ?? 'full'];

  if (!resolved || failed.value) {
    return (
      <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={cx(sizeClass, r.media.errorBox)}>
        <text className={r.media.error}>{!resolved ? jinshuText('@jinshu.view.image.blocked') : jinshuText('@jinshu.view.image.failed')}</text>
        {resolved && (
          <Button
            label={jinshuText('@jinshu.view.retry')}
            size="sm"
            variant="tonal"
            onClick={() => {
              failed.set(false);
              retryCount.set(retryCount.value + 1);
            }}
          />
        )}
      </view>
    );
  }

  const aspectRatio = block.width && block.height && block.height > 0 ? block.width / block.height : undefined;

  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={cx(sizeClass, r.image.figure)}>
      <button
        aria-label={block.alt || captionText || jinshuText('@jinshu.view.image.open')}
        onClick={event => {
          if (ctx.onOpenImage) ctx.onOpenImage(block.id, { clicks: event.detail });
          else lightboxOpen.set(true);
        }}
        className={r.image.frame}
        style={{ aspectRatio: aspectRatio ?? 4 / 3 }}
      >
        <image
          src={resolved}
          alt={block.alt ?? ''}
          retryKey={String(retryCount.value)}
          onError={() => failed.set(true)}
          className={r.image.picture}
          style={{ objectFit: aspectRatio ? 'cover' : 'contain' }}
        />
      </button>
      {block.caption && block.caption.length > 0 && (
        <text className={r.media.caption}>
          {renderInlineRuns(block.caption, {
            blockId: block.id,
            onLinkClick: ctx.onLinkClick,
            onInPageLink: ctx.onInPageLink,
            customInlines: ctx.customInlines,
          })}
        </text>
      )}
      {!ctx.onOpenImage && ctx.mode !== 'edit' && (
        <Lightbox
          open={lightboxOpen.value}
          onOpenChange={open => lightboxOpen.set(open)}
          label={block.alt || jinshuText('@jinshu.view.image.preview')}
          items={[{ src: resolved, alt: block.alt ?? '', caption: captionText }]}
        />
      )}
    </view>
  );
}

/**
 * Real playback observation for a `<video>` (video and audio blocks): each played stretch is reported
 * once it ends (pause, end, seek, rate change), `seek: 'played-only'` snaps a forward seek back to the
 * furthest point already played (from `resumeMedia` on), `seek: 'none'` snaps any seek back but a start
 * over, `maxRate` clamps the rate, and `resumeMedia`
 * seeks on first metadata.
 */
function usePlaybackTracking(blockId: string, src: string, ctx: BlockRenderContext, player: ReturnType<typeof useVideo>, policy: MediaPolicy | undefined, knownDurationMs?: number) {
  ctx.players?.set(blockId, player);
  const resume = ctx.resumeMedia?.[blockId];
  const fromResume = resume && resume.src === src ? resume : undefined;
  const segStartMs = useLocal<number | null>(null);
  const maxPlayedMs = useLocal(fromResume?.playedMs ?? 0);
  const lastMs = useLocal(0);
  // The update before the last one: a landed seek is told right after its own update.
  const beforeMs = useLocal(0);
  // Under `seek: 'none'`, where this tracker itself sends the player.
  const aimMs = useLocal<number | null>(null);
  const resumed = useLocal(false);
  const durationMs = knownDurationMs ?? (player.duration !== null ? Math.round(player.duration * 1000) : 0);

  const closeSegment = (at: number, endMs: number, ended?: true) => {
    const start = segStartMs.value;
    segStartMs.set(null);
    if (start === null || endMs - start < 250) return;
    ctx.onPlayedSegment?.(blockId, src, [Math.round(start), Math.round(endMs)], durationMs || Math.round(endMs), player.playbackRate || 1, ended, at);
  };

  // Mid-seek the player's clock already reads as the target, which was not watched.
  const watchedMs = () => (player.seeking ? lastMs.value : player.currentTime * 1000);

  // Where a seek that landed at `ms`, coming from `from`, has to go: null where it may stay.
  const sendBack = (ms: number, from: number): number | null => {
    if (policy?.seek === 'played-only') return ms > maxPlayedMs.value + 1000 ? maxPlayedMs.value : null;
    // Playing again from the start is not seeking.
    if (policy?.seek !== 'none' || ms < 1000) return null;
    const to = aimMs.value ?? from;
    return Math.abs(ms - to) > 1000 ? to : null;
  };

  return {
    maxPlayedMs: maxPlayedMs.value,
    durationMs,
    handlers: {
      onLoadedMetadata: () => {
        const at = fromResume?.positionMs;
        if (!resumed.value && at !== undefined && at > 0) {
          resumed.set(true);
          aimMs.set(at);
          void player.seek(at / 1000);
        }
      },
      onPlay: () => segStartMs.set(watchedMs()),
      onTimeUpdate: (e: VideoTimeEvent) => {
        const ms = e.currentTime * 1000;
        // Played means reached from the previous update: a jump past it is a seek, not watching.
        const playedOn = ms - lastMs.value < 2000;
        beforeMs.set(lastMs.value);
        lastMs.set(ms);
        if (segStartMs.value === null && !player.paused) segStartMs.set(ms);
        if (ms > maxPlayedMs.value && (playedOn || (policy?.seek ?? 'any') === 'any')) maxPlayedMs.set(ms);
      },
      onPause: (e: VideoPauseEvent) => closeSegment(e.timeStamp, watchedMs()),
      // Sent back from the end, it has not been watched to it.
      onEnded: (e: VideoEvent) => {
        if (player.seeking) closeSegment(e.timeStamp, watchedMs());
        else closeSegment(e.timeStamp, durationMs || player.currentTime * 1000, true);
      },
      onSeeked: (e: VideoTimeEvent) => {
        const ms = e.currentTime * 1000;
        const from = beforeMs.value;
        const back = sendBack(ms, from);
        aimMs.set(back);
        if (back !== null) {
          // It goes on from where it was, as if it had not left.
          lastMs.set(from);
          void player.seek(back / 1000);
          return;
        }
        closeSegment(e.timeStamp, from);
        if (!player.paused) segStartMs.set(ms);
      },
      onRateChange: (e: RateChangeEvent) => {
        if (policy?.maxRate !== undefined && e.playbackRate > policy.maxRate) {
          void player.setPlaybackRate(policy.maxRate);
          return;
        }
        closeSegment(e.timeStamp, watchedMs());
        if (!player.paused) segStartMs.set(watchedMs());
      },
    },
  };
}

function ChapterRow({
  blockId,
  chapters,
  maxPlayedMs,
  policy,
  video: player,
}: {
  blockId: string;
  chapters: readonly { readonly atMs: number; readonly title: string }[];
  maxPlayedMs: number;
  policy: MediaPolicy | undefined;
  video: ReturnType<typeof useVideo>;
}) {
  const nowMs = player.currentTime * 1000;
  return (
    <scroll className={r.chapters.base}>
      <view className={r.chapters.row}>
      {chapters.map((ch, idx) => {
        const blocked = policy?.seek === 'none' || (policy?.seek === 'played-only' && ch.atMs > maxPlayedMs + 1000);
        const isCurrent = nowMs >= ch.atMs && (idx === chapters.length - 1 || nowMs < chapters[idx + 1].atMs);
        return (
          <Button
            key={`${blockId}-ch-${idx}`}
            label={`${formatTimeMs(ch.atMs)} ${ch.title}`}
            size="sm"
            variant={isCurrent ? 'tonal' : 'ghost'}
            disabled={blocked}
            disabledMessage={jinshuText('@jinshu.view.media.notPlayedYet')}
            onClick={() => {
              void player.seek(ch.atMs / 1000);
              if (player.paused) void player.play();
            }}
          />
        );
      })}
      </view>
    </scroll>
  );
}

const SEEK_STRICTNESS = { any: 0, 'played-only': 1, none: 2 } as const;

/** The reader's policy with the video's own rules: a document can tighten what the app allows, never loosen it. */
function videoPolicy(app: MediaPolicy | undefined, block: VideoBlock): MediaPolicy | undefined {
  if (block.seek === undefined && block.maxRate === undefined) return app;
  const seek = [app?.seek, block.seek].filter((s): s is MediaSeek => s !== undefined).sort((a, b) => SEEK_STRICTNESS[b] - SEEK_STRICTNESS[a])[0];
  const rates = [app?.maxRate, block.maxRate].filter((r): r is number => r !== undefined);
  return { ...(seek ? { seek } : {}), ...(rates.length > 0 ? { maxRate: Math.min(...rates) } : {}) };
}

function JinshuVideoBlockView({ block, ctx }: { block: VideoBlock; ctx: BlockRenderContext }) {
  const player = useVideo();
  const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
  const poster = block.poster ? safeResolveSrc(block.poster, ctx.resolveSrc) ?? undefined : undefined;
  const policy = videoPolicy(ctx.mediaPolicy, block);
  const tracking = usePlaybackTracking(block.id, block.src, ctx, player, policy, block.durationMs);
  // The scrubber stops where the tracker does: it knows the resumed ranges, and that a jump is not watching.
  const seekMode = policy?.seek === 'played-only' ? { upTo: (tracking.maxPlayedMs + 1000) / 1000 } : policy?.seek;
  const subtitles = block.subtitles?.flatMap((t, idx) => (t.vtt ? [{ id: `${idx}-${t.lang}`, label: t.label, vtt: t.vtt }] : []));

  if (!resolved) {
    return (
      <view id={blockDomId(block.id, ctx)} className={r.media.errorBox}>
        <text className={r.media.error}>{jinshuText('@jinshu.view.video.blocked')}</text>
      </view>
    );
  }

  const label = block.caption ? plainText(block.caption) : jinshuText('@jinshu.view.video.label');
  const picture = (
    <VideoPlayer player={player} label={label} src={resolved} poster={poster} {...tracking.handlers}
      seekMode={seekMode} maxRate={policy?.maxRate} subtitles={subtitles}
      className={r.video.frame} data-testid={ctx.testScope && `${ctx.testScope}-video-${block.id}`} />
  );
  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={r.video.base}>
      {ctx.onPressMedia ? (
        <view className={r.press.frame}>
          {picture}
          <view className={r.press.center}>
            <button aria-label={mediaBlockName(block)} onClick={() => ctx.onPressMedia?.(block.id, { play: false })} className={r.press.cover} />
            <button
              aria-label={jinshuText('@jinshu.view.audio.play', { title: label })}
              onClick={() => {
                void (player.paused ? player.play() : player.pause());
                ctx.onPressMedia?.(block.id, { play: true });
              }}
              className={r.press.play}
            />
          </view>
        </view>
      ) : (
        picture
      )}
      {block.chapters && block.chapters.length > 0 && (
        <ChapterRow blockId={block.id} chapters={block.chapters} maxPlayedMs={tracking.maxPlayedMs} policy={policy} video={player} />
      )}
      {policy?.seek === 'played-only' && <text className={r.video.seekNote}>{jinshuText('@jinshu.view.video.playedOnly')}</text>}
      {block.caption && block.caption.length > 0 && (
        <text className={r.media.caption}>
          {renderInlineRuns(block.caption, { blockId: block.id, onLinkClick: ctx.onLinkClick, onInPageLink: ctx.onInPageLink, customInlines: ctx.customInlines })}
        </text>
      )}
    </view>
  );
}

/** A media block's name for assistive tech: its kind, then what it shows. */
export function mediaBlockName(block: ImageBlock | VideoBlock | AudioBlock | FileBlock): string {
  const caption = 'caption' in block && block.caption ? plainText(block.caption) : '';
  const name = block.type === 'image' ? block.alt || caption : block.type === 'video' ? caption : block.type === 'audio' ? block.title ?? '' : block.name;
  return name ? jinshuText('@jinshu.editor.media.name', { kind: block.type, name }) : jinshuText('@jinshu.blockType', { type: block.type });
}

const PLAY_PATH = [{ d: 'M8.25 6.6v10.8a.75.75 0 0 0 1.14.64l8.6-5.4a.75.75 0 0 0 0-1.28l-8.6-5.4a.75.75 0 0 0-1.14.64z', fill: 'currentColor' }] as const;
const PAUSE_PATH = [{ d: 'M8 6.5h2v11H8zM14 6.5h2v11h-2z', fill: 'currentColor' }] as const;

/** A real audio player: the source plays through a `<video>` with no picture; controls are an audio card. */
function JinshuAudioBlockView({ block, ctx }: { block: AudioBlock; ctx: BlockRenderContext }) {
  const player = useVideo();
  const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
  const tracking = usePlaybackTracking(block.id, block.src, ctx, player, ctx.mediaPolicy, block.durationMs);
  const durSec = player.duration ?? (block.durationMs ? block.durationMs / 1000 : 0);
  const title = block.title || jinshuText('@jinshu.view.audio.label');

  if (!resolved) {
    return (
      <view id={blockDomId(block.id, ctx)} className={r.media.errorBox}>
        <text className={r.media.error}>{jinshuText('@jinshu.view.audio.blocked')}</text>
      </view>
    );
  }

  const playing = !player.paused && !player.ended;
  const maxRate = ctx.mediaPolicy?.maxRate ?? 2;
  const rates = [1, 1.25, 1.5, 2].filter(rt => rt <= maxRate);
  const currentRate = player.playbackRate || 1;
  const nextRate = rates[(rates.indexOf(currentRate) + 1) % rates.length] ?? 1;

  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={r.audio.card}>
      <video player={player} src={resolved} aria-label={title} className={r.audio.player} {...tracking.handlers} />
      <view className={r.audio.row}>
        <button
          aria-label={playing ? jinshuText('@jinshu.view.audio.pause', { title }) : jinshuText('@jinshu.view.audio.play', { title })}
          data-testid={ctx.testScope && `${ctx.testScope}-audio-${block.id}-toggle`}
          onClick={() => {
            void (playing ? player.pause() : player.play());
            ctx.onPressMedia?.(block.id, { play: true });
          }}
          className={cx(r.audio.toggle, ctx.onPressMedia && r.press.raised)}
        >
          <vector aria-hidden paths={playing ? PAUSE_PATH : PLAY_PATH} viewBox={[0, 0, 24, 24]} className={r.audio.toggleGlyph} />
        </button>
        <view className={r.audio.main}>
          <view className={r.audio.header}>
            <text className={r.audio.title}>{title}</text>
            <view className={r.audio.meta}>
              {rates.length > 1 && (
                <button
                  aria-label={jinshuText('@jinshu.view.audio.rate')}
                  onClick={() => void player.setPlaybackRate(nextRate)}
                  className={r.audio.rateButton}
                >
                  <text className={r.audio.rateText}>{`${currentRate}×`}</text>
                </button>
              )}
              <text className={r.audio.time}>
                {player.error ? jinshuText('@jinshu.view.media.cannotPlay') : player.buffering ? jinshuText('@jinshu.view.media.buffering') : `${formatTimeMs(player.currentTime * 1000)} / ${formatTimeMs(durSec * 1000)}`}
              </text>
            </view>
          </view>
          <slider
            aria-label={jinshuText('@jinshu.view.audio.progress', { title })}
            aria-valuetext={formatTimeMs(player.currentTime * 1000)}
            min={0}
            max={Math.max(1, durSec)}
            step={0.5}
            value={player.currentTime}
            disabled={durSec <= 0 || ctx.mediaPolicy?.seek === 'none'}
            onChangeEnd={v => void player.seek(v)}
            className={r.audio.slider}
          />
        </view>
      </view>
      {player.error && (
        <view className={r.audio.errorRow}>
          <text className={r.audio.error}>{player.error.message}</text>
          {player.error.recoverable && <Button label={jinshuText('@jinshu.view.retry')} size="sm" variant="tonal" onClick={() => void player.retry()} />}
        </view>
      )}
      {block.chapters && block.chapters.length > 0 && (
        <ChapterRow blockId={block.id} chapters={block.chapters} maxPlayedMs={tracking.maxPlayedMs} policy={ctx.mediaPolicy} video={player} />
      )}
      {block.transcript && block.transcript.length > 0 && (
        <Details label={jinshuText('@jinshu.view.audio.transcript')}>
          <view className={r.audio.transcript}>{block.transcript.map((p, idx) => renderBlock(p, idx > 0 ? block.transcript![idx - 1].type : null, ctx))}</view>
        </Details>
      )}
      {ctx.onPressMedia && <button aria-label={mediaBlockName(block)} onClick={() => ctx.onPressMedia?.(block.id, { play: false })} className={r.press.cover} />}
    </view>
  );
}

function JinshuDetailsView({ block, ctx }: { block: DetailsBlock; ctx: BlockRenderContext }) {
  const open = useLocal(block.defaultOpen === true);
  // A navigation target inside forces it open, even when it was mounted closed.
  const forceOpen = containsBlockId(block.blocks, ctx.targetBlockId);
  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)}>
      <Details label={plainText(block.summary) || jinshuText('@jinshu.view.details')} open={open.value || forceOpen} onOpenChange={next => open.set(next)}>
        <view className={r.details.body}>{block.blocks.map((child, idx) => renderBlock(child, idx > 0 ? block.blocks[idx - 1].type : null, ctx))}</view>
      </Details>
    </view>
  );
}

function JinshuFileBlockView({ block, ctx }: { block: FileBlock; ctx: BlockRenderContext }) {
  const effectiveDisplay =
    ctx.filePolicy?.inline === 'never'
      ? 'attachment'
      : block.display ?? ctx.filePolicy?.default ?? 'attachment';

  const metaParts: string[] = [];
  if (block.pageCount !== undefined) metaParts.push(jinshuText('@jinshu.view.file.pages', { count: block.pageCount }));
  if (block.sizeBytes !== undefined) metaParts.push(formatBytes(block.sizeBytes));
  if (block.description) metaParts.push(block.description);

  const act = (action: 'open' | 'download') => {
    const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
    if (!resolved) return;
    ctx.onFileClick?.(resolved, { blockId: block.id, action });
  };

  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={r.file.card}>
      <view className={r.file.main}>
        <text className={r.file.badge}>{fileExtLabel(block)}</text>
        <view className={r.file.info}>
          <text className={r.file.name}>{block.name}</text>
          {metaParts.length > 0 && <text className={r.file.meta}>{metaParts.join(' · ')}</text>}
        </view>
      </view>
      <view className={r.file.actions}>
        {effectiveDisplay === 'inline' && <Badge label={jinshuText('@jinshu.view.file.inline')} tone="info" size="sm" className={r.file.inline} />}
        <Button label={jinshuText('@jinshu.view.file.open')} size="sm" variant="tonal" onClick={() => act('open')} />
        <Button label={jinshuText('@jinshu.view.file.download')} size="sm" variant="ghost" onClick={() => act('download')} />
      </view>
      {ctx.onPressMedia && <button aria-label={mediaBlockName(block)} onClick={() => ctx.onPressMedia?.(block.id, { play: false })} className={r.press.cover} />}
    </view>
  );
}

function JinshuColumnsBlockView({ block, ctx }: { block: ColumnsBlock; ctx: BlockRenderContext }) {
  const env = useEnv();
  // Stack columns vertically on compact screens or enlarged system text scale
  const shouldStack = env.sizeClass === 'compact' || env.textScale >= 1.35;
  return (
    <view
      id={blockDomId(block.id, ctx)}
      data-testid={blockTestId(block.id, ctx)}
      className={shouldStack ? r.columns.stacked : r.columns.base}
    >
      {block.columns.map((col, idx) => {
        const flexGrow = block.widths?.[idx] ?? 1;
        return (
          <view key={col.id} id={blockDomId(col.id, ctx)} className={r.columns.column} style={shouldStack ? undefined : { flexGrow, flexBasis: 0 }}>
            {col.blocks.map((child, cIdx) => renderBlock(child, cIdx > 0 ? col.blocks[cIdx - 1].type : null, ctx))}
          </view>
        );
      })}
    </view>
  );
}

// A wide character (CJK, fullwidth) is about two `ch`; everything else about one.
const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe4f\uff00-\uff60\uffe0-\uffe6]/u;
const chWidth = (text: string) => {
  let n = 0;
  for (const c of text) n += WIDE.test(c) ? 2 : 1;
  return n;
};
/** The widest piece that cannot break: a word, where a wide character is a piece of its own. */
const longestPiece = (text: string) => {
  let most = 0;
  for (const word of text.split(/\s+/)) {
    if (WIDE.test(word)) most = Math.max(most, 2);
    for (const run of word.split(new RegExp(WIDE.source, 'gu'))) most = Math.max(most, chWidth(run));
  }
  return most;
};

const CELL_PAD_CH = 3;
const MIN_COL_CH = 6;
const MAX_MIN_CH = 16;
const MAX_IDEAL_CH = 48;
const columnSizes = new WeakMap<TableBlock, { readonly min: readonly number[]; readonly ideal: readonly number[] }>();

/**
 * Column sizes from content, in `ch`, as an auto table layout does: `ideal` is a column's longest cell
 * on one line, `min` its widest unbreakable piece. Counted once per table object.
 */
export function tableColumnSizes(block: TableBlock): { readonly min: readonly number[]; readonly ideal: readonly number[] } {
  const hit = columnSizes.get(block);
  if (hit) return hit;
  const n = tableColumnCount(block);
  const min = Array.from({ length: n }, () => MIN_COL_CH);
  const ideal = Array.from({ length: n }, () => MIN_COL_CH);
  for (const row of block.rows) {
    row.cells.forEach((cell, c) => {
      if (c >= n) return;
      const text = plainText(cell.runs);
      ideal[c] = Math.max(ideal[c], Math.min(MAX_IDEAL_CH, chWidth(text)));
      min[c] = Math.max(min[c], Math.min(MAX_MIN_CH, longestPiece(text)));
    });
  }
  const sizes = { min: min.map(m => m + CELL_PAD_CH), ideal: ideal.map((w, c) => Math.max(w, min[c]) + CELL_PAD_CH) };
  columnSizes.set(block, sizes);
  return sizes;
}

/**
 * One column's share of the row, the same in every row: space goes by content (or the table's own
 * `widths`), and no column goes below its widest word, so a cell is never clipped while others have room.
 */
export function tableColumnFlex(block: TableBlock, column: number) {
  const sizes = tableColumnSizes(block);
  return { flexGrow: block.widths?.[column] ?? sizes.ideal[column] ?? 1, flexBasis: 0, flexShrink: 0, minWidth: `${sizes.min[column] ?? MIN_COL_CH}ch` as const };
}

/** The width under which the table scrolls sideways: every column at its minimum. */
export function tableMinWidth(block: TableBlock): `${number}ch` {
  return `${tableColumnSizes(block).min.reduce((a, b) => a + b, 0)}ch`;
}

/** Renders a single `JinshuBlock` with contextual spacing and error isolation. */
export function renderBlock(
  block: JinshuBlock,
  prevType: string | null,
  ctx: BlockRenderContext,
): Child {
  const spacing = blockTopSpacing(prevType, block.type);
  const isHighlighted = ctx.highlightedBlockIds?.has(block.id) === true;
  const isAgentChanged = ctx.agentChangedBlockIds?.has(block.id) === true;
  const wrapClass = cx(spacing, isHighlighted && r.highlightUpdate.base, isAgentChanged && 'relative');

  const inlineOpts = {
    blockId: block.id,
    onLinkClick: ctx.onLinkClick,
    onInPageLink: ctx.onInPageLink,
    customInlines: ctx.customInlines,
  };

  let inner: Child;

  switch (block.type) {
    case 'paragraph':
      inner = (
        <text
          id={blockDomId(block.id, ctx)}
          data-testid={blockTestId(block.id, ctx)}
          className={cx(r.paragraph.base, takeSelect(ctx) && r.selectable)}
        >
          {block.runs.length > 0 ? renderInlineRuns(block.runs, inlineOpts) : '\u200B'}
        </text>
      );
      break;

    case 'heading': {
      const headingBlk = block as HeadingBlock;
      inner = (
        <text
          id={blockDomId(headingBlk.id, ctx)}
          data-testid={blockTestId(headingBlk.id, ctx)}
          role="heading"
          aria-level={headingBlk.level}
          className={cx(r.heading.base, r.heading.level[headingBlk.level], takeSelect(ctx) && r.selectable)}
        >
          {renderInlineRuns(headingBlk.runs, inlineOpts)}
        </text>
      );
      break;
    }

    case 'quote': {
      const q = block as QuoteBlock;
      inner = (
        <view id={blockDomId(q.id, ctx)} data-testid={blockTestId(q.id, ctx)} className={r.quote.base}>
          {q.blocks.map((child, idx) => renderBlock(child, idx > 0 ? q.blocks[idx - 1].type : null, ctx))}
        </view>
      );
      break;
    }

    case 'callout': {
      const c = block as CalloutBlock;
      inner = (
        <view id={blockDomId(c.id, ctx)} data-testid={blockTestId(c.id, ctx)} className={cx(r.callout.base, r.callout.tone[c.tone])}>
          {/* Without a title the tone names itself, so a tint is never the only sign of what it is. */}
          <text className={r.callout.title[c.tone]}>
            {c.title && c.title.length > 0 ? renderInlineRuns(c.title, inlineOpts) : jinshuText('@jinshu.calloutTone', { tone: c.tone })}
          </text>
          <view className={r.callout.body}>
            {c.blocks.map((child, idx) => renderBlock(child, idx > 0 ? c.blocks[idx - 1].type : null, ctx))}
          </view>
        </view>
      );
      break;
    }

    case 'details':
      inner = <JinshuDetailsView block={block as DetailsBlock} ctx={ctx} />;
      break;

    case 'list': {
      const l = block as ListBlock;
      const start = l.start ?? 1;
      inner = (
        <view id={blockDomId(l.id, ctx)} data-testid={blockTestId(l.id, ctx)} role="list" className={r.list.base}>
          {l.items.map((item, idx) => (
            <view key={item.id} id={blockDomId(item.id, ctx)} role="listitem" className={r.list.item}>
              {l.style === 'task' ? (
                <button
                  role="menuitemcheckbox"
                  aria-checked={item.checked === true}
                  aria-label={plainText(item.runs) || jinshuText('@jinshu.view.task')}
                  disabled={!ctx.onToggleTask}
                  onClick={() => ctx.onToggleTask?.(l.id, item.id, !(item.checked === true))}
                  className={cx(r.list.checkbox, item.checked ? r.list.checkboxDone : r.list.checkboxOpen)}
                >
                  {item.checked && (
                    <vector aria-hidden paths={TICK_PATH} viewBox={[0, 0, 16, 16]} className={r.list.tick} />
                  )}
                </button>
              ) : (
                <text aria-hidden className={r.list.marker}>
                  {l.style === 'ordered' ? `${start + idx}.` : '•'}
                </text>
              )}
              <view className={r.list.body}>
                {item.runs.length > 0 && (
                  <text className={cx(r.paragraph.base, item.checked && r.list.done)}>
                    {renderInlineRuns(item.runs, { ...inlineOpts, blockId: item.id })}
                  </text>
                )}
                {item.blocks && item.blocks.map((child, cIdx) => renderBlock(child, cIdx > 0 ? item.blocks![cIdx - 1].type : null, ctx))}
              </view>
            </view>
          ))}
        </view>
      );
      break;
    }

    case 'code':
      inner = <JinshuCodeBlockView block={block} ctx={ctx} />;
      break;

    case 'math': {
      const m = block as MathBlock;
      inner = (
        <view id={blockDomId(m.id, ctx)} data-testid={blockTestId(m.id, ctx)} aria-label={m.latex || undefined} className={r.math.root}>
          <scroll className={r.math.scroll}>
            <view className={r.math.inner}>
              <MathFormulaView latex={m.latex} />
            </view>
          </scroll>
        </view>
      );
      break;
    }

    case 'table': {
      const t = block as TableBlock;
      inner = (
        <TableFrame table={t} id={blockDomId(t.id, ctx)} testId={blockTestId(t.id, ctx)}>
          {t.rows.map((row, rIdx) => {
            const isHeader = rIdx === 0 && t.headerRow === true;
            return (
              <view key={`${t.id}-${row.id}`} id={blockDomId(row.id, ctx)} className={isHeader ? cx(r.table.headerRow, ctx.mode === 'view' && r.table.headerPinned) : r.table.row}>
                {row.cells.map((cell, cIdx) => (
                  <view key={`${row.id}-${cIdx}`} style={tableColumnFlex(t, cIdx)} className={r.table.cell.box}>
                    <text className={isHeader ? r.table.cell.header : r.table.cell.text} style={t.align?.[cIdx] ? { textAlign: t.align[cIdx] } : undefined}>
                      {renderInlineRuns(cell.runs, inlineOpts)}
                    </text>
                  </view>
                ))}
              </view>
            );
          })}
        </TableFrame>
      );
      break;
    }

    case 'columns':
      inner = <JinshuColumnsBlockView block={block} ctx={ctx} />;
      break;

    case 'divider':
      inner = <view id={blockDomId(block.id, ctx)} aria-hidden className={r.divider.base} />;
      break;

    case 'image':
      inner = <JinshuImageBlockView block={block} ctx={ctx} />;
      break;

    case 'video':
      inner = <JinshuVideoBlockView block={block} ctx={ctx} />;
      break;

    case 'audio':
      inner = <JinshuAudioBlockView block={block} ctx={ctx} />;
      break;

    case 'file':
      inner = <JinshuFileBlockView block={block} ctx={ctx} />;
      break;

    default: {
      const ext = block as ExtensionBlock;
      const renderer = ctx.customBlocks?.[ext.type];
      if (renderer) {
        try {
          inner = (
            <view id={blockDomId(ext.id, ctx)} data-testid={blockTestId(ext.id, ctx)}>
              {renderer({
                block: ext as any,
                mode: ctx.mode,
                emit: (type, data) => ctx.onEmitBlockEvent?.(ext.id, type, data),
                onUpdateAttributes: attributes => ctx.onUpdateCustomAttributes?.(ext.id, attributes),
              })}
            </view>
          );
        } catch {
          inner = (
            <view id={blockDomId(ext.id, ctx)} className={r.extension.base}>
              <text className={r.extension.failed}>{jinshuText('@jinshu.view.extensionFailed', { type: ext.type })}</text>
              <text className={r.extension.fallback}>{ext.fallback}</text>
            </view>
          );
        }
      } else {
        inner = (
          <view id={blockDomId(ext.id, ctx)} data-testid={blockTestId(ext.id, ctx)} className={r.extension.base}>
            <text className={r.extension.type}>{ext.type}</text>
            <text className={r.extension.fallback}>{ext.fallback}</text>
          </view>
        );
      }
      break;
    }
  }

  return (
    <view key={block.id} className={wrapClass}>
      {inner}
      {/* After the content, so marking a block keeps its content mounted. */}
      {isAgentChanged && <view aria-hidden className={r.agentChanged.base} />}
    </view>
  );
}

/** A document still loading: the reader and the editor show it until the first snapshot. */
export function JinshuSkeleton() {
  return (
    <SkeletonGroup label={jinshuText('@jinshu.editor.loading')} className={r.skeleton.base}>
      <Skeleton shape="text" className={r.skeleton.title} />
      <Skeleton shape="text" lines={3} className={r.skeleton.lines} />
      <Skeleton shape="block" className={r.skeleton.block} />
    </SkeletonGroup>
  );
}

/**
 * One top-level block as its own component, so a render that changed nothing it shows keeps it.
 * `ctx` must hold no per-render objects: the budget and highlight arrive as plain props.
 */
export function BlockBody({
  block,
  prevType = null,
  ctx,
  selectLeft,
  isHighlighted = false,
  isAgentChanged = false,
}: {
  readonly block: JinshuBlock;
  readonly prevType?: string | null;
  readonly ctx: BlockRenderContext;
  readonly selectLeft?: number;
  readonly isHighlighted?: boolean;
  readonly isAgentChanged?: boolean;
}) {
  const own: BlockRenderContext = {
    ...ctx,
    ...(selectLeft !== undefined ? { selectBudget: { left: selectLeft } } : {}),
    ...(isHighlighted ? { highlightedBlockIds: new Set([block.id]) } : {}),
    ...(isAgentChanged ? { agentChangedBlockIds: new Set([block.id]) } : {}),
  };
  return <>{renderBlock(block, prevType, own)}</>;
}
