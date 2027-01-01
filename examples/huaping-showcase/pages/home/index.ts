import { definePage, lx } from '@lingxia/logic';
import { addBoard, boards, deleteBoard, forgetFile, pickBoard, recentFiles, renameBoard, rows, watchRows } from '../../logic/store';
import type { BoardRow, RecentFile } from '../../shared/boards';

export default definePage({
  data: { rows: [] as BoardRow[], recent: [] as RecentFile[] },
  setup(page) {
    let shown = 0;
    const show = async () => {
      const turn = ++shown;
      const next = await Promise.all([rows(), recentFiles()]);
      // Something changed meanwhile, and a later look has it.
      if (turn === shown && !page.signal.aborted) page.update(data => void ([data.rows, data.recent] = next));
    };
    const unwatch = watchRows(() => void show());
    const open = (board: string, mode: 'read' | 'edit') => lx.nav.go({ page: 'board', params: { board, mode } });
    return {
      onShow: () => void show(),
      onUnload: unwatch,
      actions: {
        syncDrawing: boards.serve,
        async open({ board }: { board: string }) {
          await open(board, 'edit');
        },
        async create() {
          await open(await addBoard(), 'edit');
        },
        async openFile() {
          const key = await pickBoard();
          if (key) await open(key, 'edit');
        },
        async forget({ board }: { board: string }) {
          await forgetFile(board);
        },
        async remove({ board, title }: { board: string; title: string }) {
          if (await lx.ui.confirm(`删除“${title}”？`, { message: '画板会从此设备删除，且无法恢复。', confirmText: '删除', cancelText: '取消' })) await deleteBoard(board).catch(error => void lx.ui.toast(error));
        },
        async rename({ board, title }: { board: string; title: string }) {
          await renameBoard(board, title).catch(error => void lx.ui.toast(error));
        },
      },
    };
  },
});
