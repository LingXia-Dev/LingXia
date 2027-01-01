import { type PageConfig, type View, useEnv, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { IconButton } from '@liulidesign/core/IconButton';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { TopBar } from '@liulidesign/core/TopBar';
import { type HuapingChannelAction, HuapingEditor, useHuapingNav } from '@liulidesign/huaping/HuapingEditor';
import type { HuapingPageState } from '@liulidesign/huaping/source';
import { AgentDrill, RunStrip } from '../../components/agentDrill';
import { FONTS, type RunLog, type ScenarioId } from '../../shared/boards';
import type { BoardMode } from './index';

export const config = { navigationBar: 'none', title: '画板' } satisfies PageConfig;

type Actions = {
  syncDrawing: HuapingChannelAction;
  setMode(args: { mode: BoardMode }): void;
  run(args: { scenario: ScenarioId }): void;
  reopen(): Promise<void>;
  openLink(args: { href: string; elementId: string }): Promise<void>;
  back(): Promise<void>;
};
type Data = { board: HuapingPageState; mode: BoardMode; at: string; runs: RunLog[] };

const SAVED = { saved: '已保存', dirty: '未保存', saving: '正在保存', conflict: '已在别处修改', failed: '没有保存' } as const;

export function render({ data: { board, mode, at, runs }, actions }: View<Actions, Data>) {
  const isWide = useEnv().sizeClass === 'regular';
  const nav = useHuapingNav();
  const isDrillOpen = useLocal(false);
  const dismissed = useLocal('');
  const latest = runs[runs.length - 1];
  const onLinkClick = (href: string, { elementId }: { readonly elementId: string }) => void actions.openLink({ href, elementId });
  const recoveryActions = board.missing === 'access-revoked'
    ? <Button size="sm" label="重新打开" clickAction={() => actions.reopen()} data-testid="reopen-file" />
    : undefined;
  const status = board.missing === 'access-revoked' ? '已失去文件访问权限'
    : board.missing === 'not-found' ? '找不到文件'
    : board.status === 'ready' ? board.saveNotice ?? SAVED[board.saveStatus]
    : board.status === 'loading' ? '正在打开' : '无法打开画板';
  const drill = (
    <AgentDrill
      runs={runs}
      onRun={scenario => {
        // On a phone the sheet steps aside, so that the change lands in sight.
        if (!isWide) isDrillOpen.set(false);
        actions.run({ scenario });
      }}
      onClose={isWide ? undefined : () => isDrillOpen.set(false)}
    />
  );
  return (
    <page>
      <TopBar
        startContent={<IconButton label="所有画板" icon="chevron-start" onClick={() => void actions.back()} data-testid="back" />}
        heading={
          <view className="grow basis-0 min-w-0">
            <text role="heading" aria-level={1} className="text-body font-semibold text-text truncate">{board.title || '画板'}</text>
            <text className="text-caption text-muted truncate" data-testid={board.status === 'ready' ? 'saved' : 'opening'}>{status}</text>
          </view>
        }
        endContent={
          <view className="flex-row items-center gap-1">
            <SegmentedControl label="模式" size="sm" value={mode} onChange={next => actions.setMode({ mode: next as BoardMode })} items={[{ value: 'read', label: '查看' }, { value: 'edit', label: '编辑' }]} data-testid="mode" />
            <IconButton label={isDrillOpen.value ? '收起模拟 Agent' : '模拟 Agent'} icon="sparkles" variant={isWide && isDrillOpen.value ? 'tonal' : 'ghost'} onClick={() => isDrillOpen.set(!isDrillOpen.value)} data-testid="drill-open" />
          </view>
        }
        className="border-b border-line"
      />
      <view className="grow basis-0 min-h-0 flex-row">
        <view className="grow basis-0 min-w-0">
          {board.key === '' ? <view className="grow" /> : (
            <HuapingEditor
              channel={actions.syncDrawing}
              drawingKey={board.key}
              fonts={FONTS}
              readOnly={mode === 'read'}
              nav={nav}
              openAt={at || undefined}
              onLinkClick={onLinkClick}
              recoveryActions={recoveryActions}
              className="grow basis-0 min-h-0"
              data-testid="board"
            />
          )}
          {!isWide && latest && dismissed.value !== latest.id && <RunStrip run={latest} onDetails={() => isDrillOpen.set(true)} onDismiss={() => dismissed.set(latest.id)} />}
        </view>
        {isWide && isDrillOpen.value && (
          <view role="group" aria-label="模拟 Agent" className="shrink-0 w-[320px] border-s border-line">{drill}</view>
        )}
      </view>
      {!isWide && (
        <Dialog placement="bottom" open={isDrillOpen.value} onOpenChange={open => isDrillOpen.set(open)} label="模拟 Agent" labelHidden className="px-0 pb-2 gap-0">
          <view className="h-[26rem]">{drill}</view>
        </Dialog>
      )}
    </page>
  );
}
