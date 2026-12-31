/** The boards and the agent drill; shared by Logic and View. */

/** The words on a board are in the handwriting font of `theme/index.css`. */
export const FONTS = { hand: '"Huaping Hand", sans-serif' } as const;

/** One board on the home page. */
export interface BoardRow {
  readonly key: string;
  readonly title: string;
  /** Where it is kept, as the person reads it. */
  readonly place: string;
  readonly suggestions: number;
  readonly unsaved: boolean;
  /** Made by the person, who can delete it. */
  readonly isOwn: boolean;
}

/** A file on the device opened before. */
export interface RecentFile {
  readonly key: string;
  readonly name: string;
}

export type ScenarioId = 'read' | 'suggest' | 'direct' | 'outcome' | 'undo' | 'conflict' | 'offline';

export interface Scenario {
  readonly id: ScenarioId;
  readonly title: string;
  /** What to watch on the board while it runs. */
  readonly watch: string;
}

export const SCENARIOS: readonly Scenario[] = [
  { id: 'suggest', title: '提建议', watch: '新的便签和箭头等你接受或拒绝。' },
  { id: 'direct', title: '直接画', watch: '先弹出宿主的同意卡；画完可以撤销。' },
  { id: 'outcome', title: '等你的决定', watch: '逐项审阅，接受全部或部分建议，看看 Agent 收到的结果。' },
  { id: 'undo', title: '撤回上一次', watch: '只撤回 Agent 自己画的，你画的不动。' },
  { id: 'read', title: '读画板', watch: '读到的是连接关系和元素表，不是 JSON。' },
  { id: 'conflict', title: '保存时已有新版本', watch: '仅“团队计划”：画点什么再保存，由你选择留下哪个版本。' },
  { id: 'offline', title: '下一次保存失败', watch: '仅“团队计划”：画点什么再保存，画的内容不会丢，重试就能存上。' },
];

/** One call and what came back, verbatim. */
export interface CallLog {
  readonly name: string;
  readonly args: string;
  readonly status: 'running' | 'ok' | 'pending-review' | 'error';
  readonly result?: string;
}

/** One scenario run. */
export interface RunLog {
  readonly id: string;
  readonly scenario: ScenarioId;
  /** The board it was started from. */
  readonly board: string;
  readonly calls: readonly CallLog[];
  readonly status: 'running' | 'done' | 'failed';
  /** What happened, in a sentence. */
  readonly outcome?: string;
  readonly unacceptedIds?: readonly string[];
}
