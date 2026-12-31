import { cx, useElement, useEnv, useLocal, useRef, useVideo, type Child, type JSX, type Local, type RunChild, type RateChangeEvent, type Video, type VideoEvent, type VideoPauseEvent, type VideoTimeEvent } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { CopyButton } from '@liulidesign/core/CopyButton';
import { Details } from '@liulidesign/core/Details';
import { Lightbox } from '@liulidesign/core/Lightbox';
import { Skeleton, SkeletonGroup } from '@liulidesign/core/Skeleton';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
import { plainText } from '../schema/helpers';
import { headingInlines } from '../schema/validate';
import { validateSrc } from '../schema/validate';
import type {
  AudioBlock,
  CalloutBlock,
  CodeBlock,
  ColumnsBlock,
  DetailsBlock,
  CustomBlock,
  FileBlock,
  FilePolicy,
  HeadingBlock,
  ImageBlock,
  JinshuBlock,
  ListItem,
  MathBlock,
  MediaPolicy,
  MediaSeek,
  HeadingLevel,
  ParagraphBlock,
  QuoteBlock,
  Inline,
  TableAlign,
  TableBlock,
  TableRow,
  VideoBlock,
} from '../schema/types';
import { drawText, plainRuns, renderInlineRuns, type InlineAtomRenderer, type InlineRunsOptions } from './InlineRuns';
import { MathFormulaView } from './MathView';
import { isMany, shapeOf, type Screen } from './cost';
import { cellElement } from './landing';
import { sizesOf, type SmallParts } from './plan';
import { drawRows, type RowAim } from './Rows';
import type { Load } from './load';
import { press, type Presses } from './presses';
import { drawColumns, tableColumnFlex, TableFrame, type ColumnSpan } from './TableFrame';
import { codePartId, codeParts, coloredRuns, MANY_PARTS, type CodePart } from './codeParts';
import { lineOf, runPieces, textPieces } from './longText';
import { isCut, nameOf, nameWith } from './names';
import { mathWeight } from './mathParse';
import { spokenMath } from './spokenMath';
import { isTightTitle } from '@liulidesign/core/internal/title';
import { jinshuText } from '../i18n/text';
import { blockElementId } from '../nav';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';

import type { CustomBlockRenderer, CustomBlocks, JinshuFileAction } from '../renderers';
import { customBlockOf } from './customBlocks';


export interface ResumeMedia {
  readonly src: string;
  readonly positionMs: number;
  /** The furthest point watched. */
  readonly playedMs: number;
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
  readonly customBlocks?: CustomBlocks;
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  /** Custom blocks and inlines whose attributes its code cannot read: they show their fallback. */
  readonly unreadable?: readonly string[];
  /** The reader's text can be selected: its root says so, and a formula, drawn from many pieces, adds its LaTeX. */
  readonly isSelectable?: boolean;
  /** On a page that only shows it: an editor's heading keeps the lines it is typed in. */
  readonly isRead?: boolean;
  readonly targetBlockId?: string | null;
  /** Set to reach a block, item, row or line among those not built yet. */
  readonly aim?: Local<RowAim | null>;
  readonly screen: Screen;
  /** Counts what the lists of the page build. */
  readonly load?: Load;
  /** One page holds the whole document, so it is all built. */
  readonly isWhole?: boolean;
  /** The parts the page has room for only in their small form, by the id of their block, item or row. */
  readonly small?: SmallParts;
  /** Told of each toggle and transcript opened. */
  readonly presses?: Presses;
  /** Where to resume media and how far it was watched, by block id; ignored for another `src`. */
  readonly resumeMedia?: Readonly<Record<string, ResumeMedia>>;
  /** Filled with each media block's player, so the reader can pause what scrolls away. */
  readonly players?: Map<string, Video>;
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  readonly onInPageLink?: (targetBlockId: string) => void;
  readonly onFileClick?: (src: string, details: { readonly blockId: string; readonly action: JinshuFileAction }) => void;
  /** `clicks` counts presses in a row, so a second one can preview. */
  readonly onOpenImage?: (blockId: string, details: { readonly clicks: number }) => void;
  /**
   * Set while an editor's media block is not selected: a press anywhere on video, audio or a file selects
   * it instead of reaching its controls; on the play control, `play` is true, and it plays as well.
   */
  readonly onPressMedia?: (blockId: string, details: { readonly play: boolean; readonly shiftKey?: boolean }) => void;
  /** The reader's code blocks carry Copy; the editor's and a diff's do not. */
  readonly hasCodeCopyButton?: boolean;
  readonly onCodeCopy?: (code: string, details: { readonly blockId: string }) => void;
  readonly onEmitBlockEvent?: (blockId: string, type: string, data: unknown) => void;
  readonly onPlayedSegment?: (blockId: string, src: string, range: [number, number], durationMs: number, rate: number, ended?: true, at?: number) => void;
  readonly onToggleTask?: (blockId: string, itemId: string, checked: boolean) => void;
  readonly onUpdateCustomAttributes?: (blockId: string, attributes: Record<string, unknown>) => void;
  readonly highlightedBlockIds?: ReadonlySet<string>;
  /** The table cell with the current match, by {@link cellElement}. */
  readonly foundCell?: string;
  /** Blocks an agent changed, marked at their start edge. */
  readonly agentChangedBlockIds?: ReadonlySet<string>;
}

