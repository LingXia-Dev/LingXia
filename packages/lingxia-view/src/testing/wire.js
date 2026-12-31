// Renders a compiled page in Node through the globals the native session calls, so a test runs the
// runtime copy a device runs. No layout. Unstable: `../testing/index.js` is the authors' entry.
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createContext, runInContext } from 'node:vm';
import { viewAbi, viewContract, tags, field, state as stateIds } from '../generated/wire.js';
import { scales, scaleDefaults, scaledFields, limits } from '../generated/contract.js';
import { fieldFor } from '../generated/testing.js';
import { DRAWS, LOCAL } from '../runtime/host-words.js';

// Each `<image>` code with the one reason the host gives it.
const imageReasons = { E_INVALID_ARG: 'sourceInvalid', E_QUOTA: 'imageTooLarge', E_NOT_SUPPORTED: 'imageFormatUnsupported', E_INVALID_DATA: 'imageDecodeFailed' };

const tagNames = Object.fromEntries(Object.entries(tags).map(([name, id]) => [id, name]));
const fieldNames = Object.fromEntries(Object.entries(field).map(([name, id]) => [id, name]));
const stateNames = Object.fromEntries(Object.entries(stateIds).map(([name, id]) => [id, name]));
// The wire field an element's authored prop (`onChange` on a <checkbox>) arrives as.
const wired = (node, prop) => fieldFor[node.tag]?.[prop] ?? prop;
// Fields the runtime sets for the host, not an authored prop; checked here so a renamed one fails at load.
for (const name of ['onSelect', 'onVideoEvent', 'onWebEvent', 'onDragEvent', 'onDropOver', 'onReorder', 'onSelectionChange', 'onLayout', 'checked', 'repeat'])
  if (!Object.hasOwn(field, name)) throw Error(`@lingxia/view/testing/wire: the wire has no ${name}`);

// A `[slot, times, plus]` step reference, as theme-scaled lengths, durations and easings reach the wire.
const isStep = value => Array.isArray(value) && value.length === 3 && Number.isInteger(value[0]) && scales[value[0]] !== undefined
  && scaleDefaults[value[0]] !== null && value.every(Number.isFinite);

// A list on a wire field that takes no step stays as it is, so three numbers there are never read as one.
const scaled = new Set(Object.values(scaledFields).flat());
const fixed = key => Object.hasOwn(field, key) && !scaled.has(key);

/** `value` with every theme step resolved as a host does under the built-in pack, at any depth. */
export function points(value) {
  if (isStep(value)) {
    const base = scaleDefaults[value[0]];
    return Array.isArray(base) ? base : value[1] * base + value[2];
  }
  if (Array.isArray(value)) return value.map(points);
  if (value && typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype)
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, fixed(key) && Array.isArray(item) ? item : points(item)]));
  return value;
}

/** Loads a compiled page module into its own context, announcing what a current native host does. */
export function installHost(source) {
  const host = createContext({
    __lingxiaViewHost: { viewAbi, contract: viewContract },
    console, setTimeout, clearTimeout, queueMicrotask,
  });
  // The marks the runtime shares with its host.
  runInContext("Object.defineProperty(globalThis, '__lingxiaHostWords', { value: new Uint32Array(2) })", host);
  const module = { exports: {} };
  const require = specifier => { throw Error(`installHost loads a page built without chunks, not ${specifier}`); };
  // The checkpoints' countdown, as a host's module boot declares it; no abort ever comes.
  runInContext('let __lx_b = 1000; const __lx_cp = () => { __lx_b = 1000; return false; };', host);
  runInContext(source, host)(require, module, module.exports, new Uint32Array(1));
  if (typeof host.__lingxiaRender !== 'function') throw Error('installHost: the module is not a compiled GPU page');
  return host;
}

/** One describe-and-commit; returns the wire buffer. */
export const describePage = (host, view = {}) =>
  host.__lingxiaDescribe(host.__lingxiaRender, { data: {}, env: {}, ...view });

/** False when the handle is stale or the value is the wrong kind. */
export const dispatch = (host, handle, value, timeStamp, detail) => host.__lingxiaDispatch(handle, value, timeStamp, detail);

export function decode(buffer) {
  const nodes = [], offsets = new Map();
  for (let cursor = 0; cursor < buffer.length;) {
    const [tag, parent, key, testId, text, count] = buffer.slice(cursor, cursor + 6);
    // The buffer's serial number heads it; tests never acknowledge, so no reference follows.
    if (tag === -3) { cursor += 6; continue; }
    const props = {};
    for (let i = 0; i < count; i++) {
      const name = fieldNames[buffer[cursor + 6 + i * 2]], value = buffer[cursor + 7 + i * 2];
      if (Object.hasOwn(props, name)) throw Error(`the native decoder refuses this page: ${name} twice on <${tagNames[tag]}>${testId ? ` data-testid="${testId}"` : ''}`);
      if (name === 'stateStyles') {
        const decoded = {};
        for (let j = 0; j < value.length; j += 2) decoded[stateNames[value[j]]] = pairs(value[j + 1]);
        props.stateStyles = decoded;
      } else {
        props[name] = value;
      }
    }
    const node = { tag: tagNames[tag], key, testId, text, props, children: [], parent: null };
    if (parent >= 0) { node.parent = offsets.get(parent); node.parent.children.push(node); }
    Object.defineProperty(node, 'parent', { enumerable: false });
    offsets.set(cursor, node);
    nodes.push(node);
    cursor += 6 + count * 2;
  }
  return nodes;
}

function pairs(flat) {
  const result = {};
  for (let i = 0; i < flat.length; i += 2) result[fieldNames[flat[i]]] = flat[i + 1];
  return result;
}

