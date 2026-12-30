import { lx, type FileHandle } from '@lingxia/logic';
import {
  documentTitle,
  documentToMarkdown,
  extractOutline,
  markdownToDocument,
  plainText,
  run,
  type JinshuDocument,
  type JinshuFormat,
  type JinshuProgress,
  walkBlocks,
} from '@liulidesign/jinshu/schema';
import {
  createJinshuSources,
  createJinshuTools,
  fileSourceOptions,
  type JinshuDocumentEntry,
  type JinshuMediaAdapter,
  type JinshuMissingReason,
  type JinshuProgressStore,
  type JinshuSource,
  type JinshuSourceOptions,
  type JinshuToolCall,
  type JinshuToolResult,
  type PickResult,
  type SaveRequestOutcome,
  formatProblemWords,
} from '@liulidesign/jinshu/source';
import { type CallLog, type DocRow, type RunLog, type ScenarioId } from '../shared/agent';
import { FIELD_NOTES_MD } from './fieldNotes';
import { demoRegistry, draftDoc, lessonDoc, longDoc, meetingDoc } from './fixtures';

export type { DocRow, RecentFile, RunLog, ScenarioId, SourceFile } from '../shared/agent';
import type { RecentFile, SourceFile } from '../shared/agent';

export const LESSON_KEY = 'light-lesson';
const LONG_KEY = 'photo-handbook';
export const NOTES_KEY = 'field-notes';

type CatalogueEntry = {
  readonly kind: string;
  /** Courseware: video seeks only into what was watched, at most 1.5×. */
  readonly isCourse?: boolean;
} & (
  | { readonly format?: 'json'; readonly doc: () => JinshuDocument }
  // Stored as Markdown text and saved automatically.
  | { readonly format: 'markdown'; readonly text: string }
);

/** The app's documents, in the library's order: the "server" copy of each. */
const CATALOGUE: Record<string, CatalogueEntry> = {
  [LESSON_KEY]: { kind: '课程', doc: () => lessonDoc, isCourse: true },
  'offline-reading-spec': { kind: '需求', doc: () => draftDoc },
  'weekly-notes': { kind: '会议纪要', doc: () => meetingDoc },
  [NOTES_KEY]: { kind: '笔记', format: 'markdown', text: FIELD_NOTES_MD },
  [LONG_KEY]: { kind: '手册', doc: longDoc },
};
/** The library's keys, imported documents first. */
export const docKeys = () => Object.keys(CATALOGUE).sort((a, b) => Number(b.startsWith('import-')) - Number(a.startsWith('import-')));
export const isCourse = (key: string) => CATALOGUE[key]?.isCourse === true;
const formatOf = (key: string): JinshuFormat => CATALOGUE[key]?.format ?? 'json';

const catalogueCache = new Map<string, { readonly entry: CatalogueEntry; readonly doc: JinshuDocument }>();

/** The catalogue's copy of a document, read from its text for a Markdown one and cached per entry. */
function catalogueDoc(key: string): JinshuDocument {
  const entry = CATALOGUE[key];
  if (!entry) return lessonDoc;
  const hit = catalogueCache.get(key);
  if (hit && hit.entry === entry) return hit.doc;
  const doc = entry.format === 'markdown' ? markdownToDocument(entry.text, { registry: demoRegistry }).doc : entry.doc();
  catalogueCache.set(key, { entry, doc });
  return doc;
}


type MediaKind = 'image' | 'video' | 'audio' | 'file';

/** This app's own asset library: what an author may insert without uploading anything. */
const ASSET_LIBRARY: Record<MediaKind, PickResult> = {
  image: { src: 'public/photos/photo-4.png', width: 480, height: 360 },
  video: { src: 'public/media/lesson-clip.mp4', poster: 'public/photos/photo-5.png' },
  audio: { src: 'public/media/jinshu-intro.m4a', name: '课程导读', durationMs: 8_400 },
  file: { src: './slides/jinshu-arch.pdf', name: 'jinshu-architecture.pdf', mimeType: 'application/pdf', sizeBytes: 2_450_000 },
};

const DEVICE_LABEL: Record<MediaKind, string> = { image: '从相册选择', video: '从相册选择', audio: '从设备选择', file: '从设备选择' };