const TICK_PATH = [
  { d: 'M3.5 8.5l3 3 6-7', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' },
] as const;

/** Where a file is read from; null where it cannot be. */
export function safeResolveSrc(src: string, resolveSrc?: (s: string) => string): string | null {
  const resolved = resolveSrc ? resolveSrc(src) : src;
  // The host stops the page at a longer address.
  return validateSrc(resolved) || resolved.length > 8_192 || resolved.includes('\0') ? null : resolved;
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
  return jinshuText('@jinshu.blockType', { type: 'file' });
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

/** A function, not a component, as the rows below: scrolling builds these by the dozen. */
function drawCodeLines({ key, id, part, language, marked, numbersId, isSmall }: {
  readonly key: string;
  readonly id: string | undefined;
  readonly part: CodePart;
  readonly language: string | undefined;
  readonly marked: readonly number[] | undefined;
  readonly numbersId: string | undefined;
  readonly isSmall: boolean;
}) {
  const runs: RunChild[] = isSmall
    ? [part.lines.map(line => line || ' ').join('\n')]
    : coloredRuns(part, language).map(run => (run.kind === 'plain' ? run.text : <span key={run.key} className={r.code.token[run.kind]}>{run.text}</span>));
  return (
    <view key={key} id={id} className={r.code.part}>
      {/* Each tint row is `h-[1.5em]` matching `leading-[1.5]` on the same `text-footnote` parent — zero drift at any textScale. */}
      {!isSmall && marked && marked.length > 0 && (
        <view aria-hidden className={r.code.marks}>
          {part.lines.map((_, idx) => (
            <view key={`hl-${idx}`} className={cx(r.code.mark, marked.includes(part.from + idx) && r.code.markOn)} />
          ))}
        </view>
      )}
      <CodeLineNumbers from={part.from} count={part.isRest ? 0 : part.lines.length} testId={numbersId} />
      <text className={r.code.text}>{runs}</text>
    </view>
  );
}

/** A code block's frame, shared by the reader and the editor: one header (file · language, then an action), numbered lines. */
export function CodeFrame({
  block,
  id,
  testId,
  action,
  aim,
  isSmall = false,
  className,
}: {
  block: Pick<CodeBlock, 'id' | 'code' | 'language' | 'filename' | 'highlightLines'>;
  id?: string;
  testId?: string;
  action?: Child;
  aim?: BlockRenderContext['aim'];
  /** Its lines without colors. */
  isSmall?: boolean;
  className?: string;
}) {
  const { parts, count, widest } = codeParts(block);
  const numbersId = testId && `${testId}-numbers`;
  const line = (part: CodePart) => drawCodeLines({ key: codePartId(block.id, part), id: id && `${id}#${part.key}`, part, language: block.language, marked: block.highlightLines, numbersId, isSmall });
  return (
    <view id={id} data-testid={testId} className={cx(r.code.root, className)}>
      <view className={r.code.header}>
        <text className={r.code.lang}>{lineOf(codeTitle(block))}</text>
        {action}
      </view>
      <scroll className={r.code.body}>
        {parts.length === 1 ? (
          line(parts[0])
        ) : (
          // Wide enough for the longest line at once, so the block keeps its width as its parts come and go.
          <view className={r.code.parts} style={{ minWidth: `${Math.min(widest, 1_500) + `${count}`.length + 8}ch` }}>
            {drawRows({ items: parts, isLong: parts.length >= MANY_PARTS, keyOf: part => codePartId(block.id, part), renderRow: line, aim })}
          </view>
        )}
      </scroll>
    </view>
  );
}

/** The header title: file and language, or the language alone. */
export function codeTitle(block: Pick<CodeBlock, 'language' | 'filename'>): string {
  const language = block.language || jinshuText('@jinshu.view.code.plainText');
  return block.filename ? `${block.filename} · ${language}` : language;
}

/** The line-number gutter; the editor puts the same one beside its field. */
export function CodeLineNumbers({ from = 1, count, testId }: { from?: number; count: number; testId?: string }) {
  return (
    <text aria-hidden data-testid={testId} className={r.code.numbers}>
      {count > 0 ? Array.from({ length: count }, (_, idx) => `${from + idx}`).join('\n') : ' '}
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
      aim={ctx.aim}
      isSmall={ctx.small?.has(block.id)}
      action={
        ctx.hasCodeCopyButton && (
          <CopyButton
            text={block.code}
            label={jinshuText('@jinshu.view.code.copy')}
            variant="ghost"
            onCopy={code => ctx.onCodeCopy?.(code, { blockId: block.id })}
            data-testid={testId && `${testId}-copy`}
          />
        )
      }
    />
  );
}

/** What a name leaves out of `text`, read after it. */
const drawUnsaid = (text: string): Child => {
  if (!isCut(text)) return null;
  const prefix = nameOf(text).slice(0, -1);
  return drawText(text.startsWith(prefix) ? text.slice(prefix.length) : text, r.media.unsaid);
};

function JinshuImageBlockView({ block, ctx }: { block: ImageBlock; ctx: BlockRenderContext }) {
  const failed = useLocal(false);
  const imageButton = useElement();
  const retryCount = useLocal(0);
  const lightboxOpen = useLocal(false);
  const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
  const captionText = block.caption ? plainText(block.caption) : undefined;
  const alt = nameOf(block.alt ?? '');
  const description = alt || nameOf(captionText ?? '');

  const sizeClass = r.image.size[block.size ?? 'full'];

  if (!resolved || failed.value) {
    return (
      <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={cx(sizeClass, r.media.errorBox)}>
        {description && drawText(block.alt?.trim() || captionText!, r.media.caption)}
        <text className={r.media.error}>{!resolved ? jinshuText('@jinshu.view.image.blocked') : jinshuText('@jinshu.view.image.failed')}</text>
        {resolved && (
          <Button
            label={jinshuText('@jinshu.view.retry')}
            size="sm"
            variant="tonal"
            onClick={() => {
              failed.set(false);
              retryCount.set(retryCount.value + 1);
              imageButton.focus();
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
        ref={imageButton}
        aria-label={description || jinshuText('@jinshu.editor.edit.holding', {
          name: jinshuText(ctx.mode === 'edit' ? '@jinshu.editor.blockMenu.select' : '@jinshu.view.image.open'),
          text: jinshuText('@jinshu.view.image.undescribed'),
        })}
        onClick={event => {
          if (ctx.onOpenImage) ctx.onOpenImage(block.id, { clicks: event.detail });
          else lightboxOpen.set(true);
        }}
        className={r.image.frame}
        style={{ aspectRatio: aspectRatio ?? 4 / 3 }}
      >
        <image
          src={resolved}
          alt={alt}
          retryKey={String(retryCount.value)}
          onError={() => failed.set(true)}
          className={r.image.picture}
          style={{ objectFit: aspectRatio ? 'cover' : 'contain' }}
        />
      </button>
      {drawUnsaid(block.alt ?? '')}
      {block.caption && block.caption.length > 0 && (
        drawRuns({ runs: runsIn(ctx, block.id, block.caption), className: r.media.caption, opts: { blockId: block.id, onLinkClick: ctx.onLinkClick, onInPageLink: ctx.onInPageLink, customInlines: ctx.customInlines, unreadable: ctx.unreadable } })
      )}
      {!ctx.onOpenImage && ctx.mode !== 'edit' && (
        <Lightbox
          open={lightboxOpen.value}
          onOpenChange={open => lightboxOpen.set(open)}
          label={description || jinshuText('@jinshu.view.image.preview')}
          items={[{ src: resolved, alt, caption: captionText }]}
        />
      )}
    </view>
  );
}

/**
 * Reports each stretch of a video or audio that was really played, without what a seek jumped over.
 * `seek: 'played-only'` sends a seek back to the furthest point played, `'none'` to where it left.
 */
function usePlaybackTracking(blockId: string, src: string, ctx: BlockRenderContext, player: ReturnType<typeof useVideo>, policy: MediaPolicy | undefined, knownDurationMs?: number) {
  ctx.players?.set(blockId, player);
  const resume = ctx.resumeMedia?.[blockId];
  const fromResume = resume && resume.src === src ? resume : undefined;
  const segStartMs = useLocal<number | null>(null);
  const maxPlayedMs = useLocal(fromResume?.playedMs ?? 0);
  const lastMs = useLocal(0);
  // A short seek can look like playback until onSeeked follows its time update.
  const beforeUpdate = useRef<{ from: number; max: number } | null>(null);
  const resumed = useLocal(false);
  const lastAt = useRef<number | null>(null);
  const goingTo = useRef<number | null>(null);
  // The speed of the open stretch: when a change is told, the player has the new one.
  const segRate = useRef(1);
  const durationMs = knownDurationMs ?? (player.duration !== null ? Math.round(player.duration * 1000) : 0);

  const seekTo = (ms: number) => {
    if (!player.canSeek) return;
    goingTo.current = ms;
    player.seek(ms / 1000).catch(() => {
      if (goingTo.current === ms) goingTo.current = null;
    });
  };
  const openSegment = (ms: number) => {
    segRate.current = player.playbackRate || 1;
    segStartMs.set(ms);
  };
  const closeSegment = (at: number, endMs: number, ended?: true) => {
    const start = segStartMs.value;
    segStartMs.set(null);
    if (start === null) return;
    if (endMs > maxPlayedMs.value) maxPlayedMs.set(endMs);
    if (endMs - start < 250) return;
    ctx.onPlayedSegment?.(blockId, src, [Math.round(start), Math.round(endMs)], durationMs || Math.round(endMs), segRate.current, ended, at);
  };
  // During a seek the player already shows the destination.
  const watchedMs = () => player.seeking ? lastMs.value : player.currentTime * 1000;
  const jump = (at: number, from: number, ms: number) => {
    closeSegment(at, from);
    const target = goingTo.current;
    goingTo.current = null;
    const own = target !== null && Math.abs(ms - target) <= 1000;
    let back: number | null = null;
    if (policy?.seek === 'none' && ms >= 1000 && ms !== from) back = from;
    if (policy?.seek === 'played-only' && ms > maxPlayedMs.value + 1000) back = maxPlayedMs.value;
    if (!own && player.canSeek && back !== null) {
      lastMs.set(from);
      seekTo(back);
      return;
    }
    lastMs.set(ms);
    if (!player.paused) openSegment(ms);
  };
  const moveTo = (at: number, ms: number) => {
    beforeUpdate.current = null;
    if (player.seeking) return;
    const from = lastMs.value;
    // Updates can wait while the page scrolls. Allow for playback during that time.
    const played = lastAt.current === null ? 0 : (at - lastAt.current) * segRate.current;
    lastAt.current = player.paused ? null : at;
    if (goingTo.current !== null || ms < from || ms - from > played + 2000) {
      jump(at, from, ms);
      return;
    }
    beforeUpdate.current = { from, max: maxPlayedMs.value };
    lastMs.set(ms);
    if (player.paused) return;
    if (segStartMs.value === null) openSegment(ms);
    else if (ms > maxPlayedMs.value) maxPlayedMs.set(ms);
  };

  return {
    maxPlayedMs: maxPlayedMs.value,
    durationMs,
    handlers: {
      onLoadedMetadata: () => {
        const at = fromResume?.positionMs;
        if (!resumed.value && at !== undefined && at > 0) {
          resumed.set(true);
          seekTo(at);
        }
      },
      onPlay: (e: VideoEvent) => moveTo(e.timeStamp, player.currentTime * 1000),
      onTimeUpdate: (e: VideoTimeEvent) => moveTo(e.timeStamp, e.currentTime * 1000),
      onSeeked: (e: VideoTimeEvent) => {
        const before = beforeUpdate.current;
        if (!before) return;
        beforeUpdate.current = null;
        maxPlayedMs.set(before.max);
        jump(e.timeStamp, before.from, e.currentTime * 1000);
      },
      onPause: (e: VideoPauseEvent) => {
        lastAt.current = null;
        if (!player.ended) closeSegment(e.timeStamp, watchedMs());
      },
      onEnded: (e: VideoEvent) => {
        lastAt.current = null;
        if (player.seeking) closeSegment(e.timeStamp, watchedMs());
        else closeSegment(e.timeStamp, durationMs || watchedMs(), true);
      },
      onRateChange: (e: RateChangeEvent) => {
        if (policy?.maxRate !== undefined && e.playbackRate > policy.maxRate) {
          void player.setPlaybackRate(policy.maxRate);
          return;
        }
        closeSegment(e.timeStamp, watchedMs());
        if (!player.paused) openSegment(watchedMs());
      },
    },
  };
}

function ChapterRow({
  blockId,
  chapters,
  maxPlayedMs,
  policy,
  isSmall,
  video: player,
}: {
  blockId: string;
  chapters: readonly { readonly atMs: number; readonly title: string }[];
  maxPlayedMs: number;
  policy: MediaPolicy | undefined;
  isSmall: boolean;
  video: ReturnType<typeof useVideo>;
}) {
  if (isSmall) return <>{drawText(chapters.map(({ atMs, title }) => `${formatTimeMs(atMs)} ${title}`).join(' · '), r.media.caption)}</>;
  const nowMs = player.currentTime * 1000;
  const nameAt = ({ atMs, title }: (typeof chapters)[number]) => `${formatTimeMs(atMs)} ${title}`;
  return (
    <scroll className={r.chapters.base}>
      <view className={r.chapters.row}>
      {chapters.map((ch, idx) => {
        const blocked = !player.canSeek || policy?.seek === 'none' || (policy?.seek === 'played-only' && ch.atMs > maxPlayedMs + 1000);
        const isCurrent = nowMs >= ch.atMs && (idx === chapters.length - 1 || nowMs < chapters[idx + 1].atMs);
        return (
          <Button
            key={`${blockId}-ch-${idx}`}
            label={nameOf(nameAt(ch))}
            size="sm"
            variant={isCurrent ? 'tonal' : 'ghost'}
            disabled={blocked}
            disabledMessage={player.canSeek ? jinshuText('@jinshu.view.media.notPlayedYet') : undefined}
            onClick={() => {
              void player.seek(ch.atMs / 1000);
              if (player.paused) void player.play();
            }}
          />
        );
      })}
      {drawUnsaid(chapters.map(nameAt).filter(isCut).join('\n'))}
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

  const label = nameOf(block.caption ? plainText(block.caption) : '') || jinshuText('@jinshu.view.video.label');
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
            <button aria-label={mediaBlockName(block)} onClick={event => ctx.onPressMedia?.(block.id, { play: false, shiftKey: event.shiftKey })} className={r.press.cover} />
            <button
              aria-label={nameWith('@jinshu.view.audio.play', { title: label })}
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
        <ChapterRow blockId={block.id} chapters={block.chapters} maxPlayedMs={tracking.maxPlayedMs} policy={policy} isSmall={ctx.small?.has(block.id) === true} video={player} />
      )}
      {policy?.seek === 'played-only' && <text className={r.video.seekNote}>{jinshuText('@jinshu.view.video.playedOnly')}</text>}
      {block.caption && block.caption.length > 0 && (
        drawRuns({ runs: runsIn(ctx, block.id, block.caption), className: r.media.caption, opts: { blockId: block.id, onLinkClick: ctx.onLinkClick, onInPageLink: ctx.onInPageLink, customInlines: ctx.customInlines, unreadable: ctx.unreadable } })
      )}
    </view>
  );
}

/** A media block's name for assistive tech: its kind, then what it shows. */
export function mediaBlockName(block: ImageBlock | VideoBlock | AudioBlock | FileBlock): string {
  const caption = 'caption' in block && block.caption ? plainText(block.caption) : '';
  const name = nameOf(block.type === 'image' ? block.alt?.trim() || caption : block.type === 'video' ? caption : block.type === 'audio' ? block.title ?? '' : block.name);
  return name ? nameWith('@jinshu.editor.media.name', { kind: block.type, name }) : jinshuText('@jinshu.blockType', { type: block.type });
}

const PLAY_PATH = [{ d: 'M8.25 6.6v10.8a.75.75 0 0 0 1.14.64l8.6-5.4a.75.75 0 0 0 0-1.28l-8.6-5.4a.75.75 0 0 0-1.14.64z', fill: 'currentColor' }] as const;
const PAUSE_PATH = [{ d: 'M8 6.5h2v11H8zM14 6.5h2v11h-2z', fill: 'currentColor' }] as const;

/** A real audio player: the source plays through a `<video>` with no picture; controls are an audio card. */
function JinshuAudioBlockView({ block, ctx }: { block: AudioBlock; ctx: BlockRenderContext }) {
  const player = useVideo();
  const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
  const tracking = usePlaybackTracking(block.id, block.src, ctx, player, ctx.mediaPolicy, block.durationMs);
  const durSec = player.duration ?? (block.durationMs ? block.durationMs / 1000 : 0);
  const title = block.title?.trim() || jinshuText('@jinshu.view.audio.label');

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
      <video player={player} src={resolved} aria-label={nameOf(title)} className={r.audio.player} {...tracking.handlers} />
      <view className={r.audio.row}>
        <button
          aria-label={nameWith(playing ? '@jinshu.view.audio.pause' : '@jinshu.view.audio.play', { title })}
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
            <text className={r.audio.title}>{lineOf(title)}</text>
            <view className={r.audio.meta}>
              {rates.length > 1 && (
                <button
                  aria-label={`${jinshuText('@jinshu.view.audio.rate')} ${currentRate}×`}
                  onClick={() => void player.setPlaybackRate(nextRate)}
                  className={r.audio.rateButton}
                >
                  <text className={r.audio.rateText}>{`${currentRate}×`}</text>
                </button>
              )}
              <text role={player.error || player.buffering ? 'status' : undefined} className={player.error ? r.audio.error : r.audio.time}>
                {player.error ? jinshuText('@jinshu.view.media.cannotPlay') : player.buffering ? jinshuText('@jinshu.view.media.buffering') : `${formatTimeMs(player.currentTime * 1000)} / ${formatTimeMs(durSec * 1000)}`}
              </text>
            </view>
          </view>
          <slider
            aria-label={nameWith('@jinshu.view.audio.progress', { title })}
            aria-valuetext={formatTimeMs(player.currentTime * 1000)}
            min={0}
            max={Math.max(1, durSec)}
            step={0.5}
            value={player.currentTime}
            disabled={!player.canSeek || durSec <= 0 || ctx.mediaPolicy?.seek === 'none'}
            onChangeEnd={v => void player.seek(v)}
            className={r.audio.slider}
          />
        </view>
      </view>
      {player.error?.recoverable && (
        <view className={r.audio.errorRow}>
          <Button label={jinshuText('@jinshu.view.retry')} size="sm" variant="tonal" onClick={() => void player.retry()} />
        </view>
      )}
      {block.chapters && block.chapters.length > 0 && (
        <ChapterRow blockId={block.id} chapters={block.chapters} maxPlayedMs={tracking.maxPlayedMs} policy={ctx.mediaPolicy} isSmall={ctx.small?.has(block.id) === true} video={player} />
      )}
      {block.transcript && block.transcript.length > 0 && (
        <Details label={jinshuText('@jinshu.view.audio.transcript')} onOpenChange={ctx.presses && (isOpen => press(ctx.presses!, block.id, isOpen))}>
          <view className={r.audio.transcript}>{renderBlocks(block.transcript, ctx)}</view>
        </Details>
      )}
      {ctx.onPressMedia && <button aria-label={mediaBlockName(block)} onClick={event => ctx.onPressMedia?.(block.id, { play: false, shiftKey: event.shiftKey })} className={r.press.cover} />}
    </view>
  );
}

function JinshuDetailsView({ block, ctx }: { block: DetailsBlock; ctx: BlockRenderContext }) {
  const fold = useRef<{ target: string | null; open: boolean }>({ target: null, open: block.defaultOpen === true });
  const presses = useLocal(0);
  void presses.value;
  // Going to a block inside opens it once; from then on it is the reader's to close.
  const target = ctx.targetBlockId ?? null;
  if (target !== fold.current.target && containsBlockId(block.blocks, target)) fold.current = { target, open: true };
  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)}>
      <Details label={lineOf(plainText(block.summary)) || jinshuText('@jinshu.view.details')} open={fold.current.open} onOpenChange={next => {
        fold.current.open = next;
        presses.set(presses.value + 1);
        if (ctx.presses) press(ctx.presses, block.id, next);
      }}>
        <view className={r.details.body}>{renderBlocks(block.blocks, ctx)}</view>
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

  const act = (action: JinshuFileAction) => {
    const resolved = safeResolveSrc(block.src, ctx.resolveSrc);
    if (!resolved) return;
    ctx.onFileClick?.(resolved, { blockId: block.id, action });
  };

  return (
    <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)} className={r.file.card}>
      <view className={r.file.main}>
        <text className={r.file.badge}>{fileExtLabel(block)}</text>
        <view className={r.file.info}>
          <text className={r.file.name}>{lineOf(block.name)}</text>
          {metaParts.length > 0 && <text className={r.file.meta}>{lineOf(metaParts.join(' · '))}</text>}
        </view>
      </view>
      {(effectiveDisplay === 'inline' || ctx.onFileClick) && <view className={r.file.actions}>
        {effectiveDisplay === 'inline' && <Badge label={jinshuText('@jinshu.view.file.inline')} tone="info" size="sm" className={r.file.inline} />}
        {ctx.onFileClick && <Button label={jinshuText('@jinshu.view.file.open')} size="sm" variant="tonal" onClick={() => act('open')} />}
        {ctx.onFileClick && <Button label={jinshuText('@jinshu.view.file.download')} size="sm" variant="ghost" onClick={() => act('download')} />}
      </view>}
      {ctx.onPressMedia && <button aria-label={mediaBlockName(block)} onClick={event => ctx.onPressMedia?.(block.id, { play: false, shiftKey: event.shiftKey })} className={r.press.cover} />}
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
            {renderBlocks(col.blocks, ctx)}
          </view>
        );
      })}
    </view>
  );
}

