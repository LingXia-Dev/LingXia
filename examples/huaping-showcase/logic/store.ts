import { type FileHandle, lx } from '@lingxia/logic';
import { type Drawing, parseDrawing, serializeDrawing, sketch } from '@liulidesign/huaping/schema';
import { createHuapingSources, createHuapingTools, deviceSourceOptions, fileSourceOptions, type HuapingSourceOptions } from '@liulidesign/huaping/source';
import type { BoardRow, RecentFile } from '../shared/boards';
import { ideas, large, signIn, teamPlan } from './samples';

export const TEAM_KEY = 'team-plan';
const FILE_PREFIX = 'file:';
const BOARDS = 'huaping-showcase:boards';

const SAMPLES: Readonly<Record<string, { readonly title: string; readonly drawing: () => Drawing }>> = {
  'sign-in': { title: '登录流程', drawing: signIn },
  ideas: { title: '头脑风暴', drawing: ideas },
  large: { title: '一年的画板（3,000 个元素）', drawing: large },
};

interface OwnBoard {
  readonly key: string;
  readonly title: string;
}
let own: readonly OwnBoard[] = [];
const ownRead = lx.storage.get(BOARDS).then(kept => void (own = (kept as unknown as readonly OwnBoard[] | undefined) ?? []));
const keepOwn = async (next: readonly OwnBoard[]) => {
  await lx.storage.set(BOARDS, next as never);
  own = next;
  notify();
};

const titleOf = (key: string): string | undefined => (key === TEAM_KEY ? '团队计划' : (SAMPLES[key]?.title ?? own.find(board => board.key === key)?.title ?? files.get(key)?.name));

const pickImage: HuapingSourceOptions['pickImage'] = async () => {
  const picked = await lx.pick.media({ kinds: ['image'], limit: 1 });
  return picked.status === 'ok' ? { file: picked.files[0] } : null;
};

const saveAs = (name: () => string): HuapingSourceOptions['saveAs'] => async ({ text }) => {
  const saved = await lx.pick.saveFile({ suggestedName: `${name().replace(/\.excalidraw$/, '')} 副本.excalidraw`, data: text });
  if (saved.status === 'ok') keepFile(saved.file);
  return { status: saved.status === 'ok' ? 'saved' : 'canceled' };
};

// ---------------------------------------------------------------------------------------------
// The "server": one plan that several people save by hand.

const server = { text: serializeDrawing(teamPlan()), version: 1 };

/** A colleague saves their own version of the plan, so the next save here finds a newer one. */
export function saveAsColleague(): void {
  const { drawing } = parseDrawing(server.text);
  server.text = serializeDrawing(sketch(drawing!).setText('w3', '第三周：发布').drawing());
  server.version += 1;
}

let isOffline = false;
export function failNextSave(): void {
  isOffline = true;
}

const serverOptions: HuapingSourceOptions = {
  label: '团队计划',
  storage: lx.storage,
  load: async () => ({ text: server.text, version: `v${server.version}` }),
  getVersion: async () => ({ version: `v${server.version}` }),
  async save({ text, baseVersion }) {
    if (isOffline) {
      isOffline = false;
      return { status: 'failed', error: 'The server does not answer.' };
    }
    if (baseVersion !== `v${server.version}`) return { status: 'conflict' };
    Object.assign(server, { text, version: server.version + 1 });
    return { status: 'saved', version: `v${server.version}` };
  },
  saveAs: saveAs(() => '团队计划'),
  pickImage,
};

// ---------------------------------------------------------------------------------------------
// Files the person opened. The host keeps a handle for each across launches. When it lost one, the person picks the file
// again and gets another handle: the board keeps its key, and so what was not saved in the file yet.

const files = new Map<string, FileHandle>();
const MOVED = 'huaping-showcase:moved-files';
/** By the id of a handle that took another's place, the key of its board. */
let moved: Readonly<Record<string, string>> = {};
const movedRead = lx.storage.get(MOVED).then(kept => void (moved = (kept as unknown as Readonly<Record<string, string>> | undefined) ?? {}));
const keyOf = (id: string) => moved[id] ?? `${FILE_PREFIX}${id}`;
const handleOf = async (key: string): Promise<FileHandle | null> => {
  const known = files.get(key);
  if (known) return known;
  await movedRead;
  const handle = (await lx.fs.handles()).find(({ id }) => keyOf(id) === key);
  if (handle) files.set(key, handle);
  return handle ?? null;
};

function keepFile(handle: FileHandle): string {
  const key = keyOf(handle.id);
  files.set(key, handle);
  notify();
  return key;
}

const FILTERS = [{ name: '画板', extensions: ['excalidraw'] }];

