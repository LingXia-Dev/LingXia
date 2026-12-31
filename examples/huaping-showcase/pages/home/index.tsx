import type { PageConfig, View } from '@lingxia/view';
import type { HuapingChannelAction } from '@liulidesign/huaping/HuapingView';
import { Boards } from '../../components/boards';
import type { BoardRow, RecentFile } from '../../shared/boards';

export const config = { navigationBar: 'none', title: '画屏' } satisfies PageConfig;

type Actions = {
  syncDrawing: HuapingChannelAction;
  open(args: { board: string }): Promise<void>;
  create(): Promise<void>;
  openFile(): Promise<void>;
  forget(args: { board: string }): Promise<void>;
  remove(args: { board: string; title: string }): Promise<void>;
  rename(args: { board: string; title: string }): Promise<void>;
};

export function render({ data, actions }: View<Actions, { rows: BoardRow[]; recent: RecentFile[] }>) {
  return (
    <Boards
      rows={data.rows}
      recent={data.recent}
      syncDrawing={actions.syncDrawing}
      onOpen={board => void actions.open({ board })}
      onCreate={() => void actions.create()}
      onOpenFile={() => void actions.openFile()}
      onForget={board => void actions.forget({ board })}
      onRename={({ key }, title) => void actions.rename({ board: key, title })}
      onRemove={({ key, title }) => void actions.remove({ board: key, title })}
    />
  );
}