/** Runs too long for one `<text>`, in as many as they take, the next beginning where one ends. */
export function LongText({ id, testId, pieces, className, opts, level }: {
  readonly id?: string;
  readonly testId?: string;
  readonly pieces: ReturnType<typeof runPieces>;
  readonly className: string;
  readonly opts: InlineRunsOptions;
  /** Set for a heading. */
  readonly level?: number;
}) {
  return (
    <view id={id} data-testid={testId} role={level === undefined ? undefined : 'heading'} aria-level={level}>
      {pieces.map((runs, index) => <text key={index} className={className}>{renderInlineRuns(runs, opts)}</text>)}
    </view>
  );
}

/** Runs as one `<text>`, or as many as they take. */
export function drawRuns({ runs, opts, className, align, empty }: {
  readonly runs: readonly Inline[];
  readonly opts: InlineRunsOptions;
  readonly className: string;
  readonly align?: TableAlign;
  /** Shown when there are none. */
  readonly empty?: string;
}): JSX.Element {
  const pieces = runPieces(runs);
  if (pieces.length > 1) return <LongText pieces={pieces} opts={opts} className={className} />;
  return <text className={className} style={align ? { textAlign: align } : undefined}>{runs.length > 0 ? renderInlineRuns(runs, opts) : empty}</text>;
}