/** The app decides where media comes from: its asset library or the device. */
const media: JinshuMediaAdapter = {
  async pick({ kind }) {
    const choice = await lx.ui.actionSheet({
      items: [
        { id: 'library', label: '素材库' },
        { id: 'device', label: DEVICE_LABEL[kind] },
      ],
    });
    if (choice.status !== 'ok') return null;
    if (choice.id === 'library') return ASSET_LIBRARY[kind];
    const picked = kind === 'image' || kind === 'video' ? await lx.pick.media({ kinds: [kind], limit: 1 }) : await lx.pick.file();
    if (picked.status !== 'ok') return null;
    return { file: 'files' in picked ? picked.files[0] : picked.file };
  },
  // Stands in for the app's upload service; the block shows the local file until it resolves.
  async upload(file, onProgress) {
    for (const ratio of [0.2, 0.45, 0.7, 0.9]) {
      await pause(350);
      onProgress(ratio);
    }
    return { src: file.path, mimeType: file.type, sizeBytes: file.size };
  },
};

// The "server": each saved document, and for a Markdown one the file text exactly as written.
const saved: Record<string, { doc: JinshuDocument; version: number; text?: string }> = {};
/** The next save of these documents finds a colleague's newer version on the "server". */
const conflictNext: Record<string, boolean> = {};

/** A colleague's version: the saved copy with its first paragraph reworded. */
function colleagueVersion(key: string): JinshuDocument {
  const base = getSavedDoc(key);
  const at = base.blocks.findIndex(b => b.type === 'paragraph');
  const blocks = base.blocks.map((block, i) => (i === at && block.type === 'paragraph' ? { ...block, runs: [run(`（同事修订）${plainText(block.runs)}`)] } : block));
  return { ...base, blocks };
}

const FILE_PREFIX = 'file:';
const localHandles = new Map<string, FileHandle>();

/** Registers an opened or saved local FileHandle for `doc?doc=file:<id>`. */
export function registerLocalFile(handle: FileHandle): string {
  localHandles.set(handle.id, handle);
  const key = `${FILE_PREFIX}${handle.id}`;
  if (!CATALOGUE[key]) {
    CATALOGUE[key] = {
      kind: '本地文件',
      format: 'markdown',
      text: '',
    };
  }
  notifyLibrary();
  return key;
}

async function forgottenFile(): Promise<never> {
  throw Object.assign(new Error('The file is no longer kept'), { code: 'E_NOT_FOUND', reason: 'handleForgotten' });
}

function missingReasonOf(err: unknown): JinshuMissingReason | undefined {
  const { code, reason } = (err && typeof err === 'object' ? err : {}) as { code?: unknown; reason?: unknown };
  if (reason === 'accessRevoked' || reason === 'handleForgotten') return 'access-revoked';
  return code === 'E_NOT_FOUND' ? 'not-found' : undefined;
}

/**
 * Resolves a `file:<id>` key's handle, kept across launches, and checks that it still reaches its
 * file; says why not. An id the host no longer keeps (forgotten, evicted) is `access-revoked`: the
 * file may still exist.
 */
export async function ensureLocalFileRegistered(key: string): Promise<JinshuMissingReason | undefined> {
  if (!key.startsWith(FILE_PREFIX)) return undefined;
  const id = key.slice(FILE_PREFIX.length);
  let handle = localHandles.get(id);
  if (!handle) {
    try {
      handle = await lx.fs.handle(id);
    } catch {
      return 'access-revoked';
    }
    registerLocalFile(handle);
  }
  try {
    await handle.stat();
    return undefined;
  } catch (err) {
    const reason = missingReasonOf(err);
    if (reason) return reason;
    throw err;
  }
}

/**
 * Picks the file again for the document `lostKey` whose file was lost; its new key, or `null` if
 * canceled. The new handle has a new id, so an unsaved draft kept under the old key moves to the new one.
 */
export async function reopenLocalFile(lostKey: string): Promise<string | null> {
  const picked = await lx.pick.file({
    mode: 'readwrite',
    filters: [{ name: 'Markdown', extensions: ['md', 'markdown'] }],
  });
  if (picked.status !== 'ok') return null;
  const key = registerLocalFile(picked.file);
  const moved = await sources.moveDraft(lostKey, key);
  // The file opens without it otherwise, and nobody would know that more was written.
  if (moved.status === 'failed') throw new Error(moved.error);
  return key;
}

/** Save As for a local file's draft: next to `handle` when there is one; the new file opens in its place. */
function saveLocalFileAs(handle: FileHandle | undefined): NonNullable<JinshuSourceOptions['saveAs']> {
  return async ({ doc, text }) => {
    const saved = await lx.pick.saveFile({
      suggestedName: handle?.name ?? `${documentTitle(doc).trim() || '未命名'}.md`,
      data: text,
      ...(handle ? { startIn: handle } : {}),
    });
    if (saved.status !== 'ok') return { status: 'canceled' };
    const nextKey = registerLocalFile(saved.file);
    void lx.nav.go({ page: 'doc', params: { doc: nextKey, mode: 'edit' } }, { replace: true });
    return { status: 'saved' };
  };
}

