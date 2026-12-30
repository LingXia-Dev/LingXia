import { documentTitle, exportAiSchema, newBlockId } from '../schema/internal.ts';
import { markupToBlocks, topIndexOf } from '../schema/markup.ts';
import type { JinshuDocument } from '../schema/types.ts';
import type { FilePolicy, JinshuOp, JinshuRegistry, Origin, Problem } from '../schema/types.ts';
import { logicText } from '../i18n/logicText.ts';
import type { JinshuTool, JinshuToolAssessment, JinshuToolCall, JinshuToolErrorCode, JinshuToolResult } from './agent.ts';
import { anySignal, timeoutSignal } from './signal.ts';
import { createReading, type Reading } from './reading.ts';
import { internals } from './internal.ts';
import { checkNames, isObject, kindOf, report } from './check.ts';
import type { JinshuSources } from './sources.ts';
import type { JinshuAgent, JinshuSource } from './types.ts';

/** A document as `jinshu_list` names it. */
export interface JinshuDocumentEntry {
  /** The key it is opened by. */
  readonly key: string;
  /** What the person calls it. */
  readonly title: string;
}

/** What `createJinshuTools` works with. */
export interface JinshuToolsOptions {
  /** The app's shared sources, the ones its pages show. */
  readonly documents: JinshuSources;
  /** Documents matching `query`; for an empty one, the app's choice of recent ones. */
  list(query: string): readonly JinshuDocumentEntry[] | Promise<readonly JinshuDocumentEntry[]>;
  /** Where a person opens the document; results carry it for the agent to offer. `at` is the top-level block that the change is about: give it to `openAt` there. Without it results carry no page. */
  pageOf?(key: string, at?: string): string | undefined;
  /** Use the sources' `registry` to describe custom blocks and inlines to the model. Without it the guide lists only built-in types. */
  readonly registry?: JinshuRegistry;
  /** The sources' `filePolicy`, which the tools then explain too. Without it they say that a file may be shown in the page. */
  readonly filePolicy?: FilePolicy;
}

type Args = Record<string, unknown>;

const LIST_LIMIT = 20;
const MARKDOWN_NOTE = 'This document is stored as Markdown. Its blocks are <p>, <h1> to <h4>, <quote>, <callout tone>, <list [style] [start]> with <li [checked]>, <code language>, <math>, <table headerRow> (its first row the header; optional align="start,end"), <divider/> and <image src alt/>; its inline tags <a>, <b>, <i>, <s>, <code>, <br/> and <math>. An edit with anything else is refused with FORMAT.';
const MAX_WAIT_MS = 25_000;
/** Conversations whose reading is remembered; one before that reads again. */
const MOST_KNOWN = 50;

/** The agent behind a call: one origin per conversation, so undo and stop reach only its own edits. */
function originOf(call: JinshuToolCall): Origin {
  return {
    kind: 'agent',
    id: `${call.caller.appId}/${call.conversation}`,
    label: call.agent,
    conversation: call.conversation,
    via: call.caller.name,
  };
}

function error(code: JinshuToolErrorCode, message: string): JinshuToolResult {
  return { status: 'error', code, message };
}

function problemsResult(problems: readonly Problem[]): JinshuToolResult {
  const errors = problems.filter(p => p.severity === 'error');
  const message = errors
    .map(p => `${p.code}${p.id ? ` (${p.id})` : ''}${p.opIndex !== undefined ? ` op ${p.opIndex}` : ''}: ${p.message}${p.current ? `\nCurrent block: ${p.current}` : ''}`)
    .join('\n');
  return error(errors[0]?.code ?? 'INVALID', message);
}

const keyArg = { type: 'string', description: 'Document key from jinshu_list.' };

interface ArgSchema {
  readonly type?: string;
  readonly description?: string;
  readonly enum?: readonly unknown[];
  readonly const?: unknown;
  readonly minimum?: number;
  readonly required?: readonly string[];
  readonly properties?: Readonly<Record<string, ArgSchema>>;
  readonly additionalProperties?: boolean;
  readonly items?: { readonly oneOf?: readonly (ArgSchema & { readonly oneOf?: readonly ArgSchema[] })[] };
}