export async function pickBoard(): Promise<string | null> {
  await movedRead;
  const picked = await lx.pick.file({ mode: 'readwrite', filters: FILTERS });
  return picked.status === 'ok' ? keepFile(picked.file) : null;
}

/** Picks the file of a board again. Answers false when the person picked none. */
export async function pickAgain(key: string): Promise<boolean> {
  await movedRead;
  const picked = await lx.pick.file({ mode: 'readwrite', filters: FILTERS });
  if (picked.status !== 'ok') return false;
  const next = { ...moved, [picked.file.id]: key };
  const before = await handleOf(key);
  await lx.storage.set(MOVED, next as never);
  moved = next;
  if (before && before.id !== picked.file.id) await before.forget();
  files.set(key, picked.file);
  notify();
  return true;
}

export async function recentFiles(): Promise<RecentFile[]> {
  await movedRead;
  // The host keeps a handle for a board saved as a picture too.
  return (await lx.fs.handles()).filter(({ name }) => name.endsWith('.excalidraw')).map(({ id, name }) => ({ key: keyOf(id), name }));
}

/** Drops a file from the list; the file itself stays. */
export async function forgetFile(key: string): Promise<void> {
  await (await handleOf(key))?.forget();
  files.delete(key);
  notify();
}

const fileOptions = (key: string): HuapingSourceOptions => ({
  ...fileSourceOptions(() => handleOf(key)),
  storage: lx.storage,
  saveAs: saveAs(() => files.get(key)?.name ?? '画板'),
  pickImage,
});

function deviceOptions(key: string): HuapingSourceOptions {
  return {
    ...deviceSourceOptions(lx.storage, `board/${key}`),
    template: SAMPLES[key]?.drawing,
    label: () => titleOf(key),
    pickImage,
    saveAs: saveAs(() => titleOf(key) ?? '画板'),
  };
}

/** One source for each board for as long as Logic runs: pages and the agent tools share its draft. */
export const boards = createHuapingSources(key => {
  if (key === TEAM_KEY) return serverOptions;
  if (key.startsWith(FILE_PREFIX)) return fileOptions(key);
  return titleOf(key) === undefined ? null : deviceOptions(key);
});

/** The tools a host agent reaches; they are for the whole app, not for a page. */
export const agentTools = createHuapingTools({
  drawings: boards,
  list: query => listed().filter(({ title }) => title.includes(query)),
  titleOf,
  pageOf: (key, at) => `board?board=${encodeURIComponent(key)}${at ? `&at=${encodeURIComponent(at)}` : ''}`,
});

// ---------------------------------------------------------------------------------------------
// The list on the home page.

const listeners = new Set<() => void>();
function notify(): void {
  for (const listener of listeners) listener();
}

const listed = (): Pick<BoardRow, 'key' | 'title' | 'place' | 'isOwn'>[] => {
  const sample = (key: string, place = '本机') => ({ key, title: titleOf(key) ?? '', place, isOwn: false });
  return [...own.map(({ key, title }) => ({ key, title, place: '本机', isOwn: true })), sample('sign-in'), sample('ideas'), sample(TEAM_KEY, '服务器，手动保存'), sample('large')];
};

/** The boards and what waits in each, those not opened since the start among them. */
export async function rows(): Promise<BoardRow[]> {
  await ownRead;
  return Promise.all(listed().map(async row => {
    const { saved = true, suggestionCount = 0 } = (await boards.overview(row.key).catch(() => null)) ?? {};
    return { ...row, unsaved: !saved, suggestions: suggestionCount };
  }));
}

export function watchRows(listener: () => void): () => void {
  listeners.add(listener);
  const stop = boards.subscribe(listener);
  listener();
  return () => {
    listeners.delete(listener);
    stop();
  };
}

export async function addBoard(): Promise<string> {
  await ownRead;
  const last = Math.max(0, ...own.map(({ title }) => Number(/^画板 (\d+)$/.exec(title)?.[1] ?? 0)));
  const board = { key: `b${Date.now().toString(36)}`, title: `画板 ${last + 1}` };
  await keepOwn([board, ...own]);
  return board.key;
}

export async function renameBoard(key: string, title: string): Promise<void> {
  await keepOwn(own.map(board => (board.key === key ? { ...board, title } : board)));
  // A page that shows it hears of the name.
  await boards.peek(key)?.refresh();
}

export async function deleteBoard(key: string): Promise<void> {
  const result = await boards.remove(key);
  if (result.status === 'refused') throw new Error(result.reason === 'not-found' ? '找不到这个画板。' : '这个画板不能删除。');
  if (result.status === 'failed') throw new Error('画板没有删除，请再试一次。');
  await keepOwn(own.filter(board => board.key !== key));
}
