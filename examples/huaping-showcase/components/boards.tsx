import { List, cx, useEnv, useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { TextInput } from '@liulidesign/core/TextInput';
import { type HuapingChannelAction, HuapingView } from '@liulidesign/huaping/HuapingView';
import { type BoardRow, FONTS, type RecentFile } from '../shared/boards';

export interface BoardsProps {
  readonly rows: readonly BoardRow[];
  readonly recent: readonly RecentFile[];
  readonly syncDrawing: HuapingChannelAction;
  readonly onOpen: (board: string) => void;
  readonly onCreate: () => void;
  readonly onOpenFile: () => void;
  readonly onForget: (board: string) => void;
  readonly onRename: (board: BoardRow, title: string) => void;
  readonly onRemove: (board: BoardRow) => void;
}

const GAP = 16;

/** The app's boards as they look now: each is drawn small, and opens at a press. */
export function Boards({ rows, recent, syncDrawing, onOpen, onCreate, onOpenFile, onForget, onRename, onRemove }: BoardsProps) {
  const env = useEnv();
  const renamed = useLocal<BoardRow | null>(null);
  const name = useLocal('');
  const rename = () => {
    const title = name.value.trim();
    if (!renamed.value || title === '') return;
    onRename(renamed.value, title);
    renamed.set(null);
  };
  const isWide = env.sizeClass === 'regular';
  const side = isWide ? 32 : 16;
  const room = Math.min(env.viewport.width, 1200) - side * 2;
  const columns = Math.max(1, Math.floor((room + GAP) / (260 + GAP)));
  const width = Math.floor((room - GAP * (columns - 1)) / columns);
  const head = () => (
    <view className="gap-6">
      <view className="gap-1">
        <view className="flex-row items-baseline gap-2">
          <text role="heading" aria-level={1} className="text-display font-semibold tracking-tight text-text">画屏</text>
          <text className="text-body text-muted">Huaping</text>
        </view>
        <text className="text-footnote text-muted">人和助手一起画的手绘白板。</text>
        <view className="flex-row flex-wrap gap-2 pt-3">
          <Button label="新建画板" startIcon="add" variant="primary" onClick={onCreate} data-testid="new-board" />
          <Button label="打开文件…" startIcon="document" onClick={onOpenFile} data-testid="open-file" />
        </view>
      </view>
      {recent.length > 0 && (
        <ItemList title="最近的文件" density="compact">
          {recent.map(({ key, name }) => (
            <Item
              key={key}
              label={name}
              startIcon="document"
              endButton={{ label: `从列表移除 ${name}`, icon: 'close', onClick: () => onForget(key), 'data-testid': `forget-${key}` }}
              onClick={() => onOpen(key)}
              data-testid={`recent-${name}`}
            />
          ))}
        </ItemList>
      )}
    </view>
  );
  const board = (row: BoardRow) => (
    <view key={row.key} className="gap-2" style={{ width }}>
      <HuapingView
        channel={syncDrawing}
        drawingKey={row.key}
        label={row.title}
        fonts={FONTS}
        onClick={() => onOpen(row.key)}
        className={cx('rounded-container border border-line overflow-hidden', isWide ? 'h-44' : 'h-48')}
        data-testid={`board-${row.key}`}
      />
      <view className="flex-row items-center gap-2 ps-1">
        <view className="grow basis-0 min-w-0">
          <text className="text-body font-medium text-text truncate">{row.title}</text>
          <text className="text-footnote text-muted truncate">{row.place}</text>
        </view>
        {row.suggestions > 0 && <Badge label={`${row.suggestions} 条建议`} tone="info" size="sm" data-testid={`suggested-${row.key}`} />}
        {row.unsaved && <Badge label="未保存" tone="warning" size="sm" data-testid={`unsaved-${row.key}`} />}
        {row.isOwn && <IconButton label={`重命名 ${row.title}`} icon="edit" size="sm" onClick={() => { name.set(row.title); renamed.set(row); }} data-testid={`rename-${row.key}`} />}
        {row.isOwn && <IconButton label={`删除 ${row.title}`} icon="delete" size="sm" onClick={() => onRemove(row)} data-testid={`remove-${row.key}`} />}
      </view>
    </view>
  );
  // The first line is the page's head. A list draws only the boards near the screen, however many there are.
  const lines: (readonly BoardRow[])[] = [[], ...Array.from({ length: Math.ceil(rows.length / columns) }, (_, i) => rows.slice(i * columns, (i + 1) * columns))];
  return (
    <page>
      <List
        items={lines}
        getKey={(line, i) => (i ? line[0].key : 'head')}
        renderItem={(line, i) => (
          <view className={cx('w-full max-w-[1200px] self-center', i ? 'flex-row pb-4' : 'pb-6')} style={{ gap: GAP, paddingLeft: side, paddingRight: side }}>
            {i ? line.map(board) : head()}
          </view>
        )}
        className="grow pt-4 pb-6"
      />
      <Dialog
        open={renamed.value !== null}
        onOpenChange={() => renamed.set(null)}
        label="重命名画板"
        closedBy="closerequest"
        actions={<Button label="保存" variant="primary" disabled={name.value.trim() === ''} onClick={rename} data-testid="rename-save" />}
      >
        <TextInput bind={name} label="名称" autoFocus enterKeyHint="done" onSubmit={rename} data-testid="rename-name" />
      </Dialog>
    </page>
  );
}