/** The first node, depth first, that passes `test`. */
export function find(root, test) {
  if (test(root)) return root;
  for (const child of root.children) { const found = find(child, test); if (found) return found; }
}

/** A node's text with its descendants'. */
export const textOf = node => (node.text ?? '') + node.children.map(textOf).join('');

/**
 * Builds `page` with the View compiler and renders it. `root` is the project the page belongs to,
 * by default the nearest directory above it with a package.json or lxapp.json. `messages` is what
 * the page's `t` reads (relative to `root`): a compiled `index.js`, or a build's `.lingxia/i18n/build`,
 * whose `current` names its copy. By default the project's `.lingxia/i18n/build`, when `lingxia gen`
 * wrote one; `null` renders with no catalogue.
 */
export async function render(page, view = {}, { root, points: resolved = false, messages } = {}) {
  const file = resolve(page);
  root = resolve(root ?? projectOf(file));
  messages = messages === undefined ? projectMessages(root) : messages;
  const entry = relative(root, file);
  const index = compiledIndex(root, messages);
  return screen(installHost(await built(root, entry, index)), view, resolved);
}

// Each `node --test` file runs in its own process, so compiled pages are kept on disk, keyed by
// the View package's own sources, the page and its catalogue, and checked against every input the
// build read. `LINGXIA_VIEW_TEST_CACHE=off` builds every time. Records sit in a directory per
// package digest: a changed package makes every record stale, so writing one removes the others.
let packageDigest;
function viewPackageDigest() {
  if (packageDigest) return packageDigest;
  const hash = createHash('sha256').update(String(viewAbi));
  const walk = dir => {
    for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (/\.(m?js|css|json)$/.test(entry.name)) hash.update(path).update(readFileSync(path));
    }
  };
  for (const part of ['compiler', 'src']) walk(fileURLToPath(new URL(`../../${part}`, import.meta.url)));
  return packageDigest = hash.digest('hex');
}

const digestOf = path => { try { return createHash('sha256').update(readFileSync(path)).digest('hex'); } catch { return null; } };

// What the lxapp's theme makes of each color; the CLI writes it beside the page types.
const LOOKS = '.lingxia/theme/looks.json';

/**
 * The looks and the files they come from. Which own colors there are, the theme files say, so that one just added
 * works at once; what each is, the looks say, once the CLI wrote them.
 */
function themeLooks(root) {
  const made = existsSync(join(root, LOOKS)) ? JSON.parse(readFileSync(join(root, LOOKS), 'utf8')) : null;
  const files = [LOOKS], names = [];
  for (let path = join(root, 'theme.json'); path && !files.includes(relative(root, path));) {
    files.push(relative(root, path));
    if (!existsSync(path)) break;
    // Some editors begin a file with a byte order mark.
    const theme = JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
    for (const [name, color] of Object.entries(theme.colors ?? {})) {
      if (!color?.use) continue;
      names.push(`app.${name}`);
      if (color.use === 'fill') names.push(`app.on-${name}`);
    }
    path = typeof theme.extends === 'string' ? resolve(dirname(path), theme.extends) : null;
  }
  const looks = Object.fromEntries(Object.entries(made ?? { light: {} }).map(([look, colors]) => [look, {
    ...Object.fromEntries(Object.entries(colors).filter(([name]) => !name.startsWith('app.'))),
    ...Object.fromEntries(names.map(name => [name, colors[name] ?? null])),
  }]));
  return { looks, files };
}

async function built(root, entry, messages) {
  const { buildPages } = await import('../../compiler/index.mjs');
  const cached = process.env.LINGXIA_VIEW_TEST_CACHE !== 'off';
  const digest = viewPackageDigest().slice(0, 16);
  const key = createHash('sha256').update(JSON.stringify([entry, messages && relative(root, messages)])).digest('hex').slice(0, 32);
  const cacheRoot = join(root, '.lingxia/cache/view-test'), dir = join(cacheRoot, digest), record = join(dir, `${key}.json`);
  if (cached && existsSync(record)) {
    const { inputs, module } = JSON.parse(await readFile(record, 'utf8'));
    if (Object.entries(inputs).every(([path, digest]) => digestOf(resolve(root, path)) === digest)) return module;
  }
  const out = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-'));
  try {
    // One self-contained module: the test host evaluates it without a chunk loader.
    const { looks, files: themeFiles } = themeLooks(root);
    const result = await buildPages(root, [entry], out, {}, { chunks: false, messages, looks, inputsRecord: join(out, 'gpu-inputs.json') });
    const module = await readFile(join(out, entry.replace(/\.[jt]sx?$/, '.js')), 'utf8');
    if (cached) {
      // An installed package is outside the inputs; its version moves with package.json.
      const files = [...Object.values(result.inputs ?? {}).flat(), 'package.json', ...themeFiles];
      const inputs = Object.fromEntries(files.map(path => [path, digestOf(resolve(root, path))]));
      // Another test process may write the same record: each writes its own file, then renames.
      await mkdir(dir, { recursive: true });
      const temp = `${record}.${process.pid}`;
      await writeFile(temp, JSON.stringify({ inputs, module }));
      await rename(temp, record);
      for (const other of readdirSync(cacheRoot)) {
        if (other !== digest) await rm(join(cacheRoot, other), { recursive: true, force: true });
      }
    }
    return module;
  } finally { await rm(out, { recursive: true, force: true }); }
}

function compiledIndex(root, messages) {
  if (messages === null) return null;
  const path = resolve(root, messages);
  if (!statSync(path).isDirectory()) return path;
  return join(path, readFileSync(join(path, 'current'), 'utf8').trim(), 'index.js');
}

