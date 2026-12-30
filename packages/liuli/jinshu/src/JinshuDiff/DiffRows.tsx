import { cx, useEnv, useId, useLocal, useRef } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { diffDocuments, textWords, type JinshuDiffMode, type DocumentDiff, type TextChange } from '../schema/diff';
import { firstText } from './firstText';
import type { JinshuBlock, JinshuDocument } from '../schema/types';
import { BlockBody, JinshuSkeleton } from '../internal/Blocks';
import { CHANGE_FRAME, ROOM, screenOf, shape, shapeOf, type Screen, type Shape } from '../internal/cost';
import { scaleOf, startLoad, useLoad } from '../internal/load';
import { planRows, type Plan } from '../internal/plan';
import { usePresses } from '../internal/presses';
import { Rows, type RowAim } from '../internal/Rows';
import { jinshuText } from '../i18n/text';
import { changePage, DiffChange, shapeOfChange, TextChangeCard, kindName, wordNodes, type ChangeEntry } from './DiffEntry';
import { jinshuDiffRecipe as r } from './JinshuDiff.recipe';
import type { JinshuDiffProps } from './JinshuDiff';

type DiffRow =
  | { readonly kind: 'text'; readonly key: string; readonly field: 'title' | 'frontMatter'; readonly change: TextChange; readonly index: number }
  | { readonly kind: 'change'; readonly key: string; readonly entry: ChangeEntry; readonly index: number }
  /** The unchanged block beside a change, as one line. */
  | { readonly kind: 'near'; readonly key: string; readonly block: JinshuBlock }
  | { readonly kind: 'fold'; readonly key: string; readonly count: number }
  | { readonly kind: 'block'; readonly key: string; readonly block: JinshuBlock; readonly prevType: string | null };

/** From this many rows on, only those near the screen are built. */
const MANY_ROWS = 30;

function shapeOfRow(row: DiffRow, screen: Screen, mode: JinshuDiffMode, opened: ReadonlySet<string>): Shape {
  if (row.kind === 'change') return shapeOfChange(row.entry, screen, { mode, name: row.key, opened });
  if (row.kind === 'text') {
    const { before, after } = row.change;
    const nodes = mode === 'inline' ? wordNodes(textWords(before, after, { mode })!) : Math.min(240, Math.ceil((before.length + after.length) / 3));
    return shape({ ...CHANGE_FRAME, nodes: CHANGE_FRAME.nodes + nodes });
  }
  return row.kind === 'block' ? shape({ nodes: 2, px: 10 }, { rows: [shapeOf(row.block, screen)] }) : shape({ nodes: 3, px: 28 });
}

/** The changes in order, each with the block before and after it; what lies further away folds. */
function diffRows(diff: DocumentDiff, open: ReadonlySet<string>): { readonly rows: readonly DiffRow[]; readonly changes: readonly number[] } {
  const rows: DiffRow[] = [];
  const changes: number[] = [];
  let run: JinshuBlock[] = [];
  let above = 0;
  const flush = (isLast: boolean) => {
    const near = (block: JinshuBlock) => rows.push({ kind: 'near', key: `n-${block.id}`, block });
    const from = changes.length > above ? 1 : 0;
    const to = isLast ? run.length : run.length - 1;
    // A fold that hides a single block saves no room.
    if (to - from < 2) run.forEach(near);
    else {
      if (from > 0) near(run[0]);
      const hidden = run.slice(from, to);
      const key = `f-${hidden[0].id}`;
      rows.push({ kind: 'fold', key, count: hidden.length });
      if (open.has(key)) hidden.forEach((block, index) => rows.push({ kind: 'block', key: `b-${block.id}`, block, prevType: index > 0 ? hidden[index - 1].type : null }));
      if (!isLast) near(run[run.length - 1]);
    }
    run = [];
  };
  for (const field of ['title', 'frontMatter'] as const) {
    const change = diff[field];
    if (!change) continue;
    changes.push(rows.length);
    rows.push({ kind: 'text', key: field, field, change, index: changes.length - 1 });
  }
  above = changes.length;
  for (const entry of diff.entries) {
    if (entry.kind === 'unchanged') {
      run.push(entry.block);
      continue;
    }
    if (run.length > 0) flush(false);
    changes.push(rows.length);
    rows.push({ kind: 'change', key: `c-${entry.kind}-${entry.id}`, entry, index: changes.length - 1 });
  }
  if (run.length > 0 && changes.length > above) flush(true);
  return { rows, changes };
}

