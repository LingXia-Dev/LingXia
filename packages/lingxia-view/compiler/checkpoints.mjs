// Abort checkpoints spliced into built View code, after esbuild so no minifier rewrites them.
import rewritePattern from 'regexpu-core';
import {
  at,
  forEachChild,
  isFunctionLike,
  isNumericLiteral,
  isRegExpLiteral,
  isStringLike,
  isStringLiteral,
  isTypeNode,
  parseSource,
  stringValue,
} from './source.mjs';
import { randomInt, readFile, realpath, packagePath } from './host.mjs';

// `__lx_b` counts down to the host's `__lx_cp`, which reads the flag with `Atomics.load` and refills
// it: a flag read at every checkpoint cost JIT code twice its time. Both are the host's realm-global
// `let`s, which no View code can name and no page can reach by eval.
export const CHECKPOINT = 'if(--__lx_b<0&&__lx_cp())throw __lx_abort;';
const RESERVED = new Set(['__lx_abort', '__lx_b', '__lx_cp']);

/**
 * The directive that marks a function of the runtime's WebGPU binding as bounded: it never runs
 * page code and its loops end, so it takes no checkpoint. Random per compiler process, and
 * stripped from the output, so page code cannot forge it and builds stay reproducible. A shuffle
 * of fixed letters: esbuild names minified bindings by character frequency, which a random
 * multiset of letters would move between builds.
 */
export const BOUNDED = `lx:bounded:${shuffle('abcdefghijklmnopqrstuvwxyz012345')}`;

function shuffle(text) {
  const letters = [...text];
  for (let i = letters.length - 1; i > 0; i--) {
    const j = randomInt(i + 1);
    [letters[i], letters[j]] = [letters[j], letters[i]];
  }
  return letters.join('');
}

// The binding's modules: the encoder and the classes on the per-call hot path.
const BOUNDED_DIR = packagePath('src/runtime/webgpu/');
const boundedDirs = (async () => [BOUNDED_DIR, await realpath(BOUNDED_DIR).then(dir => `${dir}/`, () => BOUNDED_DIR)].map(dir => dir.toLowerCase()))();

/** Whether `path` is a module of the runtime's WebGPU binding. */
export async function isBoundedModule(path) {
  const lower = path.toLowerCase().split('\\').join('/');
  return (await boundedDirs).some(dir => lower.startsWith(dir.split('\\').join('/')));
}

/** `code` with `BOUNDED` opening every function body; `x=>e` becomes `x=>{"…";return e}`. */
export function markBounded(code) {
  const file = parseSource('bounded.js', code, { lang: 'js', sourceType: 'module', throwOnError: true });
  const inserts = [];
  const mark = JSON.stringify(BOUNDED);
  const visit = node => {
    let closer = null;
    if (isFunctionLike(node) && node.body) {
      if (node.body.type === 'BlockStatement') inserts.push({ at: node.body.start + 1, text: `${mark};` });
      else { inserts.push({ at: node.body.start, text: `{${mark};return ` }); closer = node.body.end; }
    }
    forEachChild(node, visit);
    if (closer !== null) inserts.push({ at: closer, text: '}' });
  };
  visit(file);
  const ordered = inserts.map((insert, index) => ({ ...insert, index })).sort((a, b) => a.at - b.at || a.index - b.index);
  let out = '', last = 0;
  for (const { at, text } of ordered) { out += code.slice(last, at) + text; last = at; }
  return out + code.slice(last);
}

/** The esbuild plugin that marks the binding's modules bounded as they load. */
export const boundedRuntime = {
  name: 'lingxia-bounded-runtime',
  setup(builder) {
    builder.onLoad({ filter: /[\\/]runtime[\\/]webgpu[\\/].+\.js$/ }, async ({ path }) => {
      if (!(await isBoundedModule(path))) return undefined;
      return { contents: markBounded(await readFile(path, 'utf8')), loader: 'js' };
    });
  },
};

const isBoundedDirective = statement =>
  statement.type === 'ExpressionStatement' &&
  isStringLiteral(statement.expression) &&
  stringValue(statement.expression) === BOUNDED;

function parse(code) {
  return parseSource('view.js', code, { lang: 'js', sourceType: 'commonjs', throwOnError: true });
}