export async function recentFiles(): Promise<RecentFile[]> {
  const handles = await lx.fs.handles();
  return handles.map(handle => ({ key: `${FILE_PREFIX}${handle.id}`, name: handle.name }));
}

/** Drops a recent file: its handle, and its document in this launch. The file itself stays. */
export async function forgetLocalFile(key: string): Promise<void> {
  const id = key.slice(FILE_PREFIX.length);
  const handle = localHandles.get(id) ?? (await lx.fs.handle(id).catch(() => undefined));
  await handle?.forget();
  localHandles.delete(id);
  delete CATALOGUE[key];
  notifyLibrary();
}

/**
 * One source per document for as long as Logic runs. Pages and the agent tools open the same key,
 * so an agent's change shows live wherever the document is open and waits in the draft otherwise.
 */
export const sources = createJinshuSources(key => {
  if (key.startsWith(FILE_PREFIX)) {
    const handle = localHandles.get(key.slice(FILE_PREFIX.length));
    // A handle the host no longer keeps opens as a lost file, so the page offers to open it again;
    // an unsaved draft still restores, and Save As keeps it.
    if (!handle) {
      return {
        registry: demoRegistry,
        storage: lx.storage,
        format: 'markdown',
        saveMode: 'manual',
        load: forgottenFile,
        getVersion: async () => ({ missing: 'access-revoked' }),
        save: async () => ({ status: 'missing', reason: 'access-revoked' }),
        saveAs: saveLocalFileAs(undefined),
      };
    }
    // The draft outlives a restart, so edits made before the file went missing can be saved elsewhere.
    return { ...fileSourceOptions(handle), saveAs: saveLocalFileAs(handle), storage: lx.storage, registry: demoRegistry };
  }
  const entry = CATALOGUE[key];
  if (!entry) return null;
  return {
    registry: demoRegistry,
    ...(entry.format === 'markdown' ? { format: 'markdown', saveMode: 'auto' } as const : {}),
    async load() {
      const version = `v${saved[key]?.version ?? 1}`;
      return entry.format === 'markdown' ? { text: saved[key]?.text ?? entry.text, version } : { doc: getSavedDoc(key), version };
    },
    filePolicy: { default: 'attachment', inline: 'never' },
    agentSave: 'confirm',
    media,
    // Crash recovery: an unsaved draft and its pending suggestions survive a kill.
    storage: lx.storage,
    // A course remembers where the person stopped; its reader resumes and reports on its own.
    ...(entry.isCourse ? { progress: readingProgress } : {}),
    async save({ doc: next, text }) {
      const version = (saved[key]?.version ?? 1) + 1;
      if (conflictNext[key]) {
        conflictNext[key] = false;
        const remoteDoc = colleagueVersion(key);
        saved[key] = { doc: remoteDoc, version };
        return { status: 'conflict', remoteDoc, remoteVersion: `v${version}` };
      }
      saved[key] = { doc: next, version, ...(entry.format === 'markdown' ? { text } : {}) };
      return { status: 'saved', version: `v${version}` };
    },
  };
});

/** A document's page; `at` opens it in the editor at that block, where the change is reviewed. */
export const pageOf = (key: string, at?: string) => (at ? `doc?doc=${key}&mode=edit&at=${at}` : `doc?doc=${key}`);

/** The tools a host agent reaches; the app registers them once at launch, never per page. */
export const agentTools = createJinshuTools({
  documents: sources,
  list: query =>
    docKeys().map(key => ({ key, title: titleOf(key) }))
      .filter(row => !query || row.title.includes(query))
      .map((row): JinshuDocumentEntry => row),
  pageOf,
  registry: demoRegistry,
  filePolicy: { default: 'attachment', inline: 'never' },
});

function titleOf(key: string): string {
  const peeked = sources.peek(key)?.getState().doc;
  return (peeked && documentTitle(peeked)) || documentTitle(catalogueDoc(key)) || key;
}

export function getSavedDoc(key: string): JinshuDocument {
  return saved[key]?.doc ?? catalogueDoc(key);
}

/** The Markdown file the "server" holds for a document, as last saved. */
export function getSavedText(key: string): string | undefined {
  const entry = CATALOGUE[key];
  return saved[key]?.text ?? (entry?.format === 'markdown' ? entry.text : undefined);
}

/** The draft as `save` would write it now; a JSON document also as Markdown, with what Markdown cannot keep. */
export async function sourceFile(key: string): Promise<SourceFile | null> {
  const source = await openSource(key);
  if (!source) return null;
  const text = source.file();
  if (source.format === 'markdown') return { doc: key, format: 'markdown', text };
  const exported = documentToMarkdown(source.getState().doc);
  return { doc: key, format: 'json', text, markdown: exported.text, lost: formatProblemWords(exported.problems, lx.app.language.get()) };
}