/** `room` is less than a page's over another document. */
export function DiffRows({ before, after, diff: given, mode = 'smart', labels, onLinkClick, resolveSrc, room = ROOM, className, 'data-testid': testId }: JinshuDiffProps & { readonly room?: number }) {
  const scope = useId();
  const open = useLocal<readonly string[]>([]);
  const step = useLocal({ revision: 0, index: 0 });
  const aim = useLocal<RowAim | null>(null);
  const compared = useRef<{ readonly before: JinshuDocument; readonly after: JinshuDocument; readonly diff: DocumentDiff } | null>(null);
  const env = useEnv();
  const planned = useRef<{ readonly rows: readonly DiffRow[]; readonly screen: Screen; readonly mode: JinshuDiffMode; readonly room: number; readonly opened: ReadonlySet<string>; readonly scale: number; readonly plan: Plan } | null>(null);
  const load = useLoad();
  const presses = usePresses();
  const drawn = useRef<{ readonly revision: number; readonly diff: DocumentDiff; readonly open: readonly string[]; readonly shown: ReturnType<typeof diffRows> } | null>(null);

  let diff = given ?? null;
  if (!diff && before && after) {
    if (compared.current?.before !== before || compared.current.after !== after) compared.current = { before, after, diff: diffDocuments(before, after) };
    diff = compared.current.diff;
  }
  if (!diff) {
    drawn.current = null;
    return (
      <view data-testid={testId} className={cx(r.root.base, className)}>
        <JinshuSkeleton />
      </view>
    );
  }

  const { stats } = diff;
  if (drawn.current?.diff !== diff || drawn.current.open !== open.value) {
    const revision = drawn.current?.diff === diff ? drawn.current.revision : step.value.revision + 1;
    drawn.current = { revision, diff, open: open.value, shown: diffRows(diff, new Set(open.value)) };
  }
  const { rows, changes } = drawn.current.shown;
  const screen = screenOf(env);
  const opened = presses.opened.current;
  const scale = scaleOf(load, screen);
  if (planned.current?.rows !== rows || planned.current.screen !== screen || planned.current.mode !== mode || planned.current.room !== room || planned.current.opened !== opened || planned.current.scale !== scale) {
    planned.current = { rows, screen, mode, room, opened, scale, plan: planRows(rows.map(row => shapeOfRow(row, screen, mode, opened)), screen, { room, opened, scale, last: planned.current?.plan }) };
  }
  const { plan } = planned.current;
  const isAllBuilt = plan.nodes <= room;
  startLoad(load, screen, plan);
  if (!isAllBuilt) void presses.tick.value;
  const total = changes.length;
  const { revision } = drawn.current;
  const at = step.value.revision === revision ? step.value.index : 0;
  const pageAt = (index: number) => changePage(presses, screen, load, plan.smallIn(index), { onLinkClick, resolveSrc });
  const idOf = (index: number) => `jinshu-${scope}-c-${index}`;
  const jumpTo = (next: number) => {
    const index = ((next % total) + total) % total;
    step.set({ revision, index });
    aim.set({ index: changes[index], id: idOf(index), block: 'start' });
  };
  const toggle = (key: string) => open.set(open.value.includes(key) ? open.value.filter(other => other !== key) : [...open.value, key]);

  return (
    <view data-testid={testId} className={cx(r.root.base, className)}>
      <view className={r.summary.base}>
        <view className={r.counts.base}>
          <text className={r.total.base}>{jinshuText('@jinshu.diff.total', { count: total })}</text>
          {stats.added > 0 && <Badge label={jinshuText('@jinshu.diff.addedCount', { count: stats.added })} tone="success" size="sm" />}
          {stats.modified > 0 && <Badge label={jinshuText('@jinshu.diff.modifiedCount', { count: stats.modified })} tone="accent" size="sm" />}
          {stats.removed > 0 && <Badge label={jinshuText('@jinshu.diff.removedCount', { count: stats.removed })} tone="danger" size="sm" />}
          {stats.moved > 0 && <Badge label={jinshuText('@jinshu.diff.movedCount', { count: stats.moved })} tone="info" size="sm" />}
        </view>
        {total > 0 && (
          <view className={r.stepper.base}>
            <Button label={jinshuText('@jinshu.diff.previous')} size="sm" variant="ghost" onClick={() => jumpTo(at - 1)} />
            <text role="status" className={r.position.base}>{jinshuText('@jinshu.diff.position', { index: at + 1, count: total })}</text>
            <Button label={jinshuText('@jinshu.diff.next')} size="sm" variant="ghost" onClick={() => jumpTo(at + 1)} />
          </view>
        )}
      </view>
      <Rows
        className={r.entries.base}
        items={rows}
        isLong={rows.length >= MANY_ROWS || !isAllBuilt}
        sizes={plan}
        load={load}
        keyOf={row => row.key}
        aim={step.value.revision === revision || !aim.value ? aim : undefined}
        renderRow={(row, index) => {
          switch (row.kind) {
            case 'text':
              return <TextChangeCard key={row.key} id={idOf(row.index)} field={row.field} change={row.change} mode={mode} labels={labels} isFocused={at === row.index} />;
            case 'change':
              return <DiffChange key={row.key} id={idOf(row.index)} entry={row.entry} mode={mode} labels={labels} isFocused={at === row.index} page={pageAt(index)} name={row.key} />;
            case 'near':
              return <NearLine key={row.key} block={row.block} />;
            case 'fold': {
              const isOpen = open.value.includes(row.key);
              return (
                <button key={row.key} aria-expanded={isOpen} onClick={() => toggle(row.key)} className={r.expand.base}>
                  <text className={r.expandText.base}>{jinshuText(isOpen ? '@jinshu.diff.hideUnchanged' : '@jinshu.diff.showUnchanged', { count: row.count })}</text>
                </button>
              );
            }
            default:
              return (
                <view key={row.key} className={r.unchangedBlock.base}>
                  <BlockBody block={row.block} prevType={row.prevType} ctx={pageAt(index)} />
                </view>
              );
          }
        }}
      />
    </view>
  );
}

/** The block beside a change, in one line: where in the document the change is. */
function NearLine({ block }: { readonly block: JinshuBlock }) {
  const text = firstText(block);
  return <text className={r.near.base}>{text || kindName(block)}</text>;
}