/** The runs of part `id`: as they read alone where the page has no room for their marks. */
export const runsIn = (ctx: Pick<BlockRenderContext, 'small'>, id: string, runs: readonly Inline[]): readonly Inline[] => (ctx.small?.has(id) ? plainRuns(runs) : runs);

/** A paragraph or heading alone, without the spacing and marks `renderBlock` puts around it. */
export function renderTextLine(line: ParagraphBlock | HeadingBlock, ctx: BlockRenderContext): JSX.Element {
  const block = ctx.small?.has(line.id) ? { ...line, runs: plainRuns(line.runs) } : line;
  const opts = { blockId: block.id, onLinkClick: ctx.onLinkClick, onInPageLink: ctx.onInPageLink, customInlines: ctx.customInlines, unreadable: ctx.unreadable };
  const id = blockDomId(block.id, ctx);
  const testId = blockTestId(block.id, ctx);
  const level = block.type === 'heading' ? block.level : undefined;
  // A heading has no look for bold or sub/superscript, which it may hold.
  const lineRuns = level === undefined ? block.runs : headingInlines(block.runs);
  const pieces = runPieces(lineRuns);
  if (pieces.length > 1) {
    return <LongText id={id} testId={testId} pieces={pieces} level={level} opts={opts} className={level === undefined ? r.paragraph.base : cx(r.heading.base, ctx.isRead && r.heading.read, isTightTitle(plainText(block.runs)) && r.heading.tight, r.heading.level[level as HeadingLevel])} />;
  }
  if (level === undefined) {
    return <text id={id} data-testid={testId} className={r.paragraph.base}>{block.runs.length > 0 ? renderInlineRuns(block.runs, opts) : '\u200B'}</text>;
  }
  return <text id={id} data-testid={testId} role="heading" aria-level={level} className={cx(r.heading.base, ctx.isRead && r.heading.read, isTightTitle(plainText(block.runs)) && r.heading.tight, r.heading.level[level as HeadingLevel])}>{renderInlineRuns(lineRuns, opts)}</text>;
}