// The catalogue `lingxia gen` compiles from the project's `i18n/`; never compiled here.
function projectMessages(root) {
  const build = join(root, '.lingxia/i18n/build');
  if (existsSync(join(build, 'current'))) return build;
  if (existsSync(join(root, 'i18n'))) throw Error(`render: ${root} has i18n/ but no compiled catalogue; run lingxia gen first, or pass { messages: null }`);
  return null;
}

function projectOf(file) {
  for (let dir = dirname(file); ; dir = dirname(dir)) {
    if (existsSync(join(dir, 'package.json')) || existsSync(join(dir, 'lxapp.json'))) return dir;
    if (dirname(dir) === dir) return dirname(file);
  }
}

/** What a phone reports by default; a test overrides any field through `view.env`. */
export function defaultEnv(overrides = {}) {
  const viewport = overrides.viewport ?? { width: 390, height: 844 };
  const direction = overrides.direction ?? 'ltr';
  const rtl = direction === 'rtl';
  const toLogical = raw => ({
    ...raw,
    inlineStart: rtl ? raw.right : raw.left,
    inlineEnd: rtl ? raw.left : raw.right,
  });
  const baseEdges = { top: 0, right: 0, bottom: 0, left: 0 };
  const insets = toLogical(overrides.insets ?? baseEdges);
  const safeArea = toLogical(overrides.safeArea ?? baseEdges);
  return {
    appearance: 'light', viewport, capsule: null, keyboard: { height: 0 }, pointer: 'coarse',
    sizeClass: viewport.width < 600 ? 'compact' : 'regular', language: 'en-US',
    reducedMotion: false, highContrast: false, motionScale: 1, hourCycle: 'h12', timeZone: 'UTC', firstWeekday: 7,
    direction, canDock: false, hinge: null, ...overrides, insets, safeArea,
  };
}

// Files as the platform hands them over: a temp copy each, typed from its name unless given.
const mimes = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', pdf: 'application/pdf', txt: 'text/plain', md: 'text/markdown', json: 'application/json', mp4: 'video/mp4', zip: 'application/zip' };
let testFileSerial = 0;
function testFiles(files) {
  if (!Array.isArray(files) || files.length > limits.transferFiles) throw Error(`files is an array of at most ${limits.transferFiles}`);
  return files.map(file => {
    const { name, type, size = 1024, path } = typeof file === 'string' ? { name: file } : file;
    const extension = typeof name === 'string' ? name.split('.').pop().toLowerCase() : '';
    return { path: path ?? `lx://temp/test${(++testFileSerial).toString(16).padStart(8, '0')}`, type: type ?? mimes[extension] ?? 'application/octet-stream', ...(name !== undefined ? { name } : {}), size };
  });
}

