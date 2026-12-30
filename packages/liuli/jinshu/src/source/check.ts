/** What the app gives a source, checked where it comes in: a slip here would otherwise lose work without a word. */
import { inlineKind } from '../schema/helpers.ts';
import type { JinshuDocument, Problem } from '../schema/types.ts';
import { visitBlocks } from '../schema/visit.ts';
import type { BeforeApplyResult, JinshuSourceOptions, LoadResult, PickResult, SaveAnswer, SaveAsAnswer, VersionResult } from './types.ts';

// Neither a page's nor Node's types come with this package.
declare const console: { error(...words: unknown[]): void };

/** The app's developer reads this in the log, while the person sees a plain sentence. */
export const report = (what: string, error: unknown): void => console.error(`Jinshu: ${what}`, error);

export const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);

/** Whether `value` has the shape of a document; `checkDocument` says whether it is a good one. */
export const isDocument = (value: unknown): value is JinshuDocument => isObject(value) && Array.isArray(value.blocks);

/** The code of an error for a stored file that is here and cannot be read as a document. */
export const UNREADABLE = 'E_INVALID_DATA';

export const kindOf = (value: unknown) => (value === null ? 'null' : Array.isArray(value) ? 'an array' : typeof value === 'object' ? 'an object' : value === undefined ? 'nothing' : `a ${typeof value}`);
const listOf = (names: readonly string[]) => names.join(', ');

/** Refuses what `known` does not list, by name. */
export function checkNames(what: string, given: object, known: Readonly<Record<string, true>>): void {
  const wrong = Object.keys(given).find(name => !Object.prototype.hasOwnProperty.call(known, name));
  if (wrong !== undefined) throw new TypeError(`Jinshu: ${what} has no option "${wrong}". It takes ${listOf(Object.keys(known))}.`);
}

const OPTIONS: Readonly<Record<keyof JinshuSourceOptions, true>> = {
  load: true, save: true, remove: true, saveMode: true, saveAs: true, getVersion: true, storage: true, progress: true, format: true, label: true, registry: true, media: true, template: true, agentSave: true, largeAgentEdits: true, beforeApply: true, validateBatch: true,
  filePolicy: true, allowedSrcSchemes: true, allowedLxApps: true,
};
const FUNCTIONS = ['load', 'save', 'remove', 'saveAs', 'getVersion', 'beforeApply', 'validateBatch'] as const;
const VALUES = { format: ['json', 'markdown'], saveMode: ['manual', 'auto'], agentSave: ['confirm', 'allow', 'deny'], largeAgentEdits: ['suggest', 'direct'] } as const;

export function checkOptions({ key: _key, ...options }: JinshuSourceOptions & { readonly key: string }): void {
  checkNames('a source', options, OPTIONS);
  for (const name of FUNCTIONS) {
    if (options[name] !== undefined && typeof options[name] !== 'function') throw new TypeError(`Jinshu: \`${name}\` is a function, not ${kindOf(options[name])}.`);
  }
  for (const [name, values] of Object.entries(VALUES)) {
    const value = options[name as keyof typeof VALUES];
    if (value !== undefined && !(values as readonly string[]).includes(value)) {
      const all = values.map(each => `'${each}'`);
      throw new TypeError(`Jinshu: \`${name}\` is ${listOf(all.slice(0, -1))} or ${all[all.length - 1]}, not ${JSON.stringify(value)}.`);
    }
  }
  if (options.template && options.format === 'markdown') throw new TypeError('Jinshu: `template` needs a document of `format: \'json\'`: its slots name blocks by id, and a Markdown file keeps none.');
  if (options.saveMode === 'auto' && !options.save) throw new TypeError("Jinshu: `saveMode: 'auto'` needs a `save` to call.");
}

const LOAD_ANSWERS = 'Jinshu: `load` must answer { doc, version } or { text, version }, with an empty `text` for a new document, or null or { missing } when there is none';