const TYPE_NAMES: Readonly<Record<string, string>> = { string: 'a string', integer: 'a whole number', number: 'a number', boolean: 'a boolean, true or false', object: 'an object', array: 'an array' };
const OPS_EXAMPLE = '[{ "op": "edit", "id": "p1", "find": "old words", "replace": "new words" }]';

/** What keeps `value` from being what `schema` asks for at its own level; undefined when nothing does. */
function mismatch(value: unknown, schema: ArgSchema): string | undefined {
  const { type, minimum } = schema;
  const fits =
    type === undefined ||
    (type === 'array' ? Array.isArray(value)
      : type === 'object' ? isObject(value)
      : type === 'integer' ? Number.isInteger(value)
      : typeof value === type);
  if (!fits) return `must be ${TYPE_NAMES[type!]}, not ${typeof value === 'number' ? String(value) : kindOf(value)}`;
  if (schema.enum && !schema.enum.includes(value)) return `must be ${schema.enum.map(each => JSON.stringify(each)).join(' or ')}, not ${JSON.stringify(value)}`;
  return minimum !== undefined && (value as number) < minimum ? `must be ${minimum} or more, not ${String(value)}` : undefined;
}

/** The first thing wrong with the ops' own shape; what each asks of the document is checked as it is applied. */
function opsProblem(ops: unknown, schema: ArgSchema): string | undefined {
  if (!Array.isArray(ops) || ops.length === 0) {
    const got = Array.isArray(ops) ? 'an empty one' : typeof ops === 'string' ? 'a string: send the array itself, not JSON text of it' : kindOf(ops);
    return `"ops" must be an array of one or more operations, such as ${OPS_EXAMPLE}, not ${got}.`;
  }
  const variants = (schema.items?.oneOf ?? []).flatMap(each => each.oneOf ?? [each]);
  for (const [index, op] of ops.entries()) {
    const at = `"ops": ops[${index}]`;
    if (!isObject(op)) return `${at} must be an object such as ${OPS_EXAMPLE.slice(1, -1)}, not ${kindOf(op)}.`;
    if (typeof op.op !== 'string') return `${at}.op must name the operation, such as "edit" or "insert".`;
    const known = variants.filter(each => each.properties?.op?.const === op.op);
    if (known.length === 0) return `${at}.op, "${op.op}", is no operation; there are ${[...new Set(variants.map(each => String(each.properties?.op?.const)))].join(', ')}.`;
    const place = op.op === 'insert' ? 'at' : op.op === 'move' ? 'to' : undefined;
    if (place && !isObject(op[place])) return `${at}.${place} must be a place such as { "after": "p1" }, not ${kindOf(op[place])}.`;
    const properties: Record<string, ArgSchema> = Object.assign({}, ...known.map(each => each.properties));
    for (const [key, value] of Object.entries(op)) {
      if (!Object.prototype.hasOwnProperty.call(properties, key)) return `${at}, "${op.op}", takes no "${key}"; it takes ${Object.keys(properties).join(', ')}.`;
      const wrong = value === undefined ? undefined : mismatch(value, properties[key]);
      if (wrong) return `${at}.${key} ${wrong}.`;
    }
  }
  return undefined;
}

/** The first argument that is not as the tool's schema says, and what to send instead. */
function argsProblem(tool: JinshuTool, args: unknown): string | undefined {
  const schema = tool.inputSchema as ArgSchema;
  const properties = schema.properties ?? {};
  if (!isObject(args)) return `${tool.name} takes an object of arguments, not ${kindOf(args)}.`;
  for (const [key, value] of Object.entries(args)) {
    if (!Object.prototype.hasOwnProperty.call(properties, key)) return `${tool.name} has no argument "${key}"; it takes ${Object.keys(properties).join(', ')}.`;
    if (value === undefined) continue;
    const own = properties[key];
    const wrong = key === 'ops' ? opsProblem(value, own) : mismatch(value, own);
    if (wrong) return key === 'ops' ? `${tool.name}: ${wrong}` : `${tool.name}: "${key}" ${wrong}. ${own.description ?? ''}`.trim();
    if (!own.properties || !isObject(value)) continue;
    for (const [inner, held] of Object.entries(value)) {
      const known = own.properties[inner];
      const problem = known ? held !== undefined && mismatch(held, known) : `is no part of it; it takes ${Object.keys(own.properties).join(' and ')}`;
      if (problem) return `${tool.name}: "${key}" is not right: "${inner}" ${problem}.`;
    }
  }
  const missing = (schema.required ?? []).find(key => args[key] === undefined);
  if (missing === undefined) return undefined;
  return missing === 'ops' ? `${tool.name} needs "ops": an array of operations, such as ${OPS_EXAMPLE}.` : `${tool.name} needs "${missing}": ${properties[missing].description ?? ''}`;
}