function screen(host, view, resolved) {
  let given = view.env ?? {};
  const { channels: served, now: pinned, ...rest } = view;
  let current = { data: {}, ...rest, env: defaultEnv(given) };
  // The test's clock: pinned by `now`, still until `advance`.
  let clock = typeof pinned === 'number' ? pinned : Date.now();
  // The page's shown time, which timers count on; it moves only by `advance`.
  let shownTime = 0;
  const clipboard = [];
  let copyRefused = false, copies = 0;
  // The system's side of `copy()`: it always takes it, a moment later.
  host.__lingxiaCopy = (text, html) => {
    const id = ++copies;
    clipboard.push(Object.freeze({ text, ...(html === undefined ? {} : { html }) }));
    queueMicrotask(() => host.__lingxiaCopied(id, true));
    return id;
  };
  host.__lingxiaCopyRefused = () => { copyRefused = true; };
  const bridge = serveBridge(host, rest.actions, served);
  current = { ...current, actions: bridge.actions, channels: bridge.channels };
  // With `points`, every node's props read in points, as the built-in pack resolves them.
  let buffer;
  const describe = () => decode(buffer = describePage(host, current));
  const read = () => {
    host.__lingxiaSetNow(clock);
    let decoded = describe();
    // As the engine does: a popover whose invoker or named anchor is not on the page closes, in this frame.
    const owned = JSON.parse(host.__lingxiaOwnedOverlays()).popovers;
    const named = new Set(decoded.flatMap(node => node.props.anchorName?.split('\n') ?? []));
    const orphans = owned.filter(id => !named.has(`--lx-popover-${id}`));
    if (orphans.length) { host.__lingxiaCloseOrphans(false, orphans); decoded = describe(); }
    if (resolved) for (const node of decoded) node.props = points(node.props);
    return decoded;
  };
  let nodes, held;
  const words = host.__lingxiaHostWords;
  const draw = () => {
    nodes = read();
    // The host takes these with the frame; LOCAL the runtime clears itself.
    words[0] &= ~(DRAWS & ~LOCAL);
    if (held?.node) {
      const next = again(held.node);
      if (next?.props.onHeldSpace) held.node = next;
      else releaseSpace();
    }
  };
  // Answers what the page sent, then draws while its code left a mark, the one a device draws by. A
  // device also draws for what only it holds (typed text, a slider's thumb), which is not in `nodes`.
  const refresh = () => {
    bridge.pump();
    for (let frames = 0; words[0] & DRAWS; frames++) {
      if (frames === 50) throw Error('the page still changed after 50 frames: each frame sets a cell again');
      draw();
      bridge.pump();
    }
  };
  draw();
  refresh();
  // A handler the page wrote wrongly fails the test, as it fails a dev build.
  let webviewAsked = [];
  host.__lingxiaWebViewCommand = (session, op) => { webviewAsked.push({ session, op }); };
  const handlerFailed = () => { const failure = host.__lingxiaTakeHandlerFailure(); if (failure) throw Error(failure); };
  const single = (matches, what, onScreen) => {
    if (matches.length === 1) return matches[0];
    if (matches.length === 0) throw Error(`no node has ${what}; on screen: ${onScreen() || 'none'}`);
    throw Error(`${matches.length} nodes have ${what}:\n${matches.map(node => `  ${label(node)} at ${path(node)}`).join('\n')}`);
  };
  // The same element after a re-render, as the engine finds it.
  const again = node => {
    const wanted = identity(node);
    return nodes.find(at => at.tag === node.tag && identity(at) === wanted);
  };
  const releaseSpace = () => {
    const node = held.node;
    held.node = null;
    if (node) dispatch(host, node.props.onHeldSpace, false, clock, { previous: true });
  };
  const editorTags = new Set(['input', 'textarea']);
  const edgeKeys = new Set(['Backspace', 'Delete', 'ArrowLeft', 'ArrowRight']);
  // Where `key` leads when the text has nothing left for it. Which end of a selection moves is not known here.
  const keyEdge = (key, value, start, end) => {
    if (edgeKeys.has(key)) {
      if (start !== end) return undefined;
      return key === 'Backspace' || key === 'ArrowLeft' ? start === 0 && 'start' : end === value.length && 'end';
    }
    if (key === 'ArrowUp' || key === 'Shift+ArrowUp') return !value.slice(0, start).includes('\n') && 'start';
    return (key === 'ArrowDown' || key === 'Shift+ArrowDown') && !value.slice(end).includes('\n') && 'end';
  };
  // Where `selectText`, or a key after it, left the caret of a field, while its text stays the same.
  let caret = {};
  const place = (node, value, start, end = start) => { caret = { at: identity(node), value, start, end }; };
  const selected = (node, value, selection) => {
    const { start, end } = selection ?? (caret.at === identity(node) && caret.value === value ? caret : { start: value.length, end: value.length });
    return [Math.min(start, end), Math.max(start, end)];
  };
  // What an input method composes: the text of the field before it, and the text it has reached.
  let composition = null;
  const fire = (node, authored, value, detail) => {
    const prop = wired(node, authored);
    const handle = node.props[prop];
    if (handle === undefined || handle === 0) throw Error(`${label(node)} has no ${prop}`);
    if (!dispatch(host, handle, value, clock, detail)) throw Error(`${label(node)} refused ${prop}(${value === undefined ? '' : JSON.stringify(value)})`);
    refresh();
  };
  const json = (node, prop, payload) => fire(node, prop, JSON.stringify(payload));
  // A command a field hears before it acts. What the field then does by itself is not played: a page
  // test keeps no typing history.
  const editorCommand = (name, node, { selection } = {}) => {
    const handle = node.props[name];
    if (!handle) throw Error(`${label(node)} has no ${name}`);
    const outcome = dispatch(host, handle, JSON.stringify({ selection: selected(node, node.props[wired(node, 'value')] ?? '', selection) }), clock);
    if (!outcome) throw Error(`${label(node)} refused ${name}`);
    handlerFailed();
    refresh();
    return { prevented: outcome === 'prevented' };
  };
  // Copy or cut as the field does it: what the handler leaves to it goes on the clipboard.
  const copySelected = (node, name, { selection } = {}) => {
    if (node.props.secure) throw Error(`${label(node)} is a password field: it hears no copy or cut`);
    const value = node.props[wired(node, 'value')] ?? '';
    const [start, end] = selected(node, value, selection);
    const before = copies;
    copyRefused = false;
    const { prevented } = node.props[name] ? editorCommand(name, node, { selection: { start, end } }) : { prevented: false };
    if (prevented || copyRefused || start === end) return { prevented };
    if (copies === before) clipboard.push(Object.freeze({ text: value.slice(start, end) }));
    const target = again(node) ?? node;
    // The handler may have changed the text: only what was copied goes.
    const now = target.props[wired(target, 'value')] ?? '';
    if (name === 'onCut' && now.slice(start, end) === value.slice(start, end) && target.props[wired(target, 'onInput')])
      fire(target, 'onInput', now.slice(0, start) + now.slice(end));
    return { prevented };
  };
  return {
    get root() { return nodes[0]; },
    get nodes() { return nodes; },
    /** The page's runtime, for `dispatch` and the other low-level calls. */
    host,
    wire: () => { refresh(); return buffer; },
    getByTestId: id => single(nodes.filter(node => node.testId === id), `data-testid="${id}"`,
      () => list(nodes.filter(node => node.testId).map(node => node.testId))),
    // The innermost node whose text is `text`, so a wrapper is not a second match.
    getByText: text => single(nodes.filter(node => textOf(node) === text && !node.children.some(child => textOf(child) === text)),
      `text ${JSON.stringify(text)}`, () => list(nodes.filter(node => node.text).map(node => JSON.stringify(node.text)))),
    queryAll: test => nodes.filter(test),
    fire,
    press: (node, click) => fire(node, 'onClick', undefined, click),
    haptics: () => host.__lingxiaTakeHaptic() || null,
    takeWebViewCommands(node) {
      const session = node.props.webSession;
      const [taken, kept] = [[], []];
      for (const entry of webviewAsked) (entry.session === session ? taken : kept).push(entry);
      webviewAsked = kept;
      return taken.map(entry => entry.op === 'back' ? 'goBack' : entry.op);
    },
    /** A `<button repeat>` held for `ms` past the long-press time: a press now, one every 100 ms after, then the release. */
    hold(node, ms) {
      if (node.props.repeat !== 1) throw Error(`${label(node)} has no repeat: a held plain button presses once, so press it`);
      fire(node, 'onClick');
      host.__lingxiaRepeatPress((again(node) ?? node).props.onClick);
      try { this.advance(ms); } finally { host.__lingxiaEndRepeat(); }
      refresh();
    },
    type(node, text, event) {
      const { inputFilter, keyboard } = node.props;
      const at = identity(node), value = node.props[wired(node, 'value')] ?? '';
      const goesOn = composition?.at === at && composition.value === value;
      composition = event?.composing ? { at, before: goesOn ? composition.before : value, value: text } : null;
      fire(node, 'onInput', text, inputFilter === 'number' || keyboard === 'date' || keyboard === 'time' ? undefined : event);
    },
    /** A paste: `onPaste` hears it first; unless it called `preventDefault()`, the plain text goes in as `onChange`, as the host inserts it. Without text, nothing changes. */
    paste(node, { text, html, files = [], plain = false, selection } = {}) {
      if (typeof text !== 'string') throw Error('paste takes { text, html?, files?, plain?, selection? }');
      const value = node.props[wired(node, 'value')] ?? '';
      const [start, end] = selected(node, value, selection);
      let prevented = false;
      if (node.props.onPaste) {
        const outcome = dispatch(host, node.props.onPaste, JSON.stringify({ text, ...(html !== undefined && !plain ? { html } : {}), files: plain ? [] : testFiles(files), selection: [start, end], plain, omitted: [] }), clock);
        if (!outcome) throw Error(`${label(node)} refused onPaste`);
        handlerFailed();
        prevented = outcome === 'prevented';
        refresh();
      }
      if (!prevented && text) {
        const inserted = node.tag === 'textarea' ? text.replace(/\r\n?/g, '\n') : text.replace(/\r\n|[\r\n]/g, ' ');
        const target = again(node) ?? node;
        if (target.props[wired(target, 'onInput')]) fire(target, 'onInput', value.slice(0, start) + inserted + value.slice(end));
      }
      return { prevented };
    },
    undo(node, at) {
      const composed = composition;
      composition = null;
      if (composed?.at !== identity(node) || composed.value !== node.props[wired(node, 'value')]) return editorCommand('onUndo', node, at);
      // The field takes back what the input method composes, and the page's handler is not called.
      fire(node, 'onInput', composed.before, { composing: false });
      return { prevented: false };
    },
    redo: (node, at) => editorCommand('onRedo', node, at),
    copy: (node, at) => copySelected(node, 'onCopy', at),
    cut: (node, at) => copySelected(node, 'onCut', at),
    selectAll(node, at) {
      const { prevented } = node.props.onSelectAll ? editorCommand('onSelectAll', node, at) : { prevented: false };
      const target = again(node);
      if (prevented || !target) return { prevented };
      const value = target.props[wired(target, 'value')] ?? '';
      if (target.props.onSelectionChange) this.selectText(target, 0, value.length);
      else place(target, value, 0, value.length);
      return { prevented };
    },
    submit: (node, text = node.props[wired(node, 'value')] ?? '') => fire(node, 'onSubmit', text),
    toggle(node, checked) {
      const was = node.props.checked === 1;
      if (checked !== undefined && was === checked) throw Error(`${label(node)} is already ${checked ? 'checked' : 'unchecked'}`);
      fire(node, 'onChange');
      const now = again(node);
      if (checked !== undefined && (now?.props.checked === 1) !== checked)
        throw Error(`${label(node)} stayed ${was ? 'checked' : 'unchecked'}: its onChange did not update value`);
    },
    slide: (node, value) => fire(node, 'onChange', value),
    select: (node, value) => fire(node, 'onSelect', value),
    visible: (node, items) => json(node, 'onVisibleChange', { items, timeStamp: clock }),
    scrollEdge: (node, edge, at = true, reason = 'scroll') => json(node, 'scrollEdgeAction', { edge, at, reason }),
    image: (node, outcome, code = 'E_NETWORK') => outcome === 'error'
      ? json(node, 'onError', imageReasons[code] ? { code, reason: imageReasons[code], message: `${code} in a test` } : { code, message: `${code} in a test` })
      : fire(node, 'onLoad'),
    snap: (node, index) => fire(node, 'onSnapChange', String(index)),
    holdKey(node, key, run) {
      if (key !== 'Space' || !node.props.onHeldSpace) throw Error(`holdKey: ${label(node)} does not list ${key} in heldKeys`);
      if (held) throw Error('holdKey: Space is already down');
      held = { node };
      const up = () => {
        releaseSpace();
        held = undefined;
        refresh();
      };
      let pending = false;
      try {
        fire(node, 'onHeldSpace', true);
        const result = run();
        if (result && typeof result.then === 'function') {
          pending = true;
          return Promise.resolve(result).finally(up);
        }
      } finally {
        if (!pending) up();
      }
    },
    /** Return or a listed key, told its edge from the text alone: read from left to right, with a line for each line break. Unless its handler prevents it, Enter submits or breaks the line and Shift+Enter breaks it, as the host does; away from its edge, Backspace or Delete deletes and Left or Right moves the caret, unheard. */
    key(node, key, { selection } = {}) {
      const returning = key === 'Enter' || key === 'Shift+Enter';
      if (returning && composition?.at === identity(node)) {
        const word = composition.value;
        composition = null;
        if (word === node.props[wired(node, 'value')]) {
          const before = new Map(nodes.filter(n => editorTags.has(n.tag)).map(n => [identity(n), n.props.focusRequest]));
          fire(node, 'onInput', word, { composing: false });
          const focused = nodes.find(n => editorTags.has(n.tag) && n.props.focusRequest > (before.get(identity(n)) ?? 0));
          if (focused && identity(focused) !== identity(node)) selection = undefined;
          node = focused ?? again(node);
          if (!node) return { prevented: false };
        }
      }
      const value = node.props[wired(node, 'value')] ?? '';
      const [start, end] = selected(node, value, selection);
      const handle = node.props[wired(node, 'onKeyDown')];
      if (!handle && !returning) throw Error(`${label(node)} has no keys`);
      const edge = keyEdge(key, value, start, end);
      const unheard = edgeKeys.has(key) && !edge;
      const outcome = unheard || !handle || dispatch(host, handle, JSON.stringify({ key, selection: [start, end], ...(edge ? { edge } : {}) }), clock);
      if (!outcome) throw Error(`${label(node)} refused key ${JSON.stringify(key)}`);
      if (handle && !unheard) {
        handlerFailed();
        refresh();
      }
      const prevented = outcome === 'prevented';
      if (prevented) return { prevented };
      const target = again(node) ?? node;
      const edit = text => { if (!target.props.readOnly && target.props[wired(target, 'onInput')]) fire(target, 'onInput', text); };
      const multiline = target.tag === 'textarea';
      if (unheard) {
        // The whole character beside the caret, or what is selected.
        const back = key === 'Backspace' || key === 'ArrowLeft', deletes = key === 'Backspace' || key === 'Delete';
        const [from, to] = start < end ? [start, end]
          : back ? [start - (/[\uDC00-\uDFFF]/.test(value[start - 1]) && start > 1 ? 2 : 1), start]
          : [start, start + (/[\uD800-\uDBFF]/.test(value[start]) && start + 1 < value.length ? 2 : 1)];
        const left = deletes ? value.slice(0, from) + value.slice(to) : value;
        if (deletes) edit(left);
        place(target, left, deletes || back ? from : to);
      } else if ((key === 'Enter' && multiline && target.props.submitOnEnter !== 1) || (key === 'Shift+Enter' && multiline)) edit(`${value.slice(0, start)}\n${value.slice(end)}`);
      else if (key === 'Enter' && target.props[wired(target, 'onSubmit')]) fire(target, 'onSubmit', value);
      return { prevented };
    },
    selectText(node, start, end = start, lines) {
      place(node, node.props[wired(node, 'value')] ?? '', start, end);
      json(node, 'onSelectionChange', { start, end, caret: null, rects: [], ...(lines ? { line: lines.line, lineCount: lines.lineCount } : {}) });
    },
    // An editor's focus always shows; a control's shows when a key moved it.
    focus: (node, { visible, relatedId } = {}) => fire(node, 'onFocus', editorTags.has(node.tag) || visible === true, relatedId),
    blur(node, { visible, relatedId } = {}) {
      if (held?.node === node) {
        releaseSpace();
        if (!node.props.onBlur) return refresh();
      }
      fire(node, 'onBlur', editorTags.has(node.tag) || visible === true, relatedId);
    },
    layout: (node, { width, height, minContentWidth, maxContentWidth, truncated = false }) => json(node, 'onLayout', { width, height, minContentWidth, maxContentWidth, truncated }),
    // Node lays nothing out, so the page point defaults to the element's own.
    // Each sends the host's report, in its own keys, so the runtime's mapping to the page's names runs.
    pointer(node, { phase, x, y, pageX = x, pageY = y, width, height, pointerId = 0, button = 'primary', pointerType = button === 'middle' ? 'mouse' : 'touch', pressure, taps, velocityX, velocityY, shiftKey, altKey, metaKey, ctrlKey, samples, timeStamp = clock }) {
      if (pointerType !== 'mouse' || phase === 'hover' || phase === 'leave') button = 'primary';
      if (button === 'middle') {
        while (node && !node.props.middleButton) {
          if (node.tag === 'webview') return;
          node = node.parent;
        }
        if (!node || phase === 'hold') return;
        taps = undefined;
      }
      json(node, 'onPointer', { phase, pointerId, button, x, y, pageX, pageY, width, height, pointer: pointerType, pressure, taps, velocityX, velocityY, shift: shiftKey, alt: altKey, meta: metaKey, ctrl: ctrlKey, samples, timeStamp });
    },
    pinch: (node, { phase = 'move', x, y, pageX = x, pageY = y, width, height, scale = 1, panX = 0, panY = 0, source = 'touch', velocityX, velocityY, timeStamp = clock }) =>
      json(node, 'onPinch', { phase, x, y, pageX, pageY, width, height, scale, dx: panX, dy: panY, pointer: source, velocityX, velocityY, timeStamp }),
    wheel: (node, { phase = 'move', x, y, pageX = x, pageY = y, width, height, deltaX = 0, deltaY = 0, momentum = false, shiftKey, altKey, metaKey, ctrlKey, timeStamp = clock }) =>
      json(node, 'onWheel', { phase, x, y, pageX, pageY, width, height, dx: deltaX, dy: deltaY, momentum, shift: shiftKey, alt: altKey, meta: metaKey, ctrl: ctrlKey, timeStamp }),
    // The host sends a step on the pointer handler, as a keyboard pointer with no position.
    adjust: (node, direction) => json(node, 'onPointer', { phase: direction, x: 0, y: 0, pageX: 0, pageY: 0, width: 0, height: 0, pointer: 'keyboard' }),
    drag: (node, event) => json(node, 'onDragEvent', event),
    reorder: (node, fromIndex, toIndex) => json(node, 'onReorder', { fromIndex, toIndex }),
    /** Files dragged from the desktop onto an `onDrop` view: `onDropOver` hears the drag come and go, then `onDrop` takes them. */
    drop(node, files, { omitted = false } = {}) {
      if (!node.props.onDrop) throw Error(`${label(node)} has no onDrop`);
      if (node.props.onDropOver) fire(node, 'onDropOver', JSON.stringify({ over: true }));
      const target = again(node) ?? node;
      if (target.props.onDropOver) fire(target, 'onDropOver', JSON.stringify({ over: false }));
      json(again(node) ?? node, 'onDrop', { files: testFiles(files), omitted: omitted ? ['files'] : [] });
    },
    /** A file drag over an `onDrop` view (`over`) or leaving it without a drop. */
    dragOver: (node, over = true) => fire(node, 'onDropOver', JSON.stringify({ over })),
    video: (node, status, events = []) => json(node, 'onVideoEvent', { status, events }),
    webview: (node, events = []) => json(node, 'onWebEvent', { events }),
    /** The Back or Escape a device sends: closes the topmost overlay; false when none was open. */
    /** A close request, as Escape (or `back`, `dismiss`) sends it. */
    escape(reason = 'escape') { const closed = host.__lingxiaEscape(reason); handlerFailed(); refresh(); return closed; },
    /** Simulates a host leave request (`"back"` or `"home"`), dispatching to `useBackHandler` and `useConfirmLeave`. */
    requestLeave(reason = 'back') { host.__lingxiaRequestLeave(reason); handlerFailed(); refresh(); },
    command(keys) { const ran = host.__lingxiaKeyCommand(keys); refresh(); return ran; },
    /**
     * Moves the clock on by `ms`. Timers that come due on the way run at their own time, in
     * order, one a callback starts included, and what they change is drawn after each due time, as on
     * a device; `useNow` re-renders when its step changes.
     */
    advance(ms) {
      if (!Number.isFinite(ms) || ms < 0) throw Error('advance takes a duration in ms, 0 or more');
      const from = shownTime, start = clock, end = shownTime + ms;
      let runs = 0;
      for (let due; (due = host.__lingxiaTimerDue()) >= 0 && due <= end;) {
        clock = start + (due - from);
        host.__lingxiaSetNow(clock);
        runs += host.__lingxiaRunTimers(due);
        const failure = host.__lingxiaTakeHandlerFailure();
        if (failure) throw Error(failure);
        if (runs > limits.timerRuns)
          throw Error(`VIEW_TIMER: more than ${limits.timerRuns} timer runs in one advance: a timer that keeps restarting itself is a busy loop`);
        refresh();
      }
      clock = start + ms; shownTime = end;
      host.__lingxiaRunTimers(end);
      if (host.__lingxiaSetNow(clock)) draw();
      refresh();
    },
    get now() { return clock; },
    rerender(next = {}) {
      if (next.channels || next.actions) throw Error('rerender: actions and channels are served from the first render');
      const { now: moved, ...view } = next;
      if (typeof moved === 'number') clock = moved;
      next = view;
      given = { ...given, ...next.env };
      current = { ...current, ...next, data: { ...current.data, ...next.data }, env: defaultEnv(given) };
      draw();
      refresh();
    },
    /** What the last render did: wire nodes sent, and component functions called (reused subtrees not counted). */
    lastRender: () => ({ nodes: nodes.length, components: host.__lingxiaLastRenderComponents() }),
    /** The other messages the page sent (`nav.go`, …), unanswered, oldest first. */
    takeRequests: () => bridge.take(),
    /** What went on the clipboard, by the page's `copy` or a field's own, oldest first; each succeeds. */
    get clipboard() { return [...clipboard]; },
    async settle() {
      for (let round = 0; round < 50; round++) {
        await new Promise(done => setImmediate(done));
        const before = bridge?.count() ?? 0;
        refresh();
        if ((bridge?.count() ?? 0) === before) { await new Promise(done => setImmediate(done)); refresh(); return; }
      }
      throw Error('settle: the page kept sending channel frames after 50 rounds');
    },
  };
}