/** A task's box; without `onToggle` it only shows its state. */
export function drawTaskBox({ isDone, label, onToggle }: { readonly isDone: boolean; readonly label: string; readonly onToggle: ((next: boolean) => void) | undefined }): JSX.Element {
  return (
    <checkbox value={isDone} aria-label={label} disabled={!onToggle} onChange={next => onToggle?.(next)} className={r.list.checkbox}>
      <view aria-hidden className={cx(r.list.box, isDone ? r.list.boxDone : r.list.boxOpen)}>
        {isDone && <vector paths={TICK_PATH} viewBox={[0, 0, 16, 16]} className={r.list.tick} />}
      </view>
    </checkbox>
  );
}

/** `marker` is null for a task, which has its box. */
function drawItem(listId: string, item: ListItem, marker: string | null, ctx: BlockRenderContext): JSX.Element {
  const isDone = item.checked === true;
  const opts = { blockId: item.id, onLinkClick: ctx.onLinkClick, onInPageLink: ctx.onInPageLink, customInlines: ctx.customInlines, unreadable: ctx.unreadable };
  return (
    <view key={item.id} id={blockDomId(item.id, ctx)} role="listitem" className={r.list.item}>
      {marker === null ? (
        drawTaskBox({ isDone, label: nameOf(plainText(item.runs)) || jinshuText('@jinshu.view.task'), onToggle: ctx.onToggleTask && (next => ctx.onToggleTask!(listId, item.id, next)) })
      ) : (
        <text aria-hidden={marker === '•'} className={r.list.marker}>{marker}</text>
      )}
      <view className={r.list.body}>
        {item.runs.length > 0 && drawRuns({ runs: runsIn(ctx, item.id, item.runs), opts, className: cx(r.paragraph.base, isDone && r.list.done) })}
        {item.blocks && renderBlocks(item.blocks, ctx)}
      </view>
    </view>
  );
}

