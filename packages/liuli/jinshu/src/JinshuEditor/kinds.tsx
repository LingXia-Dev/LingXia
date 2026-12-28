/** The kinds of block the menus offer: how each is named, marked, searched for, made and turned into. */
import { Icon, type IconRef } from '@liulidesign/core/Icon';
import { customIcon, customInsertOf } from '../internal/customBlocks';
import type { CustomBlocks } from '../renderers';
import { callout, codeBlock, columns, details, divider, heading, list, listItem, mathBlock, newBlockId, paragraph, quote, table } from '../schema/helpers';
import type { NoteWord, WordedOp as AnyJinshuOp } from '../schema/noteWords';
import type { BlockInput, HeadingLevel, JinshuBlock } from '../schema/types';
import type { JinshuMediaKind } from '../source/types';
import { lineOf } from '../internal/longText';
import { jinshuText } from '../i18n/text';

/** How a block type is marked in the menus: an icon, or text where the text is the point (H1, 1., T). */
export type TypeMark = { readonly icon: IconRef; readonly badge?: never } | { readonly badge: string; readonly icon?: never };


export type SlashItem = TypeMark & {
  readonly id: string;
  readonly keywords: string;
  /** Inserted through the app's `media.pick`; offered only when the source has one. */
  readonly media?: JinshuMediaKind;
};

// Each kind by its names in both languages, a Chinese one also by its pinyin and initials.
export const SLASH_ITEMS: readonly SlashItem[] = [
  { id: 'paragraph', keywords: 'p paragraph text 段落 正文 duanluo dl zhengwen zw', badge: 'T' },
  { id: 'h1', keywords: 'h1 heading title 标题 一级 biaoti bt yiji', badge: 'H1' },
  { id: 'h2', keywords: 'h2 heading title 标题 二级 biaoti bt erji', badge: 'H2' },
  { id: 'h3', keywords: 'h3 heading title 标题 三级 biaoti bt sanji', badge: 'H3' },
  { id: 'bullet', keywords: 'ul bullet unordered list 列表 无序 项目符号 liebiao lb wuxu wx xiangmu', icon: 'list' },
  { id: 'ordered', keywords: 'ol ordered numbered list 列表 有序 编号 liebiao lb youxu yx bianhao bh', badge: '1.' },
  { id: 'task', keywords: 'todo task check checklist 任务 待办 清单 renwu rw daiban db qingdan qd', icon: 'checklist' },
  { id: 'quote', keywords: 'quote blockquote 引用 yinyong yy', badge: '“' },
  { id: 'callout', keywords: 'callout tip info note 提示 高亮 标注 tishi ts gaoliang gl biaozhu bz', icon: 'info' },
  { id: 'details', keywords: 'details fold toggle collapse 折叠 zhedie zd', icon: 'chevron-end' },
  { id: 'image', keywords: 'image img picture photo 图片 照片 tupian tp zhaopian zp', icon: 'image', media: 'image' },
  { id: 'video', keywords: 'video movie 视频 shipin sp', icon: 'video', media: 'video' },
  { id: 'audio', keywords: 'audio sound voice 音频 语音 yinpin yp yuyin', icon: 'volume', media: 'audio' },
  { id: 'file', keywords: 'file attachment pdf 附件 文件 fujian fj wenjian wj', icon: 'file', media: 'file' },
  { id: 'table', keywords: 'table grid 表格 biaoge bg', icon: 'table' },
  { id: 'code', keywords: 'code ts js 代码 daima dm', icon: 'code' },
  { id: 'math', keywords: 'math latex formula equation 公式 数学 gongshi gs shuxue sx', icon: 'formula' },
  { id: 'columns', keywords: 'columns grid 双栏 分栏 shuanglan sl fenlan fl', icon: 'columns' },
  { id: 'divider', keywords: 'hr divider line 分割线 分隔线 fengexian fgx', badge: '—' },
];

/** A kind with its name, worded in render for the keys that search it. */
export interface SlashChoice {
  readonly item: SlashItem;
  readonly label: string;
}

/** The app's own blocks it offers to insert; `was` where nothing about them changed. */
export function customChoices(blocks: CustomBlocks | undefined, was: readonly SlashChoice[]): readonly SlashChoice[] {
  const choices = Object.keys(blocks ?? {}).flatMap((type): SlashChoice[] => {
    const insert = customInsertOf(blocks, type);
    if (!insert) return [];
    const label = lineOf(insert.label || type);
    return [{ label, item: { id: type, icon: customIcon(type, insert.icon), keywords: [type, ...(insert.keywords ?? [])].join(' ').toLowerCase() } }];
  });
  const isKept = choices.length === was.length && choices.every(({ item, label }, i) => was[i].label === label && was[i].item.id === item.id && was[i].item.icon === item.icon && was[i].item.keywords === item.keywords);
  return isKept ? was : choices;
}

/** A new block of the app's own. The source gives it the version and fallback its `defineBlock` says. */
export function customBlockMade(blocks: CustomBlocks | undefined, type: string): JinshuBlock | null {
  const insert = customInsertOf(blocks, type);
  return insert ? ({ id: newBlockId(), type, attributes: insert.attributes ?? {} } as unknown as JinshuBlock) : null;
}

