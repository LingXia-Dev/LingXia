import { cx, useId, useLocal, type Child, type Local, type JSX } from '@lingxia/view';
import type { IconRef } from '../Icon/Icon';
import { useDensity, type Density } from '../density';
import { Glyph } from '../internal/Glyph';
import { treeListRecipe as r } from './TreeList.recipe';
import { commitChoice } from '../internal/commitChoice';
import { dataOf } from '../internal/data';

export interface TreeNode {
  /** Identifies the node: what `value` and `onChange` carry, and `<testid>-<id>` on its row. Unique in the tree. */
  id: string;
  label: string;
  /** An icon before the label, by name or as a definition. */
  icon?: IconRef;
  /** Before the label, in place of `icon`: an Avatar, a StatusDot, a color swatch. Not read, and not pressable on its own; the label names the row. */
  startContent?: Child;
  /** A second line under the label: a path, a summary. Read as the row's description. */
  description?: string;
  /** Quiet text at the end of the row: a count, a size. Read after the label. */
  endText?: string;
  /** At the very end of the row, after `endText`: a Badge, or an IconButton with its own action and name. */
  endContent?: Child;
  /** The nodes inside; a node with children is a branch that opens and closes. */
  children?: readonly TreeNode[];
  /** @default false */
  disabled?: boolean;
}

export type TreeListBinding =
  | {
      /** A View-local cell the control reads and writes. */
      bind: Local<string> | Local<string | null>;
      value?: never;
      onChange?: (id: string) => void;
    }
  | {
      bind?: never;
      /** The selected node's id, or null. */
      value: string | null;
      /** Runs with the id of the row that was pressed; a branch is selected and toggled by the same press. */
      onChange: (id: string) => void;
    };

export type TreeListProps = TreeListBinding & {
  /** Names the tree for assistive tech: "Folders". */
  label: string;
  items: readonly TreeNode[];
  /** The ids of the open branches, to hold them outside; pass `onOpenBranchesChange` with it. */
  openBranches?: readonly string[];
  /** Runs with the open branches' ids after a press opens or closes one. */
  onOpenBranchesChange?: (ids: readonly string[]) => void;
  /** The branches open at first, when `openBranches` is not given. @default [] */
  defaultOpenBranches?: readonly string[];
  /** Hairlines down from each open branch's chevron beside its children, so deep levels read at a glance. @default false */
  hasLineGuides?: boolean;
  /** `compact` rows are 28 pt tall, for a long tree on a desk with a pointer. @default the screen's density, 'comfortable' unless a DensityProvider says otherwise */
  density?: Density;
  className?: string;
  'data-testid'?: string;
};

type Level = 1 | 2 | 3 | 4 | 5 | 6;
type Guide = 1 | 2 | 3 | 4 | 5;

/** Things inside things: folders, an outline, a file tree. Branches open in place. */
export function TreeList({
  label, items, bind, value: own, onChange: ownChange, openBranches, onOpenBranchesChange, defaultOpenBranches = [], hasLineGuides = false, density: ownDensity, className, 'data-testid': testId, ...attributes
}: TreeListProps) {
  const density = ownDensity ?? useDensity();
  const value = bind ? bind.value : own;
  const onChange = (next: string) => commitChoice(bind, next, ownChange);
  const id = useId();
  const local = useLocal<readonly string[]>(defaultOpenBranches);
  const shown = openBranches ?? local.value;
  const toggle = (id: string) => {
    const next = shown.includes(id) ? shown.filter(each => each !== id) : [...shown, id];
    if (openBranches === undefined) local.set(next);
    onOpenBranchesChange?.(next);
  };
  // `lastAt[n]` says whether the row's ancestor at depth n + 1 (or the row itself) is the last of its siblings.
  const rows = (list: readonly TreeNode[], depth: number, lastAt: readonly boolean[]): JSX.Element[] => list.flatMap((node, index) => {
    const isBranch = node.children !== undefined;
    const open = isBranch && shown.includes(node.id);
    const selected = node.id === value;
    const isLast = [...lastAt, index === list.length - 1];
    const hasEnd = node.endContent !== undefined;
    // The label is the row's name; its description and count follow it as the description.
    const descriptionId = node.description === undefined ? undefined : `${id}-${node.id}-description`;
    const endId = node.endText === undefined ? undefined : `${id}-${node.id}-end`;
    const describedBy = [descriptionId, endId].filter(Boolean).join(' ') || undefined;
    // A guide runs down a parent's chevron column while that parent has more below it in this branch.
    const guides = hasLineGuides && depth > 1 && Array.from({ length: depth - 1 }, (_, level) => {
      const isOwn = level === depth - 2;
      if (!isOwn && isLast[level + 1]) return null;
      return <view key={`guide-${level}`} aria-hidden className={cx(r.guide.base, r.guide.level[(Math.min(level, 4) + 1) as Guide], isOwn && isLast[depth - 1] ? r.guide.last : r.guide.through)} />;
    });
    const button = (
      <button
        key={node.id}
        role="treeitem"
        aria-level={depth}
        aria-expanded={isBranch ? open : undefined}
        aria-selected={selected}
        aria-label={describedBy === undefined && node.startContent === undefined ? undefined : node.label}
        aria-describedby={describedBy}
        disabled={node.disabled}
        onClick={() => { if (isBranch) toggle(node.id); onChange(node.id); }}
        data-testid={testId && `${testId}-${node.id}`}
        className={cx(
          r.row.base,
          r.row.density[density],
          r.row.level[Math.min(depth, 6) as Level],
          hasEnd ? r.row.inItem : selected ? r.row.selected : r.row.idle,
          node.description !== undefined && r.row.described[density],
          hasLineGuides && r.row.guided,
        )}
      >
        {guides}
        {isBranch ? <Glyph name="chevron-down" className={cx(r.chevron.base, !open && r.chevron.closed)} /> : <view className={r.spacer.base} />}
        {node.startContent !== undefined
          ? <view aria-hidden className={r.startContent.base}>{node.startContent}</view>
          : node.icon !== undefined && <Glyph name={node.icon} className={r.icon.base} />}
        {node.description === undefined
          ? <text className={cx(r.label.base, selected && r.label.selected)}>{node.label}</text>
          : (
            <view className={r.words.base}>
              <text className={cx(r.label.stacked, selected && r.label.selected)}>{node.label}</text>
              <text id={descriptionId} className={r.description.base}>{node.description}</text>
            </view>
          )}
        {node.endText !== undefined && <text id={endId} className={r.end.base}>{node.endText}</text>}
      </button>
    );
    // The row's own content cannot sit inside its button, so the two share a row that carries the fill.
    const row = hasEnd
      ? (
        <view key={node.id} className={cx(r.item.base, selected ? r.item.selected : r.item.idle)}>
          {button}
          <view className={r.endContent.base}>{node.endContent}</view>
        </view>
      )
      : button;
    return open ? [row, ...rows(node.children ?? [], depth + 1, isLast)] : [row];
  });
  return (
    <view role="tree" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, r.root.density[density], className)}>
      {rows(items, 1, [])}
    </view>
  );
}