function drawTableRow(table: TableBlock, row: TableRow, isHeader: boolean, span: ColumnSpan, ctx: BlockRenderContext): JSX.Element {
  const opts = { blockId: table.id, onLinkClick: ctx.onLinkClick, onInPageLink: ctx.onInPageLink, customInlines: ctx.customInlines, unreadable: ctx.unreadable };
  // One that scrolls in its own height has one form for all its rows.
  const isSmall = ctx.small?.has(row.id) || ctx.small?.has(table.id);
  const found = ctx.foundCell === undefined ? -1 : row.cells.findIndex((_, column) => cellElement([row.id, column]) === ctx.foundCell);
  return (
    <view key={row.id} id={blockDomId(row.id, ctx)} role="row" className={isHeader ? cx(r.table.headerRow, ctx.mode === 'view' && r.table.headerPinned) : r.table.row}>
      {drawColumns(table, row.cells.length, span, column => (
        <view key={column} id={column === found ? blockDomId(ctx.foundCell!, ctx) : undefined} role={isHeader ? 'columnheader' : 'gridcell'} style={tableColumnFlex(table, column)} className={r.table.cell.box}>
          {drawRuns({ runs: isSmall ? plainRuns(row.cells[column].runs) : row.cells[column].runs, opts, align: table.align?.[column], className: isHeader ? r.table.cell.header : r.table.cell.text })}
        </view>
      ), found)}
    </view>
  );
}