const isStream = fn => fn?.[Symbol.toStringTag] === 'AsyncGeneratorFunction';
const wireError = error => ({ code: typeof error?.code === 'string' ? error.code : 'E_INTERNAL', message: String(error?.message ?? error),
  ...(error?.data !== undefined ? { data: JSON.parse(JSON.stringify(error.data)) } : {}), ...(typeof error?.reason === 'string' ? { reason: error.reason } : {}) });

// Plays Logic's side of the page bridge, as on a device: each action and channel is in the page's
// action catalog, so `useRead`, `useAction` and `useChannel` take them. A unary action is called
// as its request is taken (a plain return value answers at once); an `async function*` streams its
// yields and answers with its return value. The rest wait for `takeRequests`.
function serveBridge(host, actions = {}, channels = {}) {
  for (const [kind, table] of [['actions', actions], ['channels', channels]])
    for (const name of Object.keys(table)) if (typeof table[name] !== 'function') throw Error(`render: ${kind}.${name} must be a function`);
  const both = Object.keys(actions).filter(name => Object.hasOwn(channels, name));
  if (both.length) throw Error(`render: ${both.join(', ')} is both an action and a channel`);
  const names = [...Object.keys(actions), ...Object.keys(channels)];
  host.__lingxiaConfigureActions({ __names: names, __modes: Object.fromEntries(names.map(name => [name, isStream(actions[name]) ? 'stream' : 'call'])) });
  const made = runInContext('__lingxiaCreateView({}, {})', host);
  // Frames are parsed inside the page's realm, as the bridge hands them over.
  const receive = frame => {
    host.__lingxiaFrame = JSON.stringify(frame);
    try { runInContext('__lingxiaReceiveActionResponse(JSON.parse(__lingxiaFrame))', host); } finally { delete host.__lingxiaFrame; }
  };
  const copy = value => value === undefined ? undefined : JSON.parse(JSON.stringify(value));
  const open = new Map(), running = new Map(), unanswered = [];
  let handled = 0;
  const answer = (id, settled) => { if (running.delete(id)) receive({ v: 2, kind: 'res', id, ...settled }); };
  // As Logic's runtime does: the payload, then `{ signal }`, which aborts when the page cancels.
  const call = message => {
    const controller = new AbortController();
    let result;
    try { result = actions[message.method](copy(message.params), { signal: controller.signal }); } catch (error) { return receive({ v: 2, kind: 'res', id: message.id, ok: false, error: wireError(error) }); }
    if (typeof result?.then !== 'function') return receive({ v: 2, kind: 'res', id: message.id, ok: true, result: copy(result) });
    running.set(message.id, { controller });
    result.then(value => answer(message.id, { ok: true, result: copy(value) }), error => answer(message.id, { ok: false, error: wireError(error) }));
  };
  const stream = async message => {
    const controller = new AbortController();
    const items = actions[message.method](copy(message.params), { signal: controller.signal });
    running.set(message.id, { controller, items });
    try {
      for (let seq = 0; ; seq++) {
        const next = await items.next();
        if (!running.has(message.id)) return;
        if (next.done) return answer(message.id, { ok: true, result: copy(next.value) });
        receive({ v: 2, kind: 'event', id: message.id, seq, payload: copy(next.value) });
      }
    } catch (error) { answer(message.id, { ok: false, error: wireError(error) }); }
  };
  return {
    actions: made.actions,
    channels: made.channels,
    // Work still in flight counts, so `settle` waits for a pending action or stream to answer.
    count: () => handled + running.size,
    take: () => unanswered.splice(0),
    pump() {
      for (let messages; (messages = host.__lingxiaTakeViewEvents()).length;) for (const message of messages) {
        handled++;
        if (message.kind === 'req' && Object.hasOwn(actions, message.method)) {
          if (isStream(actions[message.method])) stream(message); else call(message);
        } else if (message.kind === 'cancel' && running.has(message.id)) {
          const { controller, items } = running.get(message.id);
          running.delete(message.id);
          controller.abort();
          items?.return?.(undefined);
        } else if (message.kind === 'ch.open') {
          if (!Object.hasOwn(channels, message.topic))
            throw Error(`render: the page opens ${message.topic} as a channel; serve it under channels, as ${message.topic}(params, channel) { … }`);
          const data = new Set();
          let seq = 0, settle;
          const closed = new Promise(resolve => { settle = resolve; });
          // Logic's end: one close, as either side ends it, which `closed` reports.
          const end = error => {
            if (!open.delete(message.id)) return false;
            data.clear();
            settle(Object.freeze(error === undefined ? {} : { error: Object.freeze({ name: 'LxError', ...error }) }));
            return true;
          };
          open.set(message.id, { data, end });
          receive({ v: 2, kind: 'ch.ack', id: message.id, ok: true });
          channels[message.topic](copy(message.params), {
            closed,
            send(payload) {
              if (!open.has(message.id)) throw Object.assign(Error('Channel is closed'), { code: 'BRIDGE_STREAM_CLOSED' });
              receive({ v: 2, kind: 'ch.data', id: message.id, seq: seq++, payload: copy(payload) });
            },
            close(failed) {
              const error = failed === undefined ? undefined : copy({ code: failed.code, message: failed.message ?? failed.code, reason: failed.reason, data: failed.data });
              if (!end(error)) return;
              receive(error === undefined ? { v: 2, kind: 'ch.close', id: message.id } : { v: 2, kind: 'ch.close', id: message.id, error });
            },
            onData(listener, options) {
              const signal = options?.signal;
              if (!open.has(message.id) || signal?.aborted) return () => {};
              const off = () => { data.delete(listener); signal?.removeEventListener('abort', off); };
              data.add(listener);
              signal?.addEventListener('abort', off, { once: true });
              return off;
            },
          });
        } else if (message.kind === 'ch.data') {
          for (const listener of [...open.get(message.id)?.data ?? []]) listener(copy(message.payload));
        } else if (message.kind === 'ch.close') {
          open.get(message.id)?.end(message.error === undefined ? undefined : copy(message.error));
        } else {
          if (message.kind === 'req' && (message.method === 'host.navigation.setLeaveGuard' || message.method === 'host.navigation.leave')) {
            receive({ v: 2, kind: 'res', id: message.id, ok: true });
          }
          unanswered.push(copy(message));
        }
      }
    },
  };
}

const list = items => [...new Set(items)].slice(0, 20).join(', ') + (new Set(items).size > 20 ? ', …' : '');
const label = node => `<${node.tag}${node.testId ? ` data-testid="${node.testId}"` : ''}>` +
  (textOf(node) ? ` ${JSON.stringify(textOf(node).slice(0, 40))}` : '');
// As the engine tells elements apart: by key, else by the place the page's code gives them.
function identity(node) {
  const { parent, key, props, tag } = node;
  if (!parent) return tag;
  const place = key ? `k:${key.length}:${key}` : `i:${props.childSlot ?? parent.children.indexOf(node)}`;
  return `${identity(parent)}/${place}:${tag}`;
}
function path(node) {
  const steps = [];
  for (let at = node; at; at = at.parent) steps.unshift(at.parent ? `${at.tag}[${at.parent.children.indexOf(at)}]` : at.tag);
  return steps.join(' > ');
}
