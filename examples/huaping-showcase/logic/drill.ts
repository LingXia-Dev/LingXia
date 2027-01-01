import { lx } from '@lingxia/logic';
import { type Drawing, FILLS } from '@liulidesign/huaping/schema';
import type { HuapingToolCall, HuapingToolResult } from '@liulidesign/huaping/source';
import type { CallLog, RunLog, ScenarioId } from '../shared/boards';
import { TEAM_KEY, agentTools, boards, failNextSave, saveAsColleague } from './store';

// An outside agent is not part of Huaping or of this app: in a real host it is given the app's tools.
// Here each scenario makes the calls a model would, and logs them.

let runs: readonly RunLog[] = [];
let made = 0;
const listeners = new Set<(runs: readonly RunLog[]) => void>();
export function watchRuns(listener: (runs: readonly RunLog[]) => void): () => void {
  listeners.add(listener);
  listener(runs);
  return () => void listeners.delete(listener);
}

const MOST_SHOWN = 2_400;
const shown = (value: unknown) => {
  const { content, ...rest } = (value ?? {}) as { content?: string };
  const text = content === undefined ? JSON.stringify(value, null, 1) : `${content}\n${JSON.stringify(rest)}`;
  return text.length > MOST_SHOWN ? `${text.slice(0, MOST_SHOWN)}\n…（共 ${text.length} 字）` : text;
};

type Answer = HuapingToolResult | { readonly status: 'error'; readonly code: 'DENIED'; readonly message: string };
const CALLER = { caller: { appId: 'demo-host', name: '宿主' }, conversation: 'drill', agent: '模拟 Agent', language: 'zh-CN' };

/** What a host does with a call: asks the tool what it would do, and the person before a change. */
async function hostCall(name: string, args: Record<string, unknown>): Promise<Answer> {
  const tool = agentTools.find(each => each.name === name)!;
  const call = { ...CALLER, signal: new AbortController().signal } as HuapingToolCall;
  const { effect, summary } = await tool.assess(args, call);
  if (effect === 'write' && !(await lx.ui.confirm('允许模拟 Agent 修改画板？', { message: summary, confirmText: '允许', cancelText: '不允许' })))
    return { status: 'error', code: 'DENIED', message: 'The person declined this change.' };
  return tool.run(args, call);
}

/** A note linked to the last shape, at that `side` of it, since two that wait must not lie on one another; on an empty board, one in its middle. */
function noteOn(drawing: Drawing, side: 'bottom' | 'top' = 'bottom') {
  const shapes = drawing.elements.filter(({ type, isDeleted }) => !isDeleted && ['rectangle', 'ellipse', 'diamond', 'stickynote'].includes(type));
  const of = shapes[shapes.length - 1]?.id;
  const note = { do: 'add', type: 'stickynote', as: 'note', text: '试过再定', width: 170, height: 140, backgroundColor: FILLS.peach };
  return of ? [{ ...note, place: { side, of } }, { do: 'connect', from: 'note', to: of, strokeStyle: 'dashed' }] : [{ ...note, x: 0, y: 0 }];
}

export async function runScenario(scenario: ScenarioId, board: string): Promise<void> {
  let run: RunLog = { id: `r${++made}`, scenario, board, calls: [], status: 'running' };
  const put = (patch: Partial<RunLog>) => {
    run = { ...run, ...patch };
    runs = [...runs.filter(({ id }) => id !== run.id), run].slice(-12);
    for (const listener of listeners) listener(runs);
  };
  const tool = async (name: string, args: Record<string, unknown>): Promise<Answer> => {
    const call: CallLog = { name, args: JSON.stringify(args), status: 'running' };
    const before = run.calls;
    put({ calls: [...before, call] });
    const result = await hostCall(name, args);
    put({ calls: [...before, { ...call, status: result.status, result: result.status === 'error' ? `${result.code}: ${result.message}` : shown(result.data) }] });
    return result;
  };
  const done = (outcome: string) => put({ status: 'done', outcome });
  const failed = (answer: Answer) => {
    if (answer.status !== 'error') return false;
    put({ status: 'failed', outcome: answer.code === 'DENIED' ? '你没有允许，画板没有变。' : `没有画成：${answer.message.split('\n')[0]}` });
    return true;
  };
  put({});
  try {
    const source = await boards.open(board);
    if (!source) return put({ status: 'failed', outcome: '没有这个画板。' });
    const suggest = async () => {
      const read = await tool('huaping_read', { key: board });
      if (failed(read)) return null;
      const edited = await tool('huaping_edit', { key: board, note: '提醒大家先试用', edits: noteOn(source.getState().drawing, source.getState().waiting.length % 2 ? 'top' : 'bottom') });
      return failed(edited) || edited.status !== 'pending-review' ? null : (edited.data as { suggestionId: string });
    };
    switch (scenario) {
      case 'read': {
        if (!failed(await tool('huaping_read', { key: board }))) done('读到了元素、连接关系和你选中的内容。');
        return;
      }
      case 'suggest':
        if (await suggest()) done('建议在画板上等你接受或拒绝。');
        return;
      case 'direct': {
        if (failed(await tool('huaping_read', { key: board }))) return;
        const answer = await tool('huaping_edit', { key: board, mode: 'direct', edits: noteOn(source.getState().drawing) });
        if (!failed(answer)) done(answer.status === 'pending-review' ? '你正选着它要改的内容，所以变成了建议。' : '画好了；撤销会拿掉它。');
        return;
      }
      case 'outcome': {
        const made = await suggest();
        if (!made) return;
        put({ outcome: 'Agent 在等你的回答。' });
        const decision = await source.agent({ id: `${CALLER.caller.appId}/${CALLER.conversation}`, label: CALLER.agent }).waitForReview(made.suggestionId);
        if (decision.outcome === 'accepted-in-part') {
          put({ status: 'done', outcome: 'Agent 已收到：你接受了部分建议。', unacceptedIds: decision.unacceptedIds });
          return;
        }
        done(`Agent 已收到：${{ accepted: '你接受了全部建议', rejected: '你拒绝了', withdrawn: '已撤回', outdated: '画板换了版本', canceled: '没有回答' }[decision.outcome]}。`);
        return;
      }
      case 'undo':
        if (!failed(await tool('huaping_undo', { key: board }))) done('撤回了 Agent 最近一次画的内容。');
        return;
      case 'conflict':
        if (board !== TEAM_KEY) return put({ status: 'failed', outcome: '请在“团队计划”里试。' });
        saveAsColleague();
        done('同事刚保存了新版本。现在画点什么，再点保存。');
        return;
      case 'offline':
        if (board !== TEAM_KEY) return put({ status: 'failed', outcome: '请在“团队计划”里试。' });
        failNextSave();
        done('服务器会拒绝下一次保存。现在画点什么，再点保存。');
    }
  } catch (error) {
    put({ status: 'failed', outcome: String(error) });
  }
}