const isLoop = node =>
  node.type === 'ForStatement' ||
  node.type === 'ForInStatement' ||
  node.type === 'ForOfStatement' ||
  node.type === 'WhileStatement' ||
  node.type === 'DoWhileStatement';

const isPropertyName = (node, parent) =>
  Boolean(
    parent && (
      (parent.type === 'MemberExpression' && parent.property === node && !parent.computed) ||
      (parent.type === 'Property' && parent.key === node && !parent.computed) ||
      ((parent.type === 'MethodDefinition' || parent.type === 'PropertyDefinition' || parent.type === 'AccessorProperty') && parent.key === node && !parent.computed)
    ),
  );

/**
 * Each place `file` names the abort check's bindings, or reads `arguments` where no ordinary function binds it:
 * there it is the wrapper's, and its fourth entry is the flag. Shared with the source audit.
 */
export function reservedNames(file) {
  const found = [];
  const visit = (node, inFunction, parent) => {
    if (isTypeNode(node)) return;
    if (node.type === 'Identifier' && !isPropertyName(node, parent)) {
      if (RESERVED.has(node.name)) {
        found.push({ node, message: `VIEW_RESERVED: ${node.name} belongs to the page's abort check; rename this binding` });
      } else if (node.name === 'arguments' && !inFunction) {
        found.push({ node, message: 'VIEW_RESERVED: arguments outside a function reaches the host; use rest parameters' });
      }
    }
    const bindsArguments = isFunctionLike(node) && node.type !== 'ArrowFunctionExpression';
    forEachChild(node, child => visit(child, inFunction || bindsArguments, node));
  };
  visit(file, false, undefined);
  return found;
}

const PROPERTY_ESCAPE = /\\[pP]\{/;

/**
 * `pattern` with its Unicode property escapes spelled out as code point ranges, and the flags
 * that keep its meaning; `null` when it has none. HarmonyOS's JSVM rejects `\p{…}` as a syntax
 * error, which would fail the whole module.
 */
function lowerPattern(pattern, flags) {
  if (!PROPERTY_ESCAPE.test(pattern) || !/[uv]/.test(flags)) return null;
  const sets = flags.includes('v');
  const lowered = rewritePattern(pattern, flags, {
    unicodePropertyEscapes: 'transform',
    ...(sets ? { unicodeSetsFlag: 'transform' } : {}),
  });
  return { pattern: lowered, flags: sets ? flags.replace('v', 'u') : flags };
}

/**
 * The pieces of a pattern built at run time, with each property escape in their fixed text spelled
 * out, or `null` when there is none. An interpolation is taken to stay in the class it sits in, as
 * an escaped character list does.
 */
function lowerPatternParts(parts, flags) {
  if (!parts.some(part => PROPERTY_ESCAPE.test(part)) || !/[uv]/.test(flags)) return null;
  const sets = flags.includes('v');
  let depth = 0;
  return parts.map(part => {
    let out = '';
    for (let at = 0; at < part.length; at++) {
      const char = part[at];
      if (char === '\\') {
        const escape = /^\\[pP]\{[^}]*\}/.exec(part.slice(at));
        if (!escape) { out += part.slice(at, at + 2); at++; continue; }
        const lowered = rewritePattern(`[${escape[0]}]`, flags, { unicodePropertyEscapes: 'transform' });
        // A u class takes the ranges as members; a v class takes a nested class.
        out += depth > 0 && !sets ? lowered.slice(1, -1) : lowered;
        at += escape[0].length - 1;
      } else if (char === '[' && (depth === 0 || sets)) { depth++; out += char; }
      else if (char === ']' && depth > 0) { depth--; out += char; }
      else out += char;
    }
    return out;
  });
}

