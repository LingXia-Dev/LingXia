import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'source-doc.mjs');
const TYPES = `
/** What the store answers.
 * - \`saved\`: it has it. */
export type SaveAnswer =
  | { readonly status: 'saved'; readonly version: string }
  /** The store has another version. */
  | { readonly status: 'conflict'; readonly remote?: never }
  | ({ readonly status: 'conflict'; /** Theirs. */ readonly remote: string } & Extra);
/** What else it says. */
export interface Extra { readonly more: number }
/** When it saves: \`manual\` when asked, \`auto\` by itself. */
export type NoteSaveMode = 'manual' | 'auto';
/** What is checked. */
export interface CheckOptions extends FormatOptions {
  /** Nothing of it is to be seen. Without it nothing happens. */
  readonly saveMode?: string;
  /** Its rules. Without them all is let in. */
  readonly rules?: Extra;
}
interface FormatOptions {
  /** How it is written. @default 'json' */
  readonly format?: string;
}
/** What a save is given. */
export interface SaveRequest extends SaveAsRequest { /** What it goes over. */ readonly baseVersion: string }
interface SaveAsRequest { /** The file. */ readonly text: string }
/** How a note is kept. */
export interface NoteSourceOptions extends CheckOptions {
  readonly key: string;
  /** Writes it. Without it nothing is saved. */
  readonly save?: (text: string) => Promise<SaveAnswer>;
  /** When. @default 'manual' */
  readonly saveMode?: NoteSaveMode;
}
/** Which one stays.
 * - \`mine\`: writes the draft over it.
 * - \`theirs\`: shows the stored one. */
export type ConflictAnswer = 'mine' | 'theirs';
/** What waits for the person. */
export type WaitingItem =
  /** Someone saved another version. \`answerConflict(id, …)\`; its text is \`remote\`. */
  | { readonly kind: 'conflict'; readonly id: string; readonly remote: string };
/** How it stands. */
export interface NoteSourceState { readonly text: string; /** Why saving failed. */ readonly saveError?: string; readonly waiting: readonly WaitingItem[] }
/** One note. */
export interface NoteSource {
  /** How it stands now. */
  getState(): NoteSourceState;
  /** Takes the last step back. */
  undo(): void;
  /** Takes that one back. */
  undo(id: string, options?: { /** Also what came later. @default false */ readonly all?: boolean }): void;
  /** Answers it. */
  answerConflict(id: string, answer: ConflictAnswer): void;
}
/** All notes. */
export interface NoteSources { /** The note. */ open(key: string): Promise<NoteSource | null> }
/** A note as an agent has it. */
export interface NoteAgent { /** Its words. */ read(): string }
/** A note for a page. */
export interface NotePageState { readonly text: string }
/** Makes them. */
export function createNoteSources(options: (key: string) => NoteSourceOptions): NoteSources { return options as never; }
`;
const made = [];
after(() => made.forEach(folder => rmSync(folder, { recursive: true, force: true })));