/** `sent`, the ops `given` came to, with what this page cannot know of the app's own new blocks left for the source. */
export function withoutGuesses<T>(given: unknown, sent: T): T {
  if (given === sent || typeof given !== 'object' || given === null || typeof sent !== 'object' || sent === null) return sent;
  if (Array.isArray(sent)) return (Array.isArray(given) && given.length === sent.length ? sent.map((value, i) => withoutGuesses(given[i], value)) : sent) as T;
  const [from, to] = [given, sent] as Record<string, unknown>[];
  const isOwn = typeof from.type === 'string' && from.type.startsWith('x-') && from.version === undefined;
  return Object.fromEntries(Object.entries(to).filter(([key]) => !isOwn || (key !== 'version' && key !== 'fallback')).map(([key, value]) => [key, withoutGuesses(from[key], value)])) as T;
}

/** Every type a text block can turn into, in one place for the format bar and the block handle. */
export const TURN_INTO: readonly (TypeMark & { readonly id: string })[] = [
  { id: 'paragraph', badge: 'T' },
  { id: 'h1', badge: 'H1' },
  { id: 'h2', badge: 'H2' },
  { id: 'h3', badge: 'H3' },
  { id: 'h4', badge: 'H4' },
  { id: 'bullet', icon: 'list' },
  { id: 'ordered', badge: '1.' },
  { id: 'task', icon: 'checklist' },
  { id: 'quote', badge: '“' },
  { id: 'callout', icon: 'info' },
  { id: 'code', icon: 'code' },
];

/** A block type's name, as the slash menu, insert panel and turn-into menu show it. During render only. */
export function blockTypeLabel(id: string): string {
  if (/^h\d$/.test(id)) return jinshuText('@jinshu.blockType', { type: 'heading', level: Number(id.slice(1)) });
  return jinshuText('@jinshu.blockType', { type: id });
}

/** A history note the reader words in their own language. */
export function note(key: NoteWord['key'], args?: NoteWord['args']): NoteWord {
  return args ? { key, args } : { key };
}

/** The kind a block reads as in a note: its type, its list style, or a heading with its level. */
export function kindOf(block: BlockInput | JinshuBlock): NoteWord['args'] {
  if (block.type === 'heading') return { kind: 'heading', level: block.level };
  if (block.type === 'list') return { kind: block.style };
  return { kind: block.type.startsWith('x-') ? 'custom' : block.type };
}

export function turnIntoOp(block: JinshuBlock, kind: string): AnyJinshuOp | null {
  switch (kind) {
    case 'paragraph': return { op: 'set-type', id: block.id, type: 'paragraph', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'h1': case 'h2': case 'h3': case 'h4': {
      const level = Number(kind.slice(1)) as HeadingLevel;
      return { op: 'set-type', id: block.id, type: 'heading', level, noteWord: note('@jinshu.note.turnInto', { kind: 'heading', level }) };
    }
    case 'bullet': case 'ordered': case 'task':
      if (block.type === 'list') return { op: 'update', id: block.id, attributes: { style: kind }, noteWord: note('@jinshu.note.listStyle') };
      return { op: 'set-type', id: block.id, type: 'list', style: kind, noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'quote': return { op: 'set-type', id: block.id, type: 'quote', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'callout': return { op: 'set-type', id: block.id, type: 'callout', tone: 'info', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'code': return { op: 'set-type', id: block.id, type: 'code', language: 'text', noteWord: note('@jinshu.note.turnInto', { kind }) };
    default: return null;
  }
}

export function currentTurnInto(block: JinshuBlock | null): string | null {
  if (!block) return null;
  if (block.type === 'heading') return `h${block.level}`;
  if (block.type === 'list') return block.style;
  if (block.type === 'paragraph' || block.type === 'quote' || block.type === 'callout' || block.type === 'code') return block.type;
  return null;
}

/** The block type a menu kind makes: `h2` is a heading, `task` a list. */
export function blockOfKind(kind: string): string {
  if (/^h\d$/.test(kind)) return 'heading';
  return kind === 'bullet' || kind === 'ordered' || kind === 'task' ? 'list' : kind;
}

/** A new block of a menu kind, empty. */
export function emptyBlock(kind: string, size = { rows: 2, columns: 3 }): JinshuBlock {
  switch (kind) {
    case 'h1': case 'h2': case 'h3': case 'h4': return heading(Number(kind[1]) as HeadingLevel, '');
    case 'bullet': case 'ordered': return list(kind, [listItem('')]);
    case 'task': return list('task', [listItem('', { checked: false })]);
    case 'quote': return quote([paragraph('')]);
    case 'callout': return callout('info', [paragraph('')]);
    case 'details': return details('', [paragraph('')], { defaultOpen: true });
    case 'columns': return columns([[paragraph('')], [paragraph('')]]);
    case 'code': return codeBlock('', { language: 'text' });
    case 'math': return mathBlock('');
    case 'table': return table(Array.from({ length: size.columns }, () => ''), Array.from({ length: size.rows }, () => Array.from({ length: size.columns }, () => '')));
    case 'divider': return divider();
    default: return paragraph('');
  }
}

/** A block type's icon, or its text badge; system fonts lack most box-drawing symbols, so symbols are icons. */
export function TypeMarkView({ mark, look }: { readonly mark: TypeMark; readonly look: { readonly badge: string; readonly iconBox: string; readonly icon: string } }) {
  return mark.icon ? (
    <view aria-hidden className={look.iconBox}>
      {typeof mark.icon === 'string' ? <Icon name={mark.icon} size="sm" className={look.icon} /> : <Icon icon={mark.icon} size="sm" className={look.icon} />}
    </view>
  ) : (
    <text aria-hidden className={look.badge}>{mark.badge}</text>
  );
}