const templateText = text => text.replace(/\\|`|\$\{/g, match => `\\${match}`);

/**
 * The fixed pieces of a pattern argument, each with the source range its text is written back
 * to, or `null` when it has none. Run-time operands and interpolations are left in place.
 */
function patternPieces(node) {
  if (isStringLiteral(node)) {
    return [{ text: node.value, at: node.start, end: node.end, write: JSON.stringify }];
  }
  if (node.type === 'TemplateLiteral') {
    if (node.quasis.some(quasi => quasi.value.cooked == null)) return null;
    return node.quasis.map(quasi => ({
      text: quasi.value.cooked,
      at: quasi.start,
      end: quasi.end,
      write: templateText,
    }));
  }
  if (node.type === 'ParenthesizedExpression') return patternPieces(node.expression);
  if (node.type === 'BinaryExpression' && node.operator === '+') {
    const left = patternPieces(node.left), right = patternPieces(node.right);
    return left || right ? [...(left ?? []), ...(right ?? [])] : null;
  }
  return null;
}

/**
 * The edits that lower a regular expression literal or a `RegExp` built from fixed text, if it
 * needs any; `nested` says whether the node's children still need a visit.
 */
function loweredRegex(node) {
  if (isRegExpLiteral(node)) {
    const lowered = lowerPattern(node.regex.pattern, node.regex.flags);
    if (!lowered) return null;
    return { edits: [{ at: node.start, remove: node.end - node.start, text: `/${lowered.pattern}/${lowered.flags}` }], nested: false };
  }
  if ((node.type === 'NewExpression' || node.type === 'CallExpression') && node.callee.type === 'Identifier' && node.callee.name === 'RegExp') {
    const [source, flags] = node.arguments ?? [];
    if (!source || !flags || !isStringLike(flags)) return null;
    const flagsText = stringValue(flags);
    if (isStringLike(source)) {
      const lowered = lowerPattern(stringValue(source), flagsText);
      if (!lowered) return null;
      return { edits: [{ at: source.start, remove: flags.end - source.start, text: `${JSON.stringify(lowered.pattern)},${JSON.stringify(lowered.flags)}` }], nested: false };
    }
    const pieces = patternPieces(source);
    const lowered = pieces && lowerPatternParts(pieces.map(piece => piece.text), flagsText);
    if (!lowered) return null;
    const edits = [];
    for (const [index, piece] of pieces.entries()) {
      if (lowered[index] === piece.text) continue;
      edits.push({ at: piece.at, remove: piece.end - piece.at, text: piece.write(lowered[index]) });
    }
    return { edits, nested: true };
  }
  return null;
}

function patternText(node) {
  if (isStringLiteral(node)) return node.value;
  if (node.type !== 'TemplateElement') return;
  const tag = node.parent?.parent?.tag;
  return tag?.object?.name === 'String' && tag.property?.name === 'raw' ? node.value.raw : node.value.cooked;
}

function hasProperty(text) {
  for (const [escape] of text.matchAll(/\\\\|\\[pP]\{[A-Za-z0-9_=]+\}/g)) {
    if (escape.length === 2) continue;
    try { lowerPattern(escape, 'v'); return true; } catch { /* Unknown property. */ }
  }
  return false;
}

// Use the pre-edit positions, before checkpoints and expanded ranges move later columns.
export function patternSites(remaining, map, files, fallback) {
  if (!remaining.length) return [];
  if (map) {
    let source = 0, line = 0, column = 0;
    const lines = map.mappings.split(';').map(text => {
      let generated = 0;
      const segments = [];
      for (const segment of text.split(',')) {
        if (!segment) continue;
        const [delta, file, row, col] = decodeSegment(segment);
        generated += delta;
        if (file === undefined) continue;
        source += file; line += row; column += col;
        segments.push({ generated, source, line, column });
      }
      return segments;
    });
    return remaining.map(point => {
      const segments = lines[point.line] ?? [];
      const best = segments.findLast(segment => segment.generated <= point.character) ?? segments[0];
      const file = best && map.sources[best.source];
      return file ? `${file}:${best.line + 1}:${best.column + 1}` : fallback;
    });
  }
  // Minified bundles have no map. Match surviving values against the original modules.
  const texts = new Set(remaining.map(point => point.text)), sites = [];
  for (const file of files) {
    if (!file || !PROPERTY_ESCAPE.test(file.text)) continue;
    const lowered = new Set();
    const visit = node => {
      if (isTypeNode(node)) return;
      if (node.callee?.name === 'RegExp' && isStringLike(node.arguments?.[1]) && /[uv]/.test(stringValue(node.arguments[1])))
        for (const piece of patternPieces(node.arguments[0]) ?? []) lowered.add(piece.at);
      if (texts.has(patternText(node)) && !lowered.has(node.start)) sites.push(at(node));
      forEachChild(node, visit);
    };
    visit(file);
  }
  return sites.length ? sites : [fallback];
}

/**
 * Splices `CHECKPOINT` at the top of every loop body, the entry of every function body, the first
 * line of every `catch` and `finally` block and every class static block, and lowers Unicode
 * property escapes in literal patterns; `remap` carries a source map of `code` over to the result.
 */
export function insertCheckpoints(code) {
  const file = parse(code);
  // The source audit names the author's line; this catches what reached the bundle another way.
  const [reserved] = reservedNames(file);
  if (reserved) {
    const { line, character } = file.getLineAndCharacterOfPosition(reserved.node.start);
    throw Error(`${reserved.message} (built code ${line + 1}:${character + 1})`);
  }
  const inserts = [], remaining = [], lowered = new Set();
  let count = 0;
  const add = (at, text, remove = 0) => inserts.push({ at, text, remove });
  const intoBlock = block => { add(block.start + 1, CHECKPOINT); count++; };
  // A function body's directive prologue stays first.
  const intoBody = body => {
    let at = body.start + 1, prefix = '';
    for (const statement of body.body) {
      if (statement.type !== 'ExpressionStatement' || !isStringLiteral(statement.expression)) break;
      at = statement.end;
      prefix = code[at - 1] === ';' ? '' : ';';
    }
    add(at, prefix + CHECKPOINT);
    count++;
  };
  const visit = (node, bounded) => {
    const regex = loweredRegex(node);
    if (regex) {
      for (const edit of regex.edits) {
        add(edit.at, edit.text, edit.remove);
        lowered.add(edit.at);
      }
      if (!regex.nested) return;
    }
    const text = patternText(node);
    if (text && !lowered.has(node.start) && PROPERTY_ESCAPE.test(text) && hasProperty(text))
      remaining.push({ text, ...file.getLineAndCharacterOfPosition(node.start) });
    let closer = null;
    // A bounded function (the WebGPU binding's own) takes no checkpoint, nor do its loops; its
    // marker goes. A nested function is checked again: only the binding's own carry the marker.
    // Lowered class fields can precede it in a constructor, so any top statement of the body counts.
    const marker = isFunctionLike(node) && node.body && node.body.type === 'BlockStatement'
      ? node.body.body.find(isBoundedDirective)
      : undefined;
    if (isFunctionLike(node)) bounded = !!marker;
    if (marker) {
      let from = marker.start, to = marker.end;
      // A marker on a line of its own goes with its line.
      const lineStart = code.lastIndexOf('\n', from - 1) + 1, lineEnd = code.indexOf('\n', to);
      if (!code.slice(lineStart, from).trim() && lineEnd >= 0 && !code.slice(to, lineEnd).trim()) { from = lineStart; to = lineEnd + 1; }
      add(from, '', to - from);
    }
    else if (bounded) { /* inside a bounded function */ }
    else if (isFunctionLike(node) && node.body) {
      if (node.body.type === 'BlockStatement') intoBody(node.body);
      else {
        // `x=>e` becomes `x=>{…return e}`; a parenthesized object literal keeps its parentheses.
        add(node.body.start, `{${CHECKPOINT}return `);
        count++;
        closer = node.body.end;
      }
    } else if (isLoop(node)) {
      if (node.body.type === 'BlockStatement') intoBlock(node.body);
      else {
        add(node.body.start, `{${CHECKPOINT}`);
        count++;
        closer = node.body.end;
      }
    } else if (node.type === 'CatchClause') {
      intoBlock(node.body);
    } else if (node.type === 'TryStatement' && node.finalizer) {
      intoBlock(node.finalizer);
    } else if (node.type === 'StaticBlock') {
      const brace = code.indexOf('{', node.start);
      if (brace !== -1) { add(brace + 1, CHECKPOINT); count++; }
    }
    forEachChild(node, child => visit(child, bounded));
    if (closer !== null) add(closer, '}');
  };
  visit(file, false);
  // Stable by offset: same-offset inserts keep visit order, which nests them correctly.
  const ordered = inserts.map((insert, index) => ({ ...insert, index })).sort((a, b) => a.at - b.at || a.index - b.index);
  let out = '', last = 0;
  for (const { at, text, remove } of ordered) { out += code.slice(last, at) + text; last = at + remove; }
  out += code.slice(last);
  return { code: out, count, remaining, remap: (mappings, prefixLines = 0) => remap(mappings, code, out, ordered, prefixLines) };
}

const isIdentifier = (node, name) => node?.type === 'Identifier' && node.name === name;
/** `if(--__lx_b<0&&__lx_cp())throw __lx_abort;` */
const isCheckpoint = node =>
  node.type === 'IfStatement' &&
  !node.alternate &&
  node.test.type === 'LogicalExpression' &&
  node.test.operator === '&&' &&
  node.test.left.type === 'BinaryExpression' &&
  node.test.left.operator === '<' &&
  node.test.left.left.type === 'UpdateExpression' &&
  node.test.left.left.prefix &&
  node.test.left.left.operator === '--' &&
  isIdentifier(node.test.left.left.argument, '__lx_b') &&
  isNumericLiteral(node.test.left.right) &&
  node.test.left.right.value === 0 &&
  node.test.right.type === 'CallExpression' &&
  isIdentifier(node.test.right.callee, '__lx_cp') &&
  node.test.right.arguments.length === 0 &&
  node.consequent.type === 'ThrowStatement' &&
  isIdentifier(node.consequent.argument, '__lx_abort');

/** The checkpoint statements in `code`, which must parse. */
export function countCheckpoints(code) {
  let count = 0;
  const visit = node => { if (isCheckpoint(node)) count++; forEachChild(node, visit); };
  visit(parse(code));
  return count;
}

const BASE64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

function decodeSegment(text) {
  const values = [];
  let value = 0, shift = 0;
  for (const char of text) {
    const digit = BASE64.indexOf(char);
    value += (digit & 31) << shift;
    if (digit & 32) shift += 5;
    else { values.push(value & 1 ? -(value >>> 1) : value >>> 1); value = 0; shift = 0; }
  }
  return values;
}

function encodeValue(value) {
  let vlq = value < 0 ? (-value << 1) | 1 : value << 1, out = '';
  do {
    let digit = vlq & 31;
    vlq >>>= 5;
    if (vlq) digit |= 32;
    out += BASE64[digit];
  } while (vlq);
  return out;
}

const lineStarts = text => {
  const starts = [0];
  for (let at = 0; at < text.length; at++) if (text.charCodeAt(at) === 10) starts.push(at + 1);
  return starts;
};

// A lowered pattern piece may span lines and change how many it takes, so each mapped position goes
// through the edits as an offset; positions stay in order, so one pass over both lists does.
function remap(mappings, code, out, ordered, prefixLines) {
  const from = lineStarts(code), to = lineStarts(out), lines = [];
  let edit = 0, delta = 0, line = 0;
  // The fields after the column are relative across the whole map.
  const fields = [0, 0, 0, 0], written = [0, 0, 0, 0];
  mappings.split(';').forEach((text, generated) => {
    let column = 0;
    for (const segment of text.split(',')) {
      if (!segment) continue;
      const values = decodeSegment(segment);
      column += values[0];
      for (let i = 1; i < values.length; i++) fields[i - 1] += values[i];
      const offset = (from[generated] ?? code.length) + column;
      for (; edit < ordered.length && ordered[edit].at + ordered[edit].remove <= offset; edit++) delta += ordered[edit].text.length - ordered[edit].remove;
      // A position an insert precedes moves past it; one a replacement covers stays at its start.
      const next = ordered[edit];
      const moved = next && next.remove && next.at <= offset ? next.at + delta : offset + delta;
      while (line + 1 < to.length && to[line + 1] <= moved) line++;
      (lines[line] ??= []).push([moved - to[line], ...fields.slice(0, values.length - 1)]);
    }
  });
  const encoded = [];
  for (let at = 0; at < lines.length; at++) {
    let previous = 0;
    encoded.push((lines[at] ?? []).map(([column, ...rest]) => {
      let text = encodeValue(column - previous);
      previous = column;
      rest.forEach((value, i) => { text += encodeValue(value - written[i]); written[i] = value; });
      return text;
    }).join(','));
  }
  return ';'.repeat(prefixLines) + encoded.join(';');
}