/** `run`, answered at once when the call ends. What the app throws may say anything, so the agent only learns that it failed. */
const guarded = ({ name, run }: JinshuTool): JinshuTool['run'] => async (args, call) => {
  const ended = error('ABORTED', 'The call was ended.');
  const { signal } = call;
  if (signal?.aborted) return ended;
  let stop = () => {};
  try {
    return await Promise.race([
      run(args, call),
      new Promise<JinshuToolResult>(resolve => {
        stop = () => resolve(ended);
        signal?.addEventListener('abort', stop, { once: true });
      }),
    ]);
  } catch (err) {
    if (signal?.aborted) return ended;
    report(`a call to ${name} for ${String(args.key ?? 'the list')} failed`, err);
    return error('UNAVAILABLE', 'The documents could not be reached. Try once more; if it fails again, tell the person.');
  } finally {
    signal?.removeEventListener('abort', stop);
  }
};

/** `tool`, refusing arguments its schema does not allow: an edit that quietly did nothing would read as done. */
function checked(tool: JinshuTool): JinshuTool {
  const run = guarded(tool);
  return {
    ...tool,
    // Nobody is asked to allow a call that will be refused.
    async assess(args, call) {
      const assessed = await tool.assess(isObject(args) ? args : {}, call);
      return argsProblem(tool, args) === undefined ? assessed : { ...assessed, effect: 'read' };
    },
    async run(args, call) {
      const wrong = argsProblem(tool, args);
      return wrong === undefined ? run(args, call) : error('INVALID', wrong);
    },
  };
}

/**
 * Whether an op's markup cannot be read, whatever the document holds by then: only such a call is sure to be
 * refused without the person's consent. What `<x-…>` may hold is the registry's to say, so that is left to `run`.
 */
const isUnreadable = (op: unknown): boolean =>
  isObject(op) && typeof op.markup === 'string' && !op.markup.includes('<x-') &&
  markupToBlocks(op.markup).problems.some(({ code, severity }) => code === 'PARSE' && severity === 'error');

const TOOL_OPTIONS: Readonly<Record<keyof JinshuToolsOptions, true>> = { documents: true, list: true, pageOf: true, registry: true, filePolicy: true };

/**
 * Jinshu's five agent tools over the app's documents, for the host app's agent integration. The
 * caller's identity comes from the call, never from arguments; `assess` tells what a call would do before it runs.
 */