/** A callout with a title of its own has its tone spoken: the tint alone says nothing. */
export const calloutName = ({ title, tone }: CalloutBlock) => (title && title.length > 0 ? { role: 'group' as const, 'aria-label': jinshuText('@jinshu.calloutTone', { tone }) } : undefined);

const contexts = new WeakMap<object, WeakMap<SmallParts, object>>();
/** `ctx` with these parts small; the same one each time, so a row that did not change is kept. */
export function withSmall<C extends { readonly small?: SmallParts }>(ctx: C, small: SmallParts | undefined): C {
  if (small === undefined || small === ctx.small) return ctx;
  let made = contexts.get(ctx);
  if (!made) contexts.set(ctx, (made = new WeakMap()));
  let own = made.get(small) as C | undefined;
  if (!own) made.set(small, (own = { ...ctx, small }));
  return own;
}

/** The blocks inside another, of any number. */
function renderBlocks(blocks: readonly JinshuBlock[], ctx: BlockRenderContext): Child {
  const draw = (block: JinshuBlock, index: number, own = ctx) => renderBlock(block, index > 0 ? blocks[index - 1].type : null, own);
  if (!isMany(blocks, ctx.screen, ctx.isWhole)) return blocks.map((block, index) => draw(block, index));
  return drawRows({ aim: ctx.aim, isLong: true, items: blocks, sizes: sizesOf(blocks, ctx.screen, shapeOf, ctx.small), load: ctx.load, keyOf: block => block.id, renderRow: (block, index) => <view key={block.id}>{draw(block, index)}</view> });
}