/** An empty document saved over a stored one is the worst answer to a slip. */
export function checkLoaded(answer: unknown): LoadResult {
  if (answer === null) throw Object.assign(new Error('The store has no such document.'), { code: 'E_NOT_FOUND' });
  const wrong = (why: string) => new TypeError(`${LOAD_ANSWERS}; ${why}.`);
  if (!isObject(answer)) throw wrong(`it answered ${kindOf(answer)}`);
  if (isMissingReason(answer.missing)) throw Object.assign(new Error('The stored document cannot be reached.'), { code: 'E_NOT_FOUND', ...(answer.missing === 'access-revoked' ? { reason: 'accessRevoked' } : {}) });
  const { doc, text, version, readOnly } = answer;
  if (doc === undefined && text === undefined) throw wrong(`it answered an object with ${Object.keys(answer).length > 0 ? listOf(Object.keys(answer)) : 'nothing in it'}`);
  if (text !== undefined ? typeof text !== 'string' : !isDocument(doc)) {
    throw wrong(text !== undefined ? `\`text\` was ${kindOf(text)}` : typeof doc === 'string' ? '`doc` was a string, which goes in `text`' : '`doc` was no document, { version, blocks }');
  }
  if (typeof version !== 'string') throw wrong(`\`version\` was ${kindOf(version)}, not a string`);
  if (version === '' && text !== '') throw wrong(`\`version\` was empty beside a document. ${NO_VERSION}`);
  if (readOnly !== undefined && typeof readOnly !== 'boolean') throw wrong(`\`readOnly\` was ${kindOf(readOnly)}, not a boolean`);
  return answer as unknown as LoadResult;
}

/** What an empty version would do. */
const NO_VERSION = 'Without one nobody could tell that somebody else saved meanwhile, and each would write over the other: take what the store gives, such as an `ETag`, or a hash of the text';
const SAVE_ANSWERS = "Jinshu: `save` must answer { status: 'saved', version }, { status: 'conflict' }, { status: 'missing' } or { status: 'failed', error }, with versions as strings. A conflict without a `load` to read the stored document with needs `remoteVersion` and `remoteDoc` or `remoteText`.";

const isMissingReason = (value: unknown) => value === 'not-found' || value === 'access-revoked';
const failedWith = (answer: Record<string, unknown>, none: string) =>
  ({ status: 'failed' as const, error: typeof answer.error === 'string' ? answer.error : none, ...(typeof answer.notice === 'string' ? { notice: answer.notice } : {}) });

/** `conflict` alone leaves the stored document to be read with `load`. */
export function checkSaved(answer: unknown, canLoad: boolean): SaveAnswer {
  const given = isObject(answer) ? answer : {};
  const { status, version, remoteVersion, remoteDoc, remoteText, reason } = given;
  if ((status === 'saved' && version === '') || (status === 'conflict' && remoteVersion === '')) throw new TypeError(`Jinshu: \`save\` answered an empty version. ${NO_VERSION}.`);
  if (status === 'saved' && typeof version === 'string') return answer as SaveAnswer;
  if (status === 'conflict') {
    if (typeof remoteVersion === 'string' && (remoteDoc === undefined ? typeof remoteText === 'string' : isDocument(remoteDoc))) return answer as SaveAnswer;
    if (canLoad && remoteVersion === undefined && remoteDoc === undefined && remoteText === undefined) return { status };
  }
  if (status === 'missing' && (reason === undefined || isMissingReason(reason))) return answer as SaveAnswer;
  if (status === 'failed') return failedWith(given, 'The document was not saved.');
  throw new TypeError(SAVE_ANSWERS);
}

export function checkVersion(answer: unknown): VersionResult {
  if (isObject(answer) && (answer.missing === undefined ? typeof answer.version === 'string' : isMissingReason(answer.missing))) return answer as unknown as VersionResult;
  throw new TypeError("Jinshu: `getVersion` must answer { version }, a string, or { missing: 'not-found' } or { missing: 'access-revoked' }.");
}

export function checkCopied(answer: unknown): SaveAsAnswer {
  if (isObject(answer)) {
    if (answer.status === 'saved' || answer.status === 'canceled') return { status: answer.status };
    if (answer.status === 'failed') return failedWith(answer, 'The copy was not written.');
  }
  throw new TypeError("Jinshu: `saveAs` must answer { status: 'saved' }, { status: 'canceled' } when the person gave up, or { status: 'failed', error }.");
}