let importSeq = 0;
/** What reading a just-imported text changed, as words, shown once when it opens. */
const importNotes: Record<string, string[]> = {};

/** A new Markdown document from pasted text; returns its key and what parsing could not keep. */
export async function importMarkdown(text: string): Promise<{ key: string; warnings: readonly string[] }> {
  const key = `import-${++importSeq}`;
  CATALOGUE[key] = { kind: '导入', format: 'markdown', text };
  const source = await sources.open(key);
  source?.subscribe(() => notifyLibrary());
  const warnings = formatProblemWords(source?.getState().problems ?? [], lx.app.language.get());
  if (warnings.length > 0) importNotes[key] = warnings;
  notifyLibrary();
  return { key, warnings };
}

/** The import warnings for a document, once: a later open shows none. */
export function takeImportNotes(key: string): string[] {
  const notes = importNotes[key] ?? [];
  delete importNotes[key];
  return notes;
}


// ---------------------------------------------------------------------------------------------
// What the app tracks around its documents: reading progress, and what the person has seen.

const progressKey = (key: string) => `jinshu-showcase:progress:${key}`;
const progress: Record<string, JinshuProgress> = {};
/** The revision each document was at when the person last had it open. */
const seenRevision: Record<string, number> = {};

/** Courses' reading progress: the library shows how far each is read. */
const readingProgress: JinshuProgressStore = {
  async load(key) {
    if (!progress[key]) {
      const stored = await lx.storage.get(progressKey(key));
      if (stored) progress[key] = stored as unknown as JinshuProgress;
    }
    return progress[key];
  },
  save(key, next) {
    progress[key] = next;
    void lx.storage.set(progressKey(key), next as never);
    notifyLibrary();
  },
};

export function markSeen(key: string): void {
  const source = sources.peek(key);
  if (source) seenRevision[key] = source.getState().revision;
  notifyLibrary();
}

function readRatio(key: string, doc: JinshuDocument): number | undefined {
  const p = progress[key];
  if (!p?.position) return undefined;
  const at = doc.blocks.findIndex(b => b.id === p.position!.blockId);
  return at < 0 ? undefined : (at + 1) / doc.blocks.length;
}

/** The library's documents; local files are listed apart, as recent files. */
export function libraryRows(): DocRow[] {
  return docKeys().filter(key => !key.startsWith(FILE_PREFIX)).map(key => {
    const state = sources.peek(key)?.getState();
    const doc = state?.doc ?? catalogueDoc(key);
    const seen = seenRevision[key] ?? 0;
    return {
      key,
      title: documentTitle(doc) || key,
      kind: CATALOGUE[key].kind,
      format: formatOf(key),
      autoSave: formatOf(key) === 'markdown',
      blocks: doc.blocks.length,
      saveStatus: state?.saveStatus ?? 'saved',
      suggestions: state?.waiting.filter(item => item.kind === 'suggestion').length ?? 0,
      saveRequest: state?.waiting.some(item => item.kind === 'save-request') ?? false,
      agentChanged: (state?.history ?? []).some(h => h.origin.kind === 'agent' && !h.undone && h.revision > seen),
      readRatio: readRatio(key, doc),
    };
  });
}

const libraryListeners = new Set<() => void>();
function notifyLibrary(): void {
  for (const fn of libraryListeners) fn();
}

/** Every document, opened once at launch so the library shows live state. */
const opened = Promise.all(docKeys().map(key => sources.open(key))).then(all => {
  for (const source of all) source?.subscribe(() => notifyLibrary());
  return all;
});

export function watchLibrary(fn: () => void): () => void {
  libraryListeners.add(fn);
  void opened.then(fn);
  return () => libraryListeners.delete(fn);
}

export async function openSource(key: string): Promise<JinshuSource | null> {
  await opened;
  return sources.open(key);
}


// ---------------------------------------------------------------------------------------------
// The agent drill. An outside agent is not part of Jinshu or of this app: in a real host it reaches
// the tools registered at launch. Here each scenario makes the calls a model would, and logs them.

const AGENT = { appId: 'demo-host', name: '宿主' };
let runs: RunLog[] = [];
let runSeq = 0;
const lastRevision: Record<string, number> = {};
const runListeners = new Set<(runs: readonly RunLog[]) => void>();

export function watchRuns(fn: (runs: readonly RunLog[]) => void): () => void {
  runListeners.add(fn);
  fn(runs);
  return () => runListeners.delete(fn);
}

function publish(): void {
  for (const fn of runListeners) fn(runs);
}

export function clearRuns(): void {
  runs = runs.filter(r => r.status === 'running');
  publish();
}

