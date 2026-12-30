import { cx, useEnv, useLocal, type Child } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { CodeBlock } from '@liulidesign/core/Code';
import { Dialog } from '@liulidesign/core/Dialog';
import { Menu } from '@liulidesign/core/Menu';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { IconButton } from '@liulidesign/core/IconButton';
import { Popover } from '@liulidesign/core/Popover';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { TopBar } from '@liulidesign/core/TopBar';
import type { JinshuDocument } from '@liulidesign/jinshu/schema';
import type { JinshuMissingReason } from '@liulidesign/jinshu/source';
import { JinshuDiff, type JinshuDiffMode } from '@liulidesign/jinshu/JinshuDiff';
import { JinshuEditor, type JinshuSaveStatus } from '@liulidesign/jinshu/JinshuEditor';
import { Outline } from '@liulidesign/core/Outline';
import { JinshuView, useJinshuNav, type JinshuChannelAction } from '@liulidesign/jinshu/JinshuView';
import type { RunLog, ScenarioId, ShownFile } from '../shared/agent';
import { QuizBlockView } from './QuizBlockView';
import { AgentDrill, RunStrip } from './agentDrill';

export type DocMode = 'read' | 'edit' | 'changes';

export interface WorkspaceProps {
  readonly docKey: string;
  /** The document could not load, e.g. its file is gone: only Jinshu's notice shows, nothing that needs it. */
  readonly noDocument: boolean;
  readonly mode: DocMode;
  readonly isCourse: boolean;
  readonly waiting: number;
  readonly saveStatus: JinshuSaveStatus;
  readonly revision: number;
  readonly savedDoc: JinshuDocument | null;
  readonly draftDoc: JinshuDocument | null;
  readonly runs: readonly RunLog[];
  readonly openAt?: string;
  /** How the document is stored. */
  readonly format: 'json' | 'markdown';
  /** The file as `save` would write it, while the dialog shows it. */
  readonly file: ShownFile | null;
  /** What an imported Markdown text could not keep; shown until dismissed. */
  readonly importNotes: readonly string[];
  /** A local file that is gone or no longer reachable, where no editor shows its own notice. */
  readonly fileProblem?: JinshuMissingReason;
  readonly onReopenFile: () => void;
  readonly onShowFile: () => void;
  readonly onCloseFile: () => void;
  /** Copies the whole file, or its Markdown export, from Logic. */
  readonly onCopyFile: (as: 'file' | 'markdown') => void;
  readonly onDismissNotes: () => void;
  readonly syncDoc: JinshuChannelAction;
  readonly onMode: (mode: DocMode) => void;
  readonly onRun: (scenario: ScenarioId) => void;
  /** Phone: the system sheet of scenarios. */
  readonly onOpenPage: (page: string) => void;
  readonly onBack: () => void;
}

const CUSTOM_BLOCKS = { 'x-demo-quiz': QuizBlockView };
const COURSE_MEDIA = { seek: 'played-only', maxRate: 1.5 } as const;

