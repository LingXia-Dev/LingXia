// Errors keep their code prefix (`VIEW_PROP: …`); render errors gain the JSX
// sites and components they passed through.
export function located(error, frame) {
  const base = error instanceof Error ? error : Error(String(error));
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

export function bridgeError(code, message, data, reason) {
  const error = new Error(message ?? code);
  error.name = 'LxError'; error.code = code;
  if (reason !== undefined) error.reason = reason;
  if (data !== undefined) error.data = data;
  return error;
}

/** Whether `error` is an `LxError`, with `code` when given. */
export function isLxError(error, code) {
  if (!error || typeof error !== 'object') return false;
  if (typeof error.code !== 'string' || error.code === '' || typeof error.message !== 'string') return false;
  return code === undefined || error.code === code;
}

/**
 * The `LxError` a hook shows. A failure the View raised itself (`VIEW_*`, or no code) is
 * `E_INTERNAL`, with its own code and message in `data`; `onInternal` gets that diagnostic.
 */
export function resourceError(error, onInternal) {
  if (typeof error?.code === 'string' && !error.code.startsWith('VIEW_')) return Object.freeze({
    code: error.code, message: String(error.message ?? error.code),
    ...(typeof error.reason === 'string' ? { reason: error.reason } : {}),
    ...(error.data !== undefined ? { data: error.data } : {}),
  });
  let code = error?.code, message = String(error?.uiMessage ?? error?.message ?? error);
  if (typeof code !== 'string') {
    const match = message.match(/^([A-Z][A-Z0-9_]+): ([\s\S]*)$/);
    [code, message] = match ? [match[1], match[2]] : ['VIEW_ERROR', message];
  }
  onInternal?.(`${code}: ${message}`);
  return Object.freeze({ code: 'E_INTERNAL', message, data: Object.freeze({ code, message }) });
}

// Dev builds carry the page bundle's source map: `{ sources, mappings }`, with
// the View runtime's sources left out (`null`), decoded on the first error.
let sourceMap = null, decoded = null;
export function configureSourceMap(map) { sourceMap = map; decoded = null; }

const base64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
function decode() {
  const lines = [];
  let source = 0, line = 0, column = 0;
  for (const text of sourceMap.mappings.split(';')) {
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

/** `file:line:col` of the first stack frame outside the View runtime: the lxapp's or a package's. */
export function authorSite(stack) {
  if (!sourceMap || typeof stack !== 'string') return undefined;
  decoded ??= decode();
  for (const match of stack.matchAll(/:(\d+):(\d+)\)?\s*$/gm)) {
    const segments = decoded[Number(match[1]) - 1];
    if (!segments?.length) continue;
    const column = Number(match[2]) - 1;
    let best = segments[0];
    for (const segment of segments) if (segment[0] <= column) best = segment;
    const file = sourceMap.sources[best[1]];
    if (file) return `${file}:${best[2] + 1}:${best[3] + 1 + Math.max(0, column - best[0])}`;
  }
  return undefined;
}

/** An error thrown outside render (a handler) gains its author line too. */
export function sited(error) {
  if (!(error instanceof Error) || error.uiFrames) return error;
  const site = authorSite(error.stack);
  if (!site) return error;
  error.uiFrames = [site]; error.uiMessage = error.message;
  error.message = `${error.message}\n  at ${site}`;
  return error;
}