const pause = (ms: number) => new Promise<void>(resolve => setTimeout(() => resolve(), ms));
const MAX_RESULT = 2400;

function show(value: unknown): string {
  if (value === undefined) return '';
  // A read's markup is the point: print it as text, the rest as JSON beside it.
  if (value && typeof value === 'object' && 'view' in value) {
    const { view, ...rest } = value as { view: string };
    const tail = JSON.stringify(rest);
    return clip(`${view}\n\n${tail}`);
  }
  return clip(JSON.stringify(value, null, 1));
}

const clip = (text: string) => (text.length > MAX_RESULT ? `${text.slice(0, MAX_RESULT)}\n…（共 ${text.length} 字）` : text);

/** What a tool answers, or the host where it did not run one. */
type CallResult = JinshuToolResult | { readonly status: 'error'; readonly code: 'NO_TOOL' | 'DENIED'; readonly message: string };

class Run {
  private log: RunLog;
  constructor(scenario: ScenarioId, doc: string) {
    this.log = { id: `r${++runSeq}`, scenario, doc, calls: [], status: 'running' };
    runs = [...runs, this.log].slice(-12);
    publish();
  }
  private set(patch: Partial<RunLog>) {
    const id = this.log.id;
    this.log = { ...this.log, ...patch };
    runs = runs.map(r => (r.id === id ? this.log : r));
    publish();
  }
  private push(call: CallLog): number {
    this.set({ calls: [...this.log.calls, call] });
    return this.log.calls.length - 1;
  }
  private patch(at: number, call: Partial<CallLog>) {
    this.set({ calls: this.log.calls.map((c, i) => (i === at ? { ...c, ...call } : c)) });
  }
  /** One tool call, exactly as a host would make it. */
  async tool(name: string, args: Record<string, unknown>, isAllowed?: boolean): Promise<CallResult> {
    const at = this.push({ name, args: JSON.stringify(args), status: 'running' });
    const result = await hostCall(name, args, isAllowed);
    this.patch(at, {
      status: result.status,
      result: result.status === 'error' ? `${result.code}: ${result.message}` : result.status === 'pending-review' ? show({ summary: result.summary, ...((result.data as object) ?? {}) }) : show(result.data),
    });
    return result;
  }
  /** A call into the app's own Logic API, logged the same way. */
  app(name: string, args: string, result?: unknown): number {
    return this.push({ name, args, status: 'ok', result: show(result) });
  }
  appResult(at: number, result: unknown, status: CallLog['status'] = 'ok') {
    this.patch(at, { result: show(result), status });
  }
  done(outcome: string, page?: { page: string; title: string }) {
    this.set({ status: 'done', outcome, ...(page ? { page: page.page, pageTitle: page.title } : {}) });
  }
  fail(outcome: string) {
    this.set({ status: 'failed', outcome });
  }
}

const CALL_BASE = { caller: AGENT, conversation: 'drill', agent: '模拟 Agent', language: 'zh-CN' } as const;

/**
 * What a host does with an agent's call: find the tool the app registered, ask the tool what the call
 * would do, and show the person a consent card for a change before running it.
 */
async function hostCall(name: string, args: Record<string, unknown>, isAllowed = false): Promise<CallResult> {
  const tool = agentTools.find(t => t.name === name);
  if (!tool) return { status: 'error', code: 'NO_TOOL', message: `No tool "${name}".` };
  const call: JinshuToolCall = { ...CALL_BASE, signal: new AbortController().signal };
  const assessed = await tool.assess(args, call);
  if (assessed.effect !== 'read' && !isAllowed && !(await isAgreed(assessed.summary))) return { status: 'error', code: 'DENIED', message: 'The person declined this change.' };
  return tool.run(args, call);
}

const isAgreed = (message: string) => lx.ui.confirm('允许模拟 Agent 修改文档？', { message, confirmText: '允许', cancelText: '不允许' });

const failure = (result: CallResult) =>
  result.status === 'error'
    ? result.code === 'DENIED'
      ? '你没有允许，文档没有变。'
      : result.code === 'STOPPED'
        ? '你停止了 Agent；它要重新读取文档才能再改。'
        : `没有改成：${result.message.split('\n')[0]}`
    : '';

/** An agent changes only what it has read: all of the document, in as many parts as it comes. */
async function readAll(run: Run, doc: string): Promise<void> {
  for (let from: string | undefined; ; ) {
    const read = await run.tool('jinshu_read', { key: doc, ...(from === undefined ? {} : { range: { from } }) });
    if (read.status !== 'ok') return;
    const { revision, next } = read.data as { revision: number; next?: string };
    lastRevision[doc] = revision;
    if (next === undefined) return;
    from = next;
  }
}