/** One document, read, edited and compared in one place; the agent drill opens beside it on request. */
export function Workspace(props: WorkspaceProps) {
  const env = useEnv();
  const isWide = env.sizeClass === 'regular';
  /** A phone held sideways: with the keyboard up, every line counts. */
  const isLow = env.viewport.height < 480;
  const assistantOpen = useLocal(false);
  const diffMode = useLocal<JinshuDiffMode>('smart');
  const dismissed = useLocal('');
  const latest = props.runs[props.runs.length - 1];
  const nav = useJinshuNav();
  const outline = nav.outline();
  const outlineOpen = useLocal(false);

  const toolbar = (
    <TopBar
      startContent={<IconButton label="文档库" icon="chevron-start" onClick={props.onBack} data-testid="doc-back" />}
      centerContent={
        !props.noDocument && <SegmentedControl
          label="文档模式"
          size="sm"
          value={props.mode}
          onChange={v => props.onMode(v as DocMode)}
          items={[
            { value: 'read', label: '阅读' },
            { value: 'edit', label: '编辑' },
            { value: 'changes', label: '改动', disabled: props.saveStatus === 'saved' && props.mode !== 'changes' },
          ]}
          data-testid="doc-mode"
        />
      }
      endContent={
        // A phone keeps the bar one row: the actions go behind one More, mirroring the back button.
        props.noDocument ? undefined : !isWide ? (
          <Menu
            label="更多"
            alignment="end"
            items={[
              ...(props.mode !== 'changes' && outline.items.length > 0
                ? [{ label: '目录', icon: 'list' as const, onClick: () => outlineOpen.set(true), 'data-testid': 'doc-outline' }]
                : []),
              ...(props.docKey !== '' ? [{ label: '源文件', icon: 'file' as const, onClick: props.onShowFile, 'data-testid': 'doc-file' }] : []),
              { label: '模拟 Agent', icon: 'sparkles' as const, onClick: () => assistantOpen.set(true), 'data-testid': 'assistant-open' },
            ]}
          >
            <IconButton label="更多" icon="more-vertical" data-testid="doc-more" />
          </Menu>
        ) : (
        <view className="flex-row items-center gap-1">
          {props.mode !== 'changes' && outline.items.length > 0 && (
            <Popover title="目录" alignment="end" content={<Outline {...outline} titleHidden className="w-64" />}>
              <IconButton label="目录" icon="list" data-testid="doc-outline" />
            </Popover>
          )}
          {props.docKey !== '' && <IconButton label="源文件" icon="file" onClick={props.onShowFile} data-testid="doc-file" />}
          <IconButton
            label={isWide && assistantOpen.value ? '收起模拟 Agent' : '模拟 Agent'}
            icon="sparkles"
            variant={isWide && assistantOpen.value ? 'tonal' : 'ghost'}
            onClick={() => assistantOpen.set(!assistantOpen.value)}
            data-testid="assistant-open"
          />
        </view>
        )
      }
      className="border-b border-line"
    />
  );

  const column = (child: Child, onVisibleChange?: typeof nav.onVisibleChange) => (
    <scroll onVisibleChange={onVisibleChange} className="grow basis-0 min-h-0">
      <view className={cx('w-full max-w-[74ch] self-center', isWide ? 'px-8 pt-6 pb-24' : 'px-4 pt-4 pb-24')}>{child}</view>
    </scroll>
  );

  const reopen = <Button label="重新打开" size="sm" variant="tonal" onClick={props.onReopenFile} data-testid="file-reopen" />;
  const content =
    props.docKey === '' ? (
      <view className="grow" />
    ) : props.mode === 'edit' || (props.noDocument && props.mode === 'changes') ? (
      <JinshuEditor
        scrollable
        channel={props.syncDoc}
        docKey={props.docKey}
        nav={nav}
        customBlocks={CUSTOM_BLOCKS}
        openAt={props.openAt}
        confirmLeave
        recoveryActions={reopen}
        className={cx('grow basis-0 min-h-0', isWide ? 'px-8' : 'px-4', isLow ? 'pt-1' : isWide ? 'pt-6 pb-2' : 'pt-4 pb-2')}
      />
    ) : props.mode === 'changes' ? (
      column(
        props.saveStatus !== 'saved' && props.savedDoc && props.draftDoc ? (
          <view className="gap-5">
            <view className="flex-row flex-wrap items-center justify-between gap-3">
              <text className="text-footnote text-muted">草稿与上次保存的版本相比</text>
              <SegmentedControl
                label="对比粒度"
                size="sm"
                value={diffMode.value}
                onChange={v => diffMode.set(v as JinshuDiffMode)}
                items={[
                  { value: 'smart', label: '智能' },
                  { value: 'inline', label: '逐词' },
                  { value: 'block', label: '按块' },
                ]}
              />
            </view>
            <JinshuDiff before={props.savedDoc} after={props.draftDoc} mode={diffMode.value} />
          </view>
        ) : (
          <EmptyState title="没有未保存的改动" description="草稿和上次保存的版本一致。编辑或让助手修改后，改动会显示在这里。" className="pt-16" />
        ),
      )
    ) : (
      <view className="grow basis-0 min-h-0">
        {/* Review happens in the editor; reading still says what waits, one tap away. */}
        {props.waiting > 0 && (
          <view className={cx('w-full max-w-[74ch] self-center', isWide ? 'px-8 pt-6 pb-2' : 'px-4 pt-4 pb-2')}>
            <Banner
              tone="info"
              title={`${props.waiting} 项等你审阅`}
              description="助手的建议或保存请求在编辑模式里逐条处理。"
              action={{ label: '去审阅', onClick: () => props.onMode('edit') }}
              data-testid="waiting-banner"
            />
          </view>
        )}
        <JinshuView
          scrollable
          channel={props.syncDoc}
          docKey={props.docKey}
          nav={nav}
          mediaPolicy={props.isCourse ? COURSE_MEDIA : undefined}
          customBlocks={CUSTOM_BLOCKS}
          hasUpdateHighlights
          openAt={props.openAt}
          recoveryActions={reopen}
          className={cx('grow basis-0 min-h-0', isWide ? 'px-8 pb-6' : 'px-4 pb-6', props.waiting > 0 ? 'pt-2' : isWide ? 'pt-6' : 'pt-4')}
        />
      </view>
    );

  const notes =
    props.importNotes.length > 0 ? (
      <view className={cx('w-full max-w-[74ch] self-center', isWide ? 'px-8 pt-4' : 'px-4 pt-3')}>
        <Banner
          tone="warning"
          title="导入时有些内容无法原样保留"
          description={props.importNotes.join('、')}
          onDismiss={props.onDismissNotes}
          data-testid="import-notes"
        />
      </view>
    ) : null;

  const fileNotice = props.fileProblem ? (
    <view className={cx('w-full max-w-[74ch] self-center', isWide ? 'px-8 pt-4' : 'px-4 pt-3')}>
      <Banner
        tone="warning"
        title={props.fileProblem === 'access-revoked' ? '无法访问此文件' : '找不到此文件'}
        description={props.fileProblem === 'access-revoked' ? '应用已失去对它的访问权限。' : '它已被移动或删除。'}
        action={{ label: '重新打开', onClick: props.onReopenFile }}
        data-testid="file-problem"
      />
    </view>
  ) : null;

  const panel = (
    <AgentDrill runs={props.runs} onRun={scenario => {
        // Phone: the sheet steps aside so the change lands in view.
        if (!isWide) assistantOpen.set(false);
        props.onRun(scenario);
      }} onOpenPage={props.onOpenPage} onClose={isWide ? undefined : () => assistantOpen.set(false)} />
  );

  // The simulated agent stands in for one outside the app. Wide: beside the document, not modal, so
  // changes land in view. Phone: a sheet picks a task and steps aside, a strip reports it, and the log
  // opens again only on request, so the document is never covered while it changes.
  return (
    <page>
      {toolbar}
      {fileNotice}
      {notes}
      {/* Keyed by document: its tab and its file never carry over to another one. */}
      <FileDialog key={`file-${props.docKey}`} docKey={props.docKey} file={props.file?.doc === props.docKey ? props.file : null} onClose={props.onCloseFile} onCopy={props.onCopyFile} />
      {/* One place for the document at every width: another one would close the text being written in. */}
      <view className="grow basis-0 min-h-0 flex-row">
        <view className="grow basis-0 min-w-0">
          {content}
          {!isWide && latest && dismissed.value !== latest.id && (
            <RunStrip
              run={latest}
              onDetails={() => assistantOpen.set(true)}
              onOpenPage={props.onOpenPage}
              onDismiss={() => dismissed.set(latest.id)}
            />
          )}
        </view>
        {isWide && assistantOpen.value && (
          <view role="group" aria-label="模拟 Agent" className="shrink-0 border-s border-line" style={{ width: 340 }}>{panel}</view>
        )}
      </view>
      {!isWide && (
        <>
          <Dialog placement="bottom" open={assistantOpen.value} onOpenChange={open => assistantOpen.set(open)} label="模拟 Agent" labelHidden className="px-0 pb-2 gap-0">
            <view style={{ height: Math.round(env.viewport.height * 0.7) }}>{panel}</view>
          </Dialog>
          <Dialog placement="bottom" open={outlineOpen.value} onOpenChange={open => outlineOpen.set(open)} label="目录">
            <Outline {...outline} onChange={id => { nav.scrollTo(id); outlineOpen.set(false); }} titleHidden />
          </Dialog>
        </>
      )}
    </page>
  );
}

