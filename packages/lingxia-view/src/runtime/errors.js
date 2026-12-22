import { LX_ERROR_CODES } from '@lingxia/logic/error';

// Errors keep their code prefix (`VIEW_PROP: …`); render errors gain the JSX
// sites and components they passed through.
export function located(error, frame) {
  const base = error instanceof Error ? error : Error(String(error));
  explainDom(base);
  if (!base.uiFrames) {
    base.uiFrames = []; base.uiMessage = base.message;
    // The author line that threw, when the build kept a source map (dev builds).
    const site = authorSite(base.stack);
    if (site) base.uiFrames.push(site);
  }
  if (base.uiFrames.length < 12) base.uiFrames.push(frame);
  base.message = [base.uiMessage, ...base.uiFrames.map(line => `  at ${line}`)].join('\n');
  return base;
}

// The names Logic gives the same codes, which other code checks to recognize a cancel or a timeout.
const errorName = (code) => code === 'E_ABORT' ? 'AbortError' : code === 'E_TIMEOUT' ? 'TimeoutError' : 'LxError';

export function bridgeError(code, message, data, reason) {
  const error = new Error(message ?? code);
  error.name = errorName(code); error.code = code;
  if (reason !== undefined) error.reason = reason;
  if (data !== undefined) error.data = data;
  return error;
}

export { isLxError } from '@lingxia/logic/error';

/** A host's `{ code, reason?, message }` failure as the frozen `LxError` shape an element's `onError` hears. */
export const hostFailure = ({ code, reason, message }) =>
  Object.freeze(reason ? { name: errorName(code), code, reason, message } : { name: errorName(code), code, message });

const GRAMMAR = /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/;
const FRAMEWORK = new Set(LX_ERROR_CODES);
/** Upper snake case: any code a failure may carry, `BRIDGE_` and `VIEW_` included. */
export const codeShaped = code => typeof code === 'string' && GRAMMAR.test(code);
/** A code a page may fail with: the framework's, or its own outside `E_`, `BRIDGE_` and `VIEW_`. */
export const throwableCode = code => FRAMEWORK.has(code) || (codeShaped(code) && !/^(E|BRIDGE|VIEW)_/.test(code));

/**
 * The `LxError` a hook shows. A failure the View raised itself (`VIEW_*`, or no code) is
 * `E_INTERNAL`, with its own code and message in `data`; `onInternal` gets that diagnostic.
 */
export function resourceError(error, onInternal) {
  if (typeof error?.code === 'string' && !error.code.startsWith('VIEW_')) return Object.freeze({
    name: errorName(error.code), code: error.code, message: String(error.message ?? error.code),
    ...(typeof error.reason === 'string' ? { reason: error.reason } : {}),
    ...(error.data !== undefined ? { data: error.data } : {}),
  });
  let code = error?.code, message = String(error?.uiMessage ?? error?.message ?? error);
  if (typeof code !== 'string') {
    const match = message.match(/^([A-Z][A-Z0-9_]+): ([\s\S]*)$/);
    [code, message] = match ? [match[1], match[2]] : ['VIEW_ERROR', message];
  }
  onInternal?.(`${code}: ${message}`);
  return Object.freeze({ name: 'LxError', code: 'E_INTERNAL', message, data: Object.freeze({ code, message }) });
}

// Dev builds carry each script's source map: the page's (`page.js`) and the shared chunk's
// (`lx:view/…`), `{ sources, packages, mappings }`, with the View runtime's sources left out
// (`null`) and each source's package name (`null` for the lxapp's own); decoded on the first error.
const PAGE = 'page.js';
const CHUNK = /^lx:view\//;
const maps = new Map();
export function configureSourceMap(map, script = PAGE) {
  if (map) maps.set(script, { map, decoded: null }); else maps.delete(script);
}
export const configuredSourceMap = () => maps.get(PAGE)?.map ?? null;