export function createJinshuTools(options: JinshuToolsOptions): JinshuTool[] {
  checkNames('createJinshuTools', options, TOOL_OPTIONS);
  const { documents } = options;
  const exported = exportAiSchema({ filePolicy: options.filePolicy, registry: options.registry });

  const openDoc = async (args: Args, { signal }: JinshuToolCall): Promise<JinshuSource | null> => {
    const key = typeof args.key === 'string' ? args.key : '';
    const source = key ? await documents.open(key) : null;
    // The person may have ended the call while the document was on its way.
    if (signal?.aborted) throw new Error('The call was ended.');
    return source;
  };
  /** For the words on the consent card: they stand without the title too. */
  const known = (args: Args, call: JinshuToolCall) => openDoc(args, call).catch(() => null);
  /** Each conversation's agent on each document, which knows what it has read there. */
  const agents = new Map<string, { readonly source: JinshuSource; readonly reading: Reading }>();
  const nameOf = (call: JinshuToolCall, key: unknown) => JSON.stringify([originOf(call).id, key]);
  const agentOn = (source: JinshuSource, call: JinshuToolCall, start?: { source?: JinshuSource; revision?: number; view?: Reading }): JinshuAgent => {
    const origin = originOf(call);
    const name = nameOf(call, source.key);
    const before = agents.get(name);
    const mine = before?.source === source ? before : { source, reading: createReading() };
    // The one used last goes last, and the first makes room.
    agents.delete(name);
    agents.set(name, mine);
    if (agents.size > MOST_KNOWN) agents.delete(agents.keys().next().value!);
    const view = start && (start.source === source ? start.view : createReading());
    return internals(source).agentAs(origin, mine.reading, view && (view !== mine.reading.snapshot() || start?.revision !== source.getState().revision) ? view : undefined);
  };
  const notFound = (args: Args) => error('NOT_FOUND', `No document "${String(args.key ?? '')}". Call jinshu_list to find one.`);
  const titleOf = (source: JinshuSource | null, language: string) =>
    (source && documentTitle(source.getState().doc)) || logicText(language, '@jinshu.agent.untitled');
  const pageOf = (source: JinshuSource, at?: string) => {
    const { blocks } = source.getState().doc;
    const top = at ? blocks[topIndexOf(blocks, at)]?.id : undefined;
    return options.pageOf?.(source.key, top);
  };

  const list: JinshuTool = {
    name: 'jinshu_list',
    summary: 'Find Jinshu documents by keyword.',
    description:
      'Search the app\'s Jinshu documents. Returns at most 20 rows: key, title, page, whether the document is on screen, where saving stands (saveStatus: saved, dirty, saving, conflict or failed), and how many items wait for the person (waitingCount).',
    inputSchema: {
      type: 'object',
      properties: { query: { type: 'string', description: 'Words in the title; empty lists recent documents.' } },
    },
    assess: async (_args, call) => ({ effect: 'read', summary: logicText(call.language, '@jinshu.agent.list') }),
    async run(args) {
      const query = typeof args.query === 'string' ? args.query : '';
      const entries = await options.list(query);
      const rows = entries.slice(0, LIST_LIMIT).map(entry => {
        const state = documents.peek(entry.key)?.getState();
        const page = options.pageOf?.(entry.key);
        return {
          key: entry.key,
          title: entry.title,
          onScreen: (state?.viewers ?? 0) > 0,
          saveStatus: state?.saveStatus ?? 'saved',
          waitingCount: state?.waiting.length ?? 0,
          ...(page ? { page } : {}),
        };
      });
      return { status: 'ok', data: { documents: rows, ...(entries.length > LIST_LIMIT ? { more: true } : {}) } };
    },
  };

  const read: JinshuTool = {
    name: 'jinshu_read',
    summary: 'Read a Jinshu document as markup with block ids.',
    description: `Read a Jinshu document as concise Jinshu Markup with stable block IDs: whole, as an outline, a range, a search, or what changed since a revision. With \`since\` and \`waitMs\` it waits (at most 25 s) until something changes or the person reviews something, then returns at once. The result lists what the person decided after \`since\`: of a suggestion its \`outcome\` (\`accepted\`, \`rejected\`, \`reopened\` when the person took that back and it waits again, or \`outdated\` when what it changes is gone), with \`blockIds\` when it is only about the changes to those blocks; of a request to save \`saved\`, \`declined\` by the person, or \`failed\`; Stop; how a save conflict was settled, where \`theirs\` and \`copy\` put the stored version in place of the draft; and your direct changes the person undid or redid, by \`batchId\`. It has the suggestions still waiting (\`suggestionIds\`), whether a save request or a save conflict waits, the blocks under the person's caret (\`focusIds\`), the document's \`format\` (\`json\` or \`markdown\`), and in a document from a template its \`slots\`, the only places to change: \`inline\` the text of the block named by \`blockId\`, \`blocks\` what that holds, at most \`maxBlocks\`, \`attributes\` its other fields. A read stops at about 32,000 characters and then has \`next\`: ask the same with \`range: { from: next }\`, or find the place with \`outline\` or \`search\`.\n\n${exported.markupGuide}`,
    inputSchema: {
      type: 'object',
      required: ['key'],
      properties: {
        key: keyArg,
        since: { type: 'integer', minimum: 0, description: 'Return only blocks changed and reviews recorded after this revision; the whole document for a revision read before it was opened anew.' },
        waitMs: { type: 'integer', minimum: 0, maximum: MAX_WAIT_MS, description: 'With `since`: wait up to this long for a change or review.' },
        outline: { type: 'boolean', description: 'Return only the outline: the headings, or in a document without any each block with its first words.' },
        range: {
          type: 'object',
          properties: { from: { type: 'string' }, to: { type: 'string' } },
          description: 'Read a slice of top-level blocks, both ends included.',
        },
        search: { type: 'string', description: 'Return blocks matching this keyword plus 1 neighbor on each side.' },
      },
    },
    assess: async (args, call) => ({ effect: 'read', summary: logicText(call.language, '@jinshu.agent.read', { title: titleOf(await known(args, call), call.language) }) }),
    async run(args, call) {
      const source = await openDoc(args, call);
      if (!source) return notFound(args);
      const agent = agentOn(source, call);
      const since = args.since as number | undefined;
      const range = args.range as { from?: string; to?: string } | undefined;
      const { blocks } = source.getState().doc;
      const placeOf = (id: string | undefined, none: number) => (id === undefined ? none : topIndexOf(blocks, id));
      const [from, to] = [placeOf(range?.from, 0), placeOf(range?.to, blocks.length - 1)];
      if (from < 0 || to < 0) return error('NOT_FOUND', `No block "${(from < 0 ? range?.from : range?.to) ?? ''}" for the range; read the outline for the ids there are.`);
      if (from > to) return error('INVALID', `The range runs backwards: "${range?.from}" comes after "${range?.to}".`);
      const waitMs = typeof args.waitMs === 'number' ? Math.min(Math.max(args.waitMs, 0), MAX_WAIT_MS) : 0;
      if (since !== undefined && waitMs > 0) {
        await agent.waitForChange(since, anySignal(call.signal, timeoutSignal(waitMs)));
      }
      if (since === undefined) agent.activity('reading', range ? blocks.slice(from, to + 1).map(b => b.id) : []);
      const result = agent.read({
        since,
        outline: args.outline === true,
        range,
        search: typeof args.search === 'string' ? args.search : undefined,
      });
      const page = pageOf(source);
      const formatNote = result.format === 'markdown' ? { formatNote: MARKDOWN_NOTE } : {};
      return { status: 'ok', data: { ...result, ...formatNote, ...(page ? { page } : {}) } };
    },
  };

  const edit: JinshuTool = {
    name: 'jinshu_edit',
    summary: 'Edit a Jinshu document by block id, as suggestions or directly.',
    description:
      'Apply an atomic batch of JinshuOp edits by block ID. The batch waits for the person to accept it in the document; with mode `direct` it changes the draft at once. Direct edits to the block the person is typing in, rewrites and large deletions become suggestions. A suggestion returns status pending-review with its page; review outcomes come back from jinshu_read({ since }). Read what you change first, in this conversation; a `rewrite` needs the whole document read. Operations run in order. Count columns and code lines as you last read them, plus what earlier operations in the same call moved: to delete columns 1 and 2, delete 2, then 1. Put changes to one table in one call. CHANGED_SINCE means it was not read, or changed since: read it again and retry.',
    inputSchema: {
      type: 'object',
      required: ['key', 'ops'],
      properties: {
        key: keyArg,
        mode: { type: 'string', enum: ['suggest', 'direct'], default: 'suggest', description: 'suggest waits for the person\'s review; direct changes the draft now, for what they asked you to write.' },
        note: { type: 'string', maxLength: 200, description: 'Why, in one line, for the person who reviews it.' },
        ops: exported.operationsSchema,
      },
    },
    async assess(args, call): Promise<JinshuToolAssessment> {
      const source = await known(args, call);
      const title = titleOf(source, call.language);
      if (args.mode !== 'direct') return { effect: 'read', summary: logicText(call.language, '@jinshu.agent.suggest', { title }) };
      const ops: readonly unknown[] = Array.isArray(args.ops) ? args.ops : [];
      const count = ops.length;
      return { effect: ops.some(isUnreadable) ? 'read' : 'write', summary: logicText(call.language, '@jinshu.agent.edit', { title, count }) };
    },
    async run(args, call) {
      // Another call can finish while the document is opening.
      const known = agents.get(nameOf(call, args.key));
      const start = { source: known?.source, revision: known?.source.getState().revision, view: known?.reading.snapshot() };
      const source = await openDoc(args, call);
      if (!source) return notFound(args);
      const agent = agentOn(source, call, start);
      const mode = args.mode === 'direct' ? 'direct' : 'suggest';
      const ops = args.ops as JinshuOp[];
      const res = agent.apply(ops, { mode, ...(typeof args.note === 'string' ? { note: args.note } : {}) });
      if (res.status === 'refused') return problemsResult(res.problems);
      const batchId = res.status === 'applied' ? res.batchId : undefined;
      const touched = source.getState().history.find(h => h.batchId === batchId)?.blockIds ?? [];
      const page = pageOf(source, touched[0] ?? opTarget(ops[0]));
      if (res.status === 'suggested') {
        const { downgraded } = res;
        return {
          status: 'pending-review',
          summary: logicText(call.language, '@jinshu.agent.suggested', { title: titleOf(source, call.language) }),
          ...(page ? { page } : {}),
          data: { suggestionId: res.suggestionId, revision: res.revision, problems: res.problems, ...(downgraded ? { downgraded } : {}) },
        };
      }
      // Lingers briefly so a run of edits keeps a Stop in reach between calls.
      agent.activity('writing', touched);
      return { status: 'ok', data: { revision: res.revision, ...(batchId !== undefined ? { batchId } : {}), problems: res.problems, ...(page ? { page } : {}) } };
    },
  };

  const undo: JinshuTool = {
    name: 'jinshu_undo',
    summary: 'Undo your last Jinshu edit, or withdraw your suggestion.',
    description:
      'Take back your latest work, a direct change or a suggestion that still waits, or the one `id` names. Refused when someone changed the same blocks later.',
    inputSchema: {
      type: 'object',
      required: ['key'],
      properties: {
        key: keyArg,
        id: { type: 'string', description: 'The batchId or suggestionId that jinshu_edit gave you; without it, your latest work.' },
      },
    },
    async assess(args, call) {
      const source = await known(args, call);
      return { effect: 'write', summary: logicText(call.language, '@jinshu.agent.undo', { title: titleOf(source, call.language) }) };
    },
    async run(args, call) {
      const source = await openDoc(args, call);
      if (!source) return notFound(args);
      const agent = agentOn(source, call);
      const res = typeof args.id === 'string' ? agent.undo(args.id) : agent.undo();
      if (res.status === 'unchanged') return error('NOT_FOUND', 'There is nothing of yours to undo here.');
      return res.status === 'refused' ? problemsResult(res.problems) : { status: 'ok', data: { revision: res.revision, ...(res.status === 'withdrawn' ? { withdrawn: res.suggestionId } : {}) } };
    },
  };

  const save: JinshuTool = {
    name: 'jinshu_save',
    summary: 'Ask to save a Jinshu document.',
    description:
      'Ask to save the draft. By the app\'s policy it saves, waits for the person to confirm in the document (status pending-review; the outcome comes back from jinshu_read({ since })), or is refused. Refused while suggestions, conflicts, uploads or another agent\'s request are pending.',
    inputSchema: {
      type: 'object',
      required: ['key'],
      properties: {
        key: keyArg,
        summary: { type: 'string', description: 'What changed, shown to the person when they confirm.' },
      },
    },
    async assess(args, call) {
      const source = await known(args, call);
      const summary = logicText(call.language, '@jinshu.agent.save', { title: titleOf(source, call.language) });
      // `confirm` asks the person in the document, so no consent card; `deny` refuses in `run`.
      return { effect: source && internals(source).agentSave === 'allow' ? 'write' : 'read', summary };
    },
    async run(args, call) {
      const source = await openDoc(args, call);
      if (!source) return notFound(args);
      const res = await agentOn(source, call).requestSave(typeof args.summary === 'string' ? args.summary : undefined);
      if (res.status === 'waiting') {
        const page = pageOf(source);
        return {
          status: 'pending-review',
          summary: logicText(call.language, '@jinshu.agent.saveWaiting', { title: titleOf(source, call.language) }),
          ...(page ? { page } : {}),
          data: { revision: source.getState().revision },
        };
      }
      if (res.status === 'refused') return error(res.reason === 'stopped' ? 'STOPPED' : 'REJECTED', res.message);
      if (res.status === 'failed') return error('FAILED', res.message);
      return { status: 'ok', data: { saved: true, revision: source.getState().revision } };
    },
  };

  return [list, read, edit, undo, save].map(checked);
}

/** The block an op points at, for a suggestion's page. */
function opTarget(op: JinshuOp | undefined): string | undefined {
  if (!op) return undefined;
  const o = op as unknown as { id?: string; target?: { blockId?: string }; at?: Record<string, string> };
  return o.id ?? o.target?.blockId ?? o.at?.after ?? o.at?.before;
}