/** The document's file exactly as saving would write it; a JSON document can also be read as Markdown. */
function FileDialog({
  docKey,
  file,
  onClose,
  onCopy,
}: {
  readonly docKey: string;
  readonly file: ShownFile | null;
  readonly onClose: () => void;
  readonly onCopy: (as: 'file' | 'markdown') => void;
}) {
  const shown = useLocal<'file' | 'markdown'>('file');
  const asMarkdown = file?.format === 'json' && shown.value === 'markdown';
  const text = !file ? '' : asMarkdown && file.format === 'json' ? file.markdown : file.text;
  const more = !file ? 0 : asMarkdown ? (file.markdownMore ?? 0) : file.more;
  const name = file?.format === 'markdown' || asMarkdown ? 'document.md' : 'document.json';
  return (
    <Dialog
      open={file !== null}
      onOpenChange={open => {
        if (!open) {
          shown.set('file');
          onClose();
        }
      }}
      label="源文件"
      description={file?.format === 'markdown' ? '以 Markdown 保存，未改动的部分保持原样。' : asMarkdown ? '把这篇导出为 Markdown 的样子；文档仍以 JSON 保存。' : '保存时写入的 JSON。'}
      size="lg"
      data-testid="file-dialog"
    >
      {file && (
        <view className="gap-3">
          {file.format === 'json' && (
            <SegmentedControl
              label="查看"
              size="sm"
              value={shown.value}
              onChange={v => shown.set(v as 'file' | 'markdown')}
              items={[
                { value: 'file', label: 'JSON' },
                { value: 'markdown', label: '导出为 Markdown' },
              ]}
              data-testid="file-shown"
            />
          )}
          {asMarkdown && file.format === 'json' && file.lost.length > 0 && (
            <Banner tone="warning" title="Markdown 无法保留这些内容" description={file.lost.join('、')} data-testid="export-lost" />
          )}
          {/* The dialog's body scrolls a long file. */}
          <CodeBlock
            code={text}
            label={name}
            title={name}
            language={name.endsWith('.json') ? 'json' : undefined}
            action={<Button label="复制" startIcon="copy" size="sm" variant="ghost" onClick={() => onCopy(asMarkdown ? 'markdown' : 'file')} data-testid="file-copy" />}
            data-testid="file-text"
          />
          {more > 0 && <text className="text-caption text-muted">{`还有 ${more} 行未显示，复制可得全文。`}</text>}
        </view>
      )}
    </Dialog>
  );
}
