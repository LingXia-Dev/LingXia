import { definePage, lx, type } from '@lingxia/logic';
import { emptyHuapingPageState } from '@liulidesign/huaping/source';
import { runScenario, watchRuns } from '../../logic/drill';
import { boards, pickAgain } from '../../logic/store';
import type { RunLog, ScenarioId } from '../../shared/boards';

export type BoardMode = 'read' | 'edit';

export default definePage({
  // `at` is the element that an agent's result is about.
  params: type<{ board: string; mode?: string; at?: string }>(),
  data: { board: emptyHuapingPageState(), mode: 'edit' as BoardMode, at: '', runs: [] as RunLog[] },
  setup(page) {
    let key = '';
    let unwatch = () => {};
    const shown = boards.bind(page, (data, board) => {
      data.board = board;
    });
    return {
      async onLoad({ board, mode, at }) {
        key = board;
        page.update(data => void Object.assign(data, { mode: mode === 'read' ? 'read' : 'edit', at: at ?? '' }));
        unwatch = watchRuns(runs => page.update(data => void (data.runs = runs.filter(run => run.board === key))));
        await shown.show(key);
      },
      onUnload: () => unwatch(),
      actions: {
        syncDrawing: boards.serve,
        async reopen() {
          if (!(await pickAgain(key))) return;
          const board = boards.peek(key);
          // Without a draft nothing was open, and the page starts anew.
          if (board) await board.refresh();
          else if (!page.signal.aborted) await lx.nav.go({ page: 'board', params: { board: key, mode: page.data.mode } }, { replace: true });
        },
        setMode({ mode }: { mode: BoardMode }) {
          page.set({ mode });
        },
        run({ scenario }: { scenario: ScenarioId }) {
          void runScenario(scenario, key);
        },
        async openLink({ href, elementId }: { href: string; elementId: string }) {
          const element = boards.peek(key)?.getState().drawing.elements.find(item => item.id === elementId && !item.isDeleted);
          if (element?.link !== href) return;
          // A file from elsewhere may name any address: only these are opened, and only when the person says so.
          if (!/^(https?:\/\/|mailto:|tel:)/i.test(href)) return void lx.ui.toast('这个链接不能打开');
          if (!(await lx.ui.confirm('打开链接？', { message: href, confirmText: '打开', cancelText: '取消' }))) return;
          await lx.openExternal(href).catch(error => void lx.ui.toast(error));
        },
        /** To the boards, also where a link opened this one first and nothing is behind it. */
        async back() {
          await lx.nav.go({ page: 'home' }, { reuse: true, replace: true });
        },
      },
    };
  },
});