/** Runs it in a package of those types, as an app of the monorepo has one. */
function run(types, before = () => {}, ...args) {
  const root = mkdtempSync(join(tmpdir(), 'source-doc-'));
  made.push(root);
  mkdirSync(join(root, 'src/source'), { recursive: true });
  mkdirSync(join(root, 'docs'));
  writeFileSync(join(root, 'package.json'), JSON.stringify({ name: '@example/note' }));
  writeFileSync(join(root, 'tsconfig.json'), JSON.stringify({ compilerOptions: { target: 'ES2020', module: 'ESNext', moduleResolution: 'bundler', strict: true, types: [] }, include: ['src/**/*.ts'] }));
  writeFileSync(join(root, 'src/source/types.ts'), types);
  writeFileSync(join(root, 'src/source/index.ts'), "export * from './types';");
  before(root);
  const out = join(root, 'docs/source.md');
  const again = (...more) => spawnSync(process.execPath, [script, ...more], { cwd: root, encoding: 'utf8' });
  const { status, stderr } = again(...args);
  return { status, told: stderr.trim().split('\n').filter(Boolean), text: existsSync(out) ? readFileSync(out, 'utf8') : null, out, again };
}
const sectionOf = (text, title) => text.split(/\n(?=#{2,4} )/).find(each => each.startsWith(`${title}\n`)) ?? assert.fail(`no ${title}`);

test('each option, method, result and answer stands there with its words, and every link leads somewhere', () => {
  const { status, text, told } = run(TYPES);
  assert.deepEqual([status, told], [0, []]);
  assert.match(sectionOf(text, '### What the app gives'), /\| `key`, required \| `string` \|/);
  assert.match(sectionOf(text, '### What the app gives'), /\| `saveMode` \| \[`NoteSaveMode`\]\(#notesavemode\) \| When\. Default: `'manual'`\. \|/);
  assert.match(sectionOf(text, '### NoteSourceState'), /\| `saveError\?` \| `string` \| Why saving failed\. \|/);
  assert.match(sectionOf(text, '### NoteSourceState'), /\[`readonly WaitingItem\[\]`\]\(#what-waits\)/);
  assert.match(sectionOf(text, '### What waits'), /\| `conflict` \| Someone saved another version\. Its text is `remote`\. \| `remote: string` \| `answerConflict\(id, …\)` \| `mine`: writes the draft over it\. `theirs`: shows the stored one\. \|/);
  const undo = sectionOf(text, '#### undo');
  assert.ok(undo.indexOf('source.undo(): void') < undo.indexOf('Takes the last step back.') && undo.indexOf('Takes the last step back.') < undo.indexOf('source.undo(id: string'), 'each way to call it has its own words');
  assert.match(undo, /- `all`: Also what came later\. Default: `false`\./);
  const answer = sectionOf(text, '### SaveAnswer');
  assert.match(answer, /\| `saved` \| `version: string` \| It has it\. \|/);
  assert.match(answer, /\| `conflict` \|  \| The store has another version\. \|/);
  assert.match(answer, /\| `conflict` \| `remote: string`: Theirs\.<br>\[`Extra`\]\(#extra\) \|/);
  assert.match(sectionOf(text, '### NoteSaveMode'), /One of: `manual`, `auto`\./);
  const heads = new Set([...text.matchAll(/^#+ (.+)$/gm)].map(([, head]) => head.toLowerCase().replace(/[^\w\- ]/g, '').replace(/ /g, '-')));
  for (const [, to] of text.matchAll(/\]\(#([^)]+)\)/g)) assert.ok(heads.has(to), `nothing is called ${to}`);
});

test('what a type takes from another is there after its own, and its own in place of one of the same name', () => {
  const { text, told } = run(TYPES);
  assert.deepEqual(told, []);
  const rowsOf = title => [...sectionOf(text, title).matchAll(/^\| `(\w+)`/gm)].map(([, name]) => name);
  assert.deepEqual(rowsOf('### What the app gives'), ['key', 'save', 'saveMode', 'rules', 'format']);
  assert.match(sectionOf(text, '### What the app gives'), /\| `format` \| `string` \| How it is written\. Default: `'json'`\. \|/);
  assert.ok(!sectionOf(text, '### What the app gives').includes('Nothing of it is to be seen'));
  assert.deepEqual(rowsOf('### SaveRequest'), ['baseVersion', 'text']);
  // One of those that may be left out has to say what happens then, too.
  assert.ok(run(TYPES.replace(" @default 'json'", '')).told.some(line => line.includes('NoteSourceOptions.format may be left out')));
});

test('what a reader would have to guess fails, and nothing is written', () => {
  const { status, told, text } = run(TYPES
    .replace(' Without it nothing is saved.', '')
    .replace(' * - `theirs`: shows the stored one. */', ' */')
    .replace('/** Takes the last step back. */', '')
    .replace("answerConflict(id: string", "answerOther(id: string"));
  assert.equal(status, 1);
  assert.equal(text, null);
  for (const words of ['NoteSourceOptions.save may be left out', "ConflictAnswer: nothing says what 'theirs' means", 'source.undo has no comment', "nothing answers 'conflict'"]) assert.ok(told.some(line => line.includes(words)), `${words}: ${told.join('\n')}`);
});

test('`--check` writes nothing, and fails when the types say something else by now', () => {
  assert.equal(run(TYPES, () => {}, '--check').status, 1);
  const { out, again } = run(TYPES);
  assert.equal(again('--check').status, 0);
  writeFileSync(out, 'Something else');
  assert.deepEqual([again('--check').status, readFileSync(out, 'utf8')], [1, 'Something else']);
});