// A model would pick the place from the markup it read; the drill picks the first fitting clause.
function clauseIn(key: string, blockId?: string): { id: string; find: string } | null {
  const doc = sources.peek(key)?.getState().doc;
  for (const block of doc?.blocks ?? []) {
    if (blockId ? block.id !== blockId : block.type !== 'paragraph') continue;
    if (!('runs' in block) || !Array.isArray(block.runs)) continue;
    const text = plainText(block.runs as never);
    const clause = text.split(/[，。；：！？]/)[0];
    if (clause.length >= 2 && clause.length <= 30) return { id: block.id, find: clause };
    if (blockId && text.length >= 2) return { id: block.id, find: text.slice(0, 12) };
  }
  return null;
}

// Common miswritings and their fixes; the JSON fixtures each carry one for the typo task to find.
const TYPOS: readonly (readonly [wrong: string, right: string])[] = [
  ['在按快门', '再按快门'],
  ['受权', '授权'],
  ['不要题', '不要提'],
  ['部份', '部分'],
  ['以经', '已经'],
  ['做为', '作为'],
];

type TopBlock = { readonly id: string; readonly type: string; readonly level?: number; readonly tone?: string };

function topBlocks(key: string): readonly TopBlock[] {
  return (sources.peek(key)?.getState().doc.blocks ?? []) as readonly TopBlock[];
}

/** The document's sections: each level-2 heading and the top-level blocks up to the next one. */
function sectionsOf(key: string): { readonly heading: string; readonly ids: readonly string[] }[] {
  const sections: { heading: string; ids: string[] }[] = [];
  for (const block of topBlocks(key)) {
    if (block.type === 'heading' && block.level === 2) sections.push({ heading: block.id, ids: [block.id] });
    else sections[sections.length - 1]?.ids.push(block.id);
  }
  return sections;
}

/** The canned tasks: what a person might ask a host agent, done with the calls a model would make. */
async function task(scenario: ScenarioId, doc: string, run: Run): Promise<boolean> {
  if (scenario === 'typos') {
    await readAll(run, doc);
    const ops: { op: 'edit'; id: string; find: string; replace: string; all: true }[] = [];
    walkBlocks(sources.peek(doc)?.getState().doc.blocks ?? [], block => {
      if (!('runs' in block) || !Array.isArray(block.runs)) return;
      const text = plainText(block.runs as never);
      for (const [wrong, right] of TYPOS) if (text.includes(wrong)) ops.push({ op: 'edit', id: block.id, find: wrong, replace: right, all: true });
    });
    if (ops.length === 0) {
      run.done('通读了一遍，没有找到错别字。');
      return true;
    }
    const result = await run.tool('jinshu_edit', { key: doc, mode: 'suggest', note: `改正 ${ops.length} 处错别字`, ops });
    if (result.status === 'error') run.fail(failure(result));
    else run.done(`找到 ${ops.length} 处错别字，作为建议留在原处；在编辑模式里接受或拒绝。`);
    return true;
  }

  if (scenario === 'section') {
    await readAll(run, doc);
    const current = sources.peek(doc)?.getState().doc;
    const titles = current ? extractOutline(current).filter(item => item.level === 2).map(item => item.label) : [];
    const named = titles.length > 6 ? `${titles.slice(0, 6).join('；')}等 ${titles.length} 节` : titles.join('；');
    const recap = titles.length > 0 ? `这篇讲了：${named}。` : '这篇的要点已经写在正文里。';
    const result = await run.tool('jinshu_edit', {
      key: doc,
      mode: 'direct',
      note: '加一节小结',
      ops: [{ op: 'insert', at: { end: 'doc' }, markup: `<h2>小结</h2><p>${recap}</p>` }],
    });
    if (result.status === 'error') run.fail(failure(result));
    else run.done('小结写在文末，带着改动标记；不合适就在编辑模式里撤销这次修改。');
    return true;
  }

  if (scenario === 'restructure') {
    const sections = sectionsOf(doc);
    if (sections.length < 2) {
      run.fail('这篇不到两节，没有可调整的结构。');
      return true;
    }
    await readAll(run, doc);
    const [previous, last] = sections.slice(-2);
    const result = await run.tool('jinshu_edit', {
      key: doc,
      mode: 'direct',
      note: '最后一节提前',
      ops: last.ids.map(id => ({ op: 'move', id, to: { before: previous.heading } })),
    });
    if (result.status === 'error') run.fail(failure(result));
    else run.done('最后一节移到了上一节前面，整批一次撤销。');
    return true;
  }

  if (scenario === 'attributes') {
    const callout = topBlocks(doc).find(b => b.type === 'callout');
    if (!callout) {
      run.fail('这篇没有提示框。');
      return true;
    }
    await readAll(run, doc);
    const tone = callout.tone === 'warning' ? 'info' : 'warning';
    const result = await run.tool('jinshu_edit', { key: doc, mode: 'direct', note: '改提示框样式', ops: [{ op: 'update', id: callout.id, attributes: { tone } }] });
    if (result.status === 'error') run.fail(failure(result));
    else run.done(`提示框改成了「${tone === 'warning' ? '警告' : '说明'}」样式，文字没有动。`);
    return true;
  }
  return false;
}