export function checkPicked(answer: unknown): PickResult | null {
  if (answer === null || answer === undefined) return null;
  if (isObject(answer) && (typeof answer.src === 'string' || (isObject(answer.file) && typeof answer.file.path === 'string'))) return answer as unknown as PickResult;
  throw new TypeError('Jinshu: `media.pick` must answer { file }, as `lx.pick` returns one, { src }, or null when the person gave up.');
}

/** Without its `src` the block would keep a path that lasts one session. */
export function checkUploaded<T>(answer: T): T {
  if (isObject(answer) && typeof answer.src === 'string') return answer;
  throw new TypeError('Jinshu: `media.upload` must answer { src }, where the uploaded file is.');
}

/** An id that is not there would mean more than was asked for: the last step in place of one, all in place of a part. */
export function checkId(what: string, id: unknown, instead: string): asserts id is string {
  if (typeof id !== 'string' || id === '') throw new TypeError(`Jinshu: \`${what}\` was given ${id === '' ? 'an empty text' : kindOf(id)} where an id belongs. ${instead}`);
}

/** A slip in the option's name would be taken for a no. */
export function checkFlag(what: string, options: unknown, name: string): void {
  if (options === undefined) return;
  if (!isObject(options)) throw new TypeError(`Jinshu: \`${what}\` takes { ${name}: true } or nothing, not ${kindOf(options)}.`);
  checkNames(`\`${what}\``, options, { [name]: true });
  if (options[name] !== undefined && typeof options[name] !== 'boolean') throw new TypeError(`Jinshu: \`${name}\` is true or false, not ${kindOf(options[name])}.`);
}

/** Without its revision an edit would go in over whatever changed since. */
export function checkBase(base: unknown): void {
  if (typeof base !== 'number') throw new TypeError(`Jinshu: \`base\` is the \`revision\` the edit was made for, not ${kindOf(base)}. Leave it out for an edit of the document as it is now.`);
}

export function checkSince(since: unknown): void {
  if (typeof since !== 'number') throw new TypeError(`Jinshu: \`waitForChange\` takes the \`revision\` that was read last, not ${kindOf(since)}.`);
}

export function checkRead(options: unknown): void {
  if (options === undefined) return;
  if (!isObject(options)) throw new TypeError(`Jinshu: \`read\` takes { since }, { range }, { search }, { outline } or nothing, not ${kindOf(options)}.`);
  checkNames('`read`', options, { since: true, range: true, search: true, outline: true });
}

export function checkAnswer(what: string, id: unknown, answer: unknown, answers: readonly string[]): void {
  if (typeof id === 'string' && answers.includes(answer as string)) return;
  throw new TypeError(`Jinshu: \`${what}\` takes the \`id\` of what waits in \`state.waiting\` and ${answers.map(each => `'${each}'`).join(' or ')}; it got ${typeof id === 'string' ? JSON.stringify(answer) : `${kindOf(id)} for the id`}.`);
}

export function checkActor(by: unknown): void {
  if (by !== undefined && by !== 'app' && by !== 'person') throw new TypeError(`Jinshu: the \`by\` of \`apply\` is 'app' or 'person', not ${JSON.stringify(by)}; an agent edits through \`agent({ id, label })\`.`);
}

export function checkAgent(who: unknown): void {
  if (!isObject(who) || typeof who.id !== 'string' || who.id === '' || (who.label !== undefined && typeof who.label !== 'string')) throw new TypeError("Jinshu: `agent` takes who it is: agent({ id: 'assistant', label: 'Assistant' }).");
  checkNames('`agent`', who, { id: true, label: true });
}

export function checkAnswerAll(given: readonly unknown[]): void {
  if (given.length === 1 && (given[0] === 'accept' || given[0] === 'reject')) return;
  throw new TypeError(`Jinshu: \`answerAllSuggestions\` takes 'accept' or 'reject' and nothing else; it got ${given.map(each => JSON.stringify(each) ?? 'nothing').join(' and ') || 'nothing'}. For one of them there is \`answerSuggestion(id, answer)\`.`);
}