const base64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
function decode(mappings) {
  const lines = [];
  let source = 0, line = 0, column = 0;
  for (const text of mappings.split(';')) {
    const segments = [];
    let generated = 0;
    for (const segment of text.split(',')) {
      if (!segment) continue;
      const values = [];
      let value = 0, shift = 0;
      for (const char of segment) {
        const digit = base64.indexOf(char);
        value += (digit & 31) << shift;
        if (digit & 32) shift += 5;
        else { values.push(value & 1 ? -(value >>> 1) : value >>> 1); value = 0; shift = 0; }
      }
      generated += values[0];
      if (values.length < 4) continue;
      source += values[1]; line += values[2]; column += values[3];
      segments.push([generated, source, line, column]);
    }
    lines.push(segments);
  }
  return lines;
}

// A frame's script is what precedes `:line:col`, after the engine's `(` (V8, QuickJS) or `@` (JavaScriptCore).
const FRAME = /^(.*?):(\d+):(\d+)\)?\s*$/;
function mapped(line) {
  const match = FRAME.exec(line);
  if (!match) return undefined;
  const script = match[1].slice(Math.max(match[1].lastIndexOf('('), match[1].lastIndexOf('@'), match[1].search(/\S+$/) - 1) + 1);
  // A chunk frame maps only through the chunk's own map; any other script is the page.
  const entry = maps.get(script) ?? (CHUNK.test(script) ? undefined : maps.get(PAGE));
  if (!entry) return undefined;
  entry.decoded ??= decode(entry.map.mappings);
  const segments = entry.decoded[Number(match[2]) - 1];
  if (!segments?.length) return undefined;
  const column = Number(match[3]) - 1;
  let best = segments[0];
  for (const segment of segments) if (segment[0] <= column) best = segment;
  const file = entry.map.sources[best[1]];
  if (!file) return undefined;
  return { site: `${file}:${best[2] + 1}:${best[3] + 1 + Math.max(0, column - best[0])}`, pkg: entry.map.packages?.[best[1]] ?? null };
}

/** The lxapp's or a package's frames of `stack`, outermost last, the View runtime's left out. */
function authorFrames(stack) {
  if (!maps.size || typeof stack !== 'string') return [];
  return stack.split('\n').map(mapped).filter(Boolean);
}

/** `file:line:col` of the first stack frame outside the View runtime: the lxapp's or a package's. */
export function authorSite(stack) {
  return authorFrames(stack)[0]?.site;
}

const DOM_NAME = /^(?:'?(document|window)'? is not defined|Can't find variable: (document|window))$/;
const explained = new WeakSet();

/**
 * Dev builds: a `ReferenceError` for `document` or `window` is a library taking its DOM path in a
 * worker scope. The error stays as it is; a `VIEW_DOM` warning names the package and the frames.
 */
export function explainDom(error) {
  if (!maps.size || !(error instanceof Error) || error.name !== 'ReferenceError' || explained.has(error)) return;
  const name = DOM_NAME.exec(error.uiMessage ?? error.message);
  if (!name) return;
  explained.add(error);
  const frames = authorFrames(error.stack);
  const pkg = frames.find(frame => frame.pkg)?.pkg;
  const trace = frames.length ? frames.map(frame => `  at ${frame.site}`).join('\n') : String(error.stack ?? '');
  globalThis.__lingxiaWarn?.(`VIEW_DOM: ${name[1] ?? name[2]} is not defined${pkg ? ` in package ${pkg}` : ''}: View pages are a worker scope; use the library's worker build/adapter\n${trace}`);
}

/** An error thrown outside render (a handler) gains its author line too. */
export function sited(error) {
  explainDom(error);
  if (!(error instanceof Error) || error.uiFrames) return error;
  const site = authorSite(error.stack);
  if (!site) return error;
  error.uiFrames = [site]; error.uiMessage = error.message;
  error.message = `${error.message}\n  at ${site}`;
  return error;
}