export async function runScenario(scenario: ScenarioId, doc: string): Promise<void> {
  const run = new Run(scenario, doc);
  try {
    await drill(scenario, doc, run);
  } catch (error) {
    run.fail(`出错：${String(error)}`);
  }
}

async function drill(scenario: ScenarioId, doc: string, run: Run): Promise<void> {
  if (await task(scenario, doc, run)) return;
  if (scenario === 'read') {
    const result = await run.tool('jinshu_read', { key: doc });
    if (result.status !== 'ok') return run.fail(failure(result));
    lastRevision[doc] = (result.data as { revision: number }).revision;
    return run.done('这就是模型拿到的全部上下文：结构、块 id 和文字，没有排版细节。');
  }

  if (scenario === 'suggest') {
    await readAll(run, doc);
    const target = clauseIn(doc);
    if (!target) return run.fail('这篇没有适合改写的短句。');
    const result = await run.tool('jinshu_edit', {
      key: doc,
      mode: 'suggest',
      note: '加粗要点',
      ops: [{ op: 'edit', id: target.id, find: target.find, replace: `<b>${target.find}</b>` }],
    });
    if (result.status === 'error') return run.fail(failure(result));
    return run.done(`建议把「${target.find}」加粗。正文没有变，建议在编辑模式里等你决定。`);
  }

  if (scenario === 'direct') {
    await readAll(run, doc);
    const first = sources.peek(doc)?.getState().doc.blocks[0];
    const result = await run.tool('jinshu_edit', {
      key: doc,
      mode: 'direct',
      note: '补一段摘要',
      ops: [
        {
          op: 'insert',
          at: first ? { after: first.id } : { end: 'doc' },
          markup: '<callout tone="info"><title>摘要</title><p>先读第二节的表格，再回到第一节的示例，理解会快很多。</p></callout>',
        },
      ],
    });
    if (result.status === 'error') return run.fail(failure(result));
    return run.done('摘要已写进草稿，标记在开头。觉得不合适，在编辑模式里撤销这次修改；用「等你的决定」看 Agent 收到什么。');
  }

  if (scenario === 'focus') {
    const opened = sources.peek(doc)?.getState().doc;
    // Asked before, so no card comes up over the words being typed.
    if (!(await isAgreed('接下来你在写的那一段'))) return run.fail('你没有允许，文档没有变。');
    const focused = () => sources.peek(doc)?.getState().focusIds[0];
    const isTyping = () => focused() !== undefined && sources.peek(doc)?.getState().doc !== opened;
    for (let waits = 0; waits < 80 && !isTyping(); waits++) await pause(250);
    if (!isTyping()) return run.fail('没有等到你写字：运行后在「编辑」里点进一段文字，写几个字。');
    let result: Awaited<ReturnType<Run['tool']>>;
    // Words typed on after it read are refused as changed since: it reads again, as a model does.
    for (let tries = 1; ; tries++) {
      await readAll(run, doc);
      const target = clauseIn(doc, focused());
      if (!target) return run.fail('这一段还太短：写几个字再试。');
      result = await run.tool('jinshu_edit', {
        key: doc,
        mode: 'direct',
        note: '加粗要点',
        ops: [{ op: 'edit', id: target.id, find: target.find, replace: `<b>${target.find}</b>` }],
      }, true);
      if (result.status !== 'error' || result.code !== 'CHANGED_SINCE' || tries === 3) break;
    }
    if (result.status === 'error') return run.fail(failure(result));
    return run.done('Agent 要求直接修改，但这一段你正在写：锦书把它改成了建议，你的输入没有被打断。');
  }

  if (scenario === 'save') {
    const result = await run.tool('jinshu_save', { key: doc, summary: '整理完成' });
    if (result.status === 'error') return run.fail(failure(result));
    if (result.status === 'pending-review') return run.done('保存请求在文档里等你确认；确认前服务器上的版本不变。');
    return run.done('已保存。');
  }

  if (scenario === 'elsewhere') {
    const list = await run.tool('jinshu_list', {});
    const rows = list.status === 'ok' ? (list.data as { documents: { key: string; title: string; onScreen?: boolean }[] }).documents : [];
    const target = rows.find(row => row.key !== doc && !row.onScreen && row.key !== LONG_KEY) ?? rows.find(row => row.key !== doc);
    if (!target) return run.fail('没有别的文档。');
    await readAll(run, target.key);
    const result = await run.tool('jinshu_edit', {
      doc: target.key,
      mode: 'direct',
      note: '补记',
      ops: [{ op: 'insert', at: { end: 'doc' }, markup: '<p>补记：下次讨论前，请各自把意见写在对应段落下面。</p>' }],
    });
    if (result.status === 'error') return run.fail(failure(result));
    const page = (result.data as { page?: string }).page ?? pageOf(target.key);
    return run.done(`《${target.title}》没有打开，改动进了它的草稿；文档库里它带着「助手改过」。打开时直接落在改动处。`, { page, title: target.title });
  }

  if (scenario === 'outcomes') {
    const since = lastRevision[doc] ?? 1;
    const result = await run.tool('jinshu_read', { key: doc, since, waitMs: 20_000, outline: true });
    if (result.status !== 'ok') return run.fail(failure(result));
    const data = result.data as { revision: number; reviews: { kind: string; outcome?: string }[]; suggestionIds: string[]; saveRequest: boolean };
    lastRevision[doc] = data.revision;
    const accepted = data.reviews.filter(r => r.kind === 'suggestion' && r.outcome === 'accepted').length;
    const rejected = data.reviews.filter(r => r.kind === 'suggestion' && r.outcome === 'rejected').length;
    const undone = data.reviews.filter(r => r.kind === 'undone').length - data.reviews.filter(r => r.kind === 'redone').length;
    const saved = data.reviews.find(r => r.kind === 'save');
    const facts = [
      accepted > 0 ? `接受了 ${accepted} 条建议` : '',
      rejected > 0 ? `拒绝了 ${rejected} 条` : '',
      undone > 0 ? `撤销了 ${undone} 次直接修改` : '',
      saved?.outcome ? { saved: '保存了文档', declined: '拒绝了保存', failed: '同意了保存，但服务器没有存下' }[saved.outcome as SaveRequestOutcome] : '',
    ].filter(Boolean);
    const waiting = data.suggestionIds.length + (data.saveRequest ? 1 : 0);
    if (facts.length === 0) return run.done(waiting > 0 ? `20 秒内没有新决定，还有 ${waiting} 项在等你。` : '20 秒内没有新决定。');
    return run.done(`Agent 收到：你${facts.join('，')}。它据此决定下一步，不会把撤销的内容改回去。`);
  }

  const source = await sources.open(doc);
  if (!source) return run.fail('文档打不开。');

  if (scenario === 'stream') {
    const parts = [
      '<h2>小结</h2>',
      '<p>光的方向决定质感，色温决定情绪。</p>',
      '<p>出门前查好时间，到了现场先看影子。</p>',
      '<p>回来对照这一课的表格，挑出最满意的一张。</p>',
    ];
    const at = run.app('source.stream', "{ at: { end: 'doc' }, mode: 'direct' }");
    const stream = source.agent({ id: 'demo-app-model', label: '应用的模型' }).stream({ at: { end: 'doc' }, mode: 'direct' });
    for (const part of parts) {
      for (let i = 0; i < part.length; i += 6) {
        stream.push(part.slice(i, i + 6));
        await pause(60);
        if (!source.getState().activities.some(a => a.streamId === stream.streamId)) {
          run.appResult(at, { aborted: true }, 'error');
          return run.done('你停止了写入；已经写出来的部分作为一条建议等你决定。');
        }
      }
    }
    const finished = stream.finish();
    run.appResult(at, finished);
    return run.done('四块逐块出现在文末，每块写完才定型；写的时候页面上有停止按钮。');
  }

  // conflict
  if (source.getState().saveStatus === 'saved') return run.fail('草稿和服务器一致，没有可保存的：先改点什么，再运行。');
  conflictNext[doc] = true;
  const at = run.app('source.save', '()');
  const result = await source.save();
  run.appResult(at, result, result.status === 'saved' ? 'ok' : 'error');
  if (result.status !== 'conflict') return run.fail('这次没有遇到冲突。');
  return run.done('同事先保存了一版，你的改动没有写上去，都还在草稿里：在编辑模式里对照两边，决定留哪一版。');
}

/** Opens a document's page from a tool result's `page` (`doc?doc=…&mode=…&at=…`). */
export async function openAgentPage(page: string): Promise<void> {
  const query = new Map(page.slice(page.indexOf('?') + 1).split('&').map(pair => pair.split('=') as [string, string]));
  const doc = query.get('doc');
  if (!doc) return;
  await lx.nav.go({ page: 'doc', params: { doc, mode: query.get('mode') || undefined, at: query.get('at') || undefined } });
}