export function checkOnly(options: unknown): readonly string[] {
  const form = "answerSuggestion(id, 'accept', { only: [change.id] })";
  const whole = 'Leave the options out to answer all of the suggestion.';
  if (!isObject(options)) throw new TypeError(`Jinshu: \`answerSuggestion\` was given ${kindOf(options)} as its options, which are { only }: ${form}. ${whole}`);
  checkNames('`answerSuggestion`', options, { only: true });
  const { only } = options;
  if (!Array.isArray(only) || !only.every(id => typeof id === 'string')) throw new TypeError(`Jinshu: \`only\` lists changes of the suggestion by their \`id\`: ${form}. ${whole}`);
  return only as string[];
}

/** What cannot be read as an answer lets nothing in. */
export function checkDecision(answer: unknown): BeforeApplyResult {
  if (isObject(answer) && (answer.accept === true ? answer.ops === undefined || Array.isArray(answer.ops) : answer.accept === false && typeof answer.message === 'string')) return answer as unknown as BeforeApplyResult;
  const message = '`beforeApply` must answer { accept: true }, with the `ops` to put in its place if any, or { accept: false, message }, so the edit was refused.';
  report(message, answer);
  return { accept: false, message };
}

const POSITION = "{ after: id }, { before: id }, { start: 'doc' } or { end: 'doc' }";

export function checkPosition(what: string, at: unknown): void {
  const value = isObject(at) ? at.after ?? at.before ?? at.start ?? at.end : undefined;
  if (typeof value !== 'string') throw new TypeError(`Jinshu: the \`at\` of \`${what}\` is ${POSITION}, not ${typeof at === 'string' ? JSON.stringify(at) : kindOf(at)}.`);
}

export function checkEdit(what: string, ops: unknown, options: unknown, known: Readonly<Record<string, true>>): void {
  if (!Array.isArray(ops)) throw new TypeError(`Jinshu: \`${what}\` takes a list of ops, such as [{ op: 'delete', id: 'p1' }], not ${kindOf(ops)}.`);
  if (!isObject(options)) throw new TypeError(`Jinshu: \`${what}\` takes its options as an object, not ${kindOf(options)}.`);
  checkNames(`\`${what}\``, options, known);
}

export function checkMode(what: string, mode: unknown): void {
  if (mode !== undefined && mode !== 'suggest' && mode !== 'direct') throw new TypeError(`Jinshu: the \`mode\` of \`${what}\` is 'suggest' or 'direct', not ${JSON.stringify(mode)}.`);
}

/** What loading `stored` as `loaded` had to leave out. */
export function loadLosses(stored: JinshuDocument, loaded: JinshuDocument): Problem[] {
  const listed = (doc: JinshuDocument) => {
    const blocks: Record<string, unknown>[] = [];
    if (isObject(doc) && Array.isArray(doc.blocks)) visitBlocks(doc.blocks, { block: block => void blocks.push(block) });
    return blocks;
  };
  const now = listed(loaded);
  const inCode = (Array.isArray(stored.blocks) ? stored.blocks : []).flatMap((block, i): Problem[] => {
    let isMarked = false;
    visitBlocks([block], { inlines: list => void (isMarked ||= list.some(run => isObject(run) && run.code === true && (run.highlight !== undefined || run.script !== undefined))) });
    return isMarked ? [{ code: 'INVALID', severity: 'warning', id: loaded.blocks[i].id, message: 'Inline code has no highlight or sub/superscript: those of its code were left out.' }] : [];
  });
  const inBlocks = listed(stored).flatMap((block, i) => {
    const say = (message: string): Problem => ({ code: 'INVALID', severity: 'warning', ...(typeof now[i]?.id === 'string' ? { id: now[i].id as string } : {}), message });
    if (block.type === 'heading' && Array.isArray(block.runs) && block.runs.some(item => inlineKind(item) === 'break')) return [say('A heading is one line: its line breaks were read as spaces.')];
    if (block.type === 'list' && block.style !== 'task' && Array.isArray(block.items) && block.items.some(item => isObject(item) && item.checked === true)) return [say('Only a task list has checked items: the marks of this one were left out.')];
    return [];
  });
  return [...inBlocks, ...inCode];
}