/** A custom block. Its renderer runs in a component of its own, so that it can hold state. */
function JinshuAppBlock({ block, ctx, render }: { readonly block: CustomBlock; readonly ctx: BlockRenderContext; readonly render: CustomBlockRenderer }) {
  try {
    return (
      <view id={blockDomId(block.id, ctx)} data-testid={blockTestId(block.id, ctx)}>
        {render({
          block,
          emit: (type, data) => ctx.onEmitBlockEvent?.(block.id, type, data),
          ...(ctx.mode === 'edit' ? { mode: 'edit', updateAttributes: attributes => ctx.onUpdateCustomAttributes?.(block.id, attributes) } : { mode: 'view' }),
        })}
      </view>
    );
  } catch {
    return (
      <view id={blockDomId(block.id, ctx)} className={r.customBlock.base}>
        <text className={r.customBlock.failed}>{jinshuText('@jinshu.view.customBlockFailed', { type: block.type })}</text>
        {drawText(block.fallback ?? '', r.customBlock.fallback)}
      </view>
    );
  }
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
    customInlines: ctx.customInlines, unreadable: ctx.unreadable,
  };

  let inner: Child;

  switch (block.type) {
    case 'paragraph':
    case 'heading':
      inner = renderTextLine(block, ctx);
      break;

    case 'quote': {
      const q = block as QuoteBlock;
      inner = (
        <view id={blockDomId(q.id, ctx)} data-testid={blockTestId(q.id, ctx)} className={r.quote.base}>
          {renderBlocks(q.blocks, ctx)}
        </view>
      );
      break;
    }

    case 'callout': {
      const c = block as CalloutBlock;
      inner = (
        <view id={blockDomId(c.id, ctx)} data-testid={blockTestId(c.id, ctx)} {...calloutName(c)} className={cx(r.callout.base, r.callout.tone[c.tone])}>
          {/* Without a title the tone names itself, so a tint is never the only sign of what it is. */}
          {drawRuns({ runs: runsIn(ctx, c.id, c.title ?? []), opts: inlineOpts, className: r.callout.title[c.tone], empty: jinshuText('@jinshu.calloutTone', { tone: c.tone }) })}
          <view className={r.callout.body}>
            {renderBlocks(c.blocks, ctx)}
          </view>
        </view>
      );
      break;
    }

    case 'details':
      inner = <JinshuDetailsView block={block as DetailsBlock} ctx={ctx} />;
      break;

    case 'list': {
      const isLong = isMany(block.items, ctx.screen, ctx.isWhole);
      inner = drawRows({
        isLong,
        id: blockDomId(block.id, ctx),
        testId: blockTestId(block.id, ctx),
        role: 'list',
        className: r.list.base,
        aim: ctx.aim,
        items: block.items,
        sizes: isLong ? sizesOf(block.items, ctx.screen, shapeOf, ctx.small) : undefined,
        load: ctx.load,
        keyOf: item => item.id,
        renderRow: (item, index) => drawItem(block.id, item, block.style === 'task' ? null : block.style === 'ordered' ? `${(block.start ?? 1) + index}.` : '•', ctx),
      });
      break;
    }

    case 'code':
      inner = <JinshuCodeBlockView block={block} ctx={ctx} />;
      break;

    case 'math': {
      const m = block as MathBlock;
      const words = spokenMath(m.latex);
      const isWritten = ctx.small?.has(m.id) || mathWeight(m.latex).isWritten;
      inner = (
        <view id={blockDomId(m.id, ctx)} data-testid={blockTestId(m.id, ctx)} role={words && !isCut(words) ? 'img' : undefined} aria-label={nameOf(words) || undefined} className={r.math.root}>
          <scroll className={r.math.scroll}>
            <view aria-hidden={!!words} className={r.math.inner}>
              <MathFormulaView latex={m.latex} isWritten={isWritten} />
              {ctx.isSelectable && drawText(m.latex, r.math.source, true)}
            </view>
          </scroll>
          {drawUnsaid(words)}
        </view>
      );
      break;
    }

    case 'table': {
      const t = block as TableBlock;
      inner = (
        <TableFrame
          table={t}
          id={blockDomId(t.id, ctx)}
          testId={blockTestId(t.id, ctx)}
          ctx={ctx}
          role="grid"
          renderRow={(row, rIdx, span) => drawTableRow(t, row, rIdx === 0 && t.headerRow === true, span, ctx)}
        />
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
      const ext = block as CustomBlock;
      const render = ctx.unreadable?.includes(ext.id) ? undefined : customBlockOf(ctx.customBlocks, ext.type)?.renderBlock;
      if (render) {
        inner = <JinshuAppBlock key={ext.type} block={ext} ctx={ctx} render={render} />;
      } else {
        inner = (
          <view id={blockDomId(ext.id, ctx)} data-testid={blockTestId(ext.id, ctx)} className={r.customBlock.base}>
            <text className={r.customBlock.type}>{ext.type}</text>
            {drawText(ext.fallback ?? '', r.customBlock.fallback)}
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
 * `ctx` must hold no per-render objects: the highlight arrives as a plain prop.
 */
export function BlockBody({
  block,
  prevType = null,
  ctx,
  isHighlighted = false,
  isAgentChanged = false,
  foundCell,
}: {
  readonly block: JinshuBlock;
  readonly prevType?: string | null;
  readonly ctx: BlockRenderContext;
  readonly isHighlighted?: boolean;
  readonly isAgentChanged?: boolean;
  readonly foundCell?: string;
}) {
  const own: BlockRenderContext = {
    ...ctx,
    ...(isHighlighted ? { highlightedBlockIds: new Set([block.id]) } : {}),
    ...(isAgentChanged ? { agentChangedBlockIds: new Set([block.id]) } : {}),
    ...(foundCell ? { foundCell } : {}),
  };
  return <>{renderBlock(block, prevType, own)}</>;
}
