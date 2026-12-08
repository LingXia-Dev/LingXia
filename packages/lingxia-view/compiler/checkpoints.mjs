// Abort checkpoints spliced into built View code, after esbuild so no minifier rewrites them.
import ts from 'typescript';
import rewritePattern from 'regexpu-core';

// `__lx_load` is the host's `Atomics.load`: a plain index read can be hoisted out of a loop by a JIT.
export const CHECKPOINT = 'if(__lx_load(__lx_abort,0))throw __lx_abort;';

function parse(code) {
  const file = ts.createSourceFile('view.js', code, ts.ScriptTarget.Latest, false, ts.ScriptKind.JS);
  const problem = file.parseDiagnostics?.[0];
  if (problem) {
    const { line, character } = file.getLineAndCharacterOfPosition(problem.start);
    throw Error(`View compiler: built code does not parse at ${line + 1}:${character + 1}: ${ts.flattenDiagnosticMessageText(problem.messageText, '\n')}`);
  }
  return file;
}

const isFunction = node => ts.isFunctionDeclaration(node) || ts.isFunctionExpression(node) || ts.isArrowFunction(node)
  || ts.isMethodDeclaration(node) || ts.isConstructorDeclaration(node) || ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node);
const isLoop = node => ts.isForStatement(node) || ts.isForInStatement(node) || ts.isForOfStatement(node)
  || ts.isWhileStatement(node) || ts.isDoStatement(node);

const propertyName = (node, parent) => (ts.isPropertyAccessExpression(parent) || ts.isPropertyAssignment(parent)
  || ts.isMethodDeclaration(parent) || ts.isPropertyDeclaration(parent) || ts.isGetAccessorDeclaration(parent)
  || ts.isSetAccessorDeclaration(parent)) && parent.name === node;

/**
 * Each place `file` names the abort flag, or reads `arguments` where no ordinary function binds it:
 * there it is the wrapper's, and its fourth entry is the flag. Shared with the source audit.
 */
export function reservedNames(file) {
  const found = [];
  const visit = (node, inFunction, parent) => {
    if (ts.isIdentifier(node) && !propertyName(node, parent)) {
      if (node.text === '__lx_abort' || node.text === '__lx_load') found.push({ node, message: `VIEW_RESERVED: ${node.text} belongs to the page's abort check; rename this binding` });
      else if (node.text === 'arguments' && !inFunction) found.push({ node, message: 'VIEW_RESERVED: arguments outside a function reaches the host; use rest parameters' });
    }
    const bindsArguments = isFunction(node) && !ts.isArrowFunction(node);
    ts.forEachChild(node, child => visit(child, inFunction || bindsArguments, node));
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
export function lowerPattern(pattern, flags) {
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
export function lowerPatternParts(parts, flags) {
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
function patternPieces(node, file) {
  if (ts.isStringLiteral(node)) {
    return [{ text: node.text, at: node.getStart(file), end: node.end, write: JSON.stringify }];
  }
  if (ts.isNoSubstitutionTemplateLiteral(node)) {
    return [{ text: node.text, at: node.getStart(file) + 1, end: node.end - 1, write: templateText }];
  }
  if (ts.isTemplateExpression(node)) {
    // A head opens with a backtick and ends with `${`; a middle opens with `}`; a tail ends with a backtick.
    const quasis = [node.head, ...node.templateSpans.map(span => span.literal)];
    if (quasis.some(quasi => quasi.text === undefined)) return null;
    return quasis.map(quasi => ({
      text: quasi.text,
      at: quasi.getStart(file) + 1,
      end: quasi.end - (ts.isTemplateTail(quasi) ? 1 : 2),
      write: templateText,
    }));
  }
  if (ts.isParenthesizedExpression(node)) return patternPieces(node.expression, file);
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const left = patternPieces(node.left, file), right = patternPieces(node.right, file);
    return left || right ? [...(left ?? []), ...(right ?? [])] : null;
  }
  return null;
}

/**
 * The edits that lower a regular expression literal or a `RegExp` built from fixed text, if it
 * needs any; `nested` says whether the node's children still need a visit.
 */
function loweredRegex(node, file) {
  if (ts.isRegularExpressionLiteral(node)) {
    const text = node.text;
    const close = text.lastIndexOf('/');
    const lowered = lowerPattern(text.slice(1, close), text.slice(close + 1));
    if (!lowered) return null;
    return { edits: [{ at: node.getStart(file), remove: text.length, text: `/${lowered.pattern}/${lowered.flags}` }], nested: false };
  }
  if ((ts.isNewExpression(node) || ts.isCallExpression(node)) && ts.isIdentifier(node.expression) && node.expression.text === 'RegExp') {
    const [source, flags] = node.arguments ?? [];
    if (!source || !flags || !ts.isStringLiteralLike(flags)) return null;
    if (ts.isStringLiteralLike(source)) {
      const lowered = lowerPattern(source.text, flags.text);
      if (!lowered) return null;
      const start = source.getStart(file);
      return { edits: [{ at: start, remove: flags.end - start, text: `${JSON.stringify(lowered.pattern)},${JSON.stringify(lowered.flags)}` }], nested: false };
    }
    const pieces = patternPieces(source, file);
    const lowered = pieces && lowerPatternParts(pieces.map(piece => piece.text), flags.text);
    if (!lowered) return null;
    const edits = [];
    for (const [index, piece] of pieces.entries()) {
      if (lowered[index] === piece.text) continue;
      // An edit never spans a line break, so the source map shifts columns only.
      if (/[\r\n\u2028\u2029]/.test(file.text.slice(piece.at, piece.end))) return null;
      edits.push({ at: piece.at, remove: piece.end - piece.at, text: piece.write(lowered[index]) });
    }
    return { edits, nested: true };
  }
  return null;
}

/**
 * Splices `CHECKPOINT` at the top of every loop body, the entry of every function body, the first
 * line of every `catch` and `finally` block and every class static block, and lowers Unicode
 * property escapes in literal patterns. No edit spans a line break, so `remap` keeps a source map
 * by shifting generated columns only.
 */
export function insertCheckpoints(code) {
  const file = parse(code);
  // The source audit names the author's line; this catches what reached the bundle another way.
  const [reserved] = reservedNames(file);
  if (reserved) {
    const { line, character } = file.getLineAndCharacterOfPosition(reserved.node.getStart(file));
    throw Error(`${reserved.message} (built code ${line + 1}:${character + 1})`);
  }
  const inserts = [];
  let count = 0;
  const add = (at, text, remove = 0) => inserts.push({ at, text, remove });
  const intoBlock = block => { add(block.getStart(file) + 1, CHECKPOINT); count++; };
  // A function body's directive prologue stays first.
  const intoBody = body => {
    let at = body.getStart(file) + 1, prefix = '';
    for (const statement of body.statements) {
      if (!ts.isExpressionStatement(statement) || !ts.isStringLiteral(statement.expression)) break;
      at = statement.end;
      prefix = code[at - 1] === ';' ? '' : ';';
    }
    add(at, prefix + CHECKPOINT); count++;
  };
  const visit = node => {
    const regex = loweredRegex(node, file);
    if (regex) {
      for (const edit of regex.edits) add(edit.at, edit.text, edit.remove);
      if (!regex.nested) return;
    }
    let closer = null;
    if (isFunction(node) && node.body) {
      if (ts.isBlock(node.body)) intoBody(node.body);
      else {
        // `x=>e` becomes `x=>{…return e}`; a parenthesized object literal keeps its parentheses.
        add(node.body.getStart(file), `{${CHECKPOINT}return `); count++;
        closer = node.body.end;
      }
    } else if (isLoop(node)) {
      if (ts.isBlock(node.statement)) intoBlock(node.statement);
      else {
        add(node.statement.getStart(file), `{${CHECKPOINT}`); count++;
        closer = node.statement.end;
      }
    } else if (ts.isCatchClause(node)) intoBlock(node.block);
    else if (ts.isTryStatement(node) && node.finallyBlock) intoBlock(node.finallyBlock);
    else if (ts.isClassStaticBlockDeclaration(node)) intoBlock(node.body);
    ts.forEachChild(node, visit);
    if (closer !== null) add(closer, '}');
  };
  visit(file);
  // Stable by offset: same-offset inserts keep visit order, which nests them correctly.
  const ordered = inserts.map((insert, index) => ({ ...insert, index })).sort((a, b) => a.at - b.at || a.index - b.index);
  let out = '', last = 0;
  for (const { at, text, remove } of ordered) { out += code.slice(last, at) + text; last = at + remove; }
  out += code.slice(last);
  return { code: out, count, remap: (mappings, prefixLines = 0) => remap(mappings, code, ordered, prefixLines) };
}

const isCheckpoint = node => ts.isIfStatement(node) && !node.elseStatement
  && ts.isCallExpression(node.expression) && ts.isIdentifier(node.expression.expression) && node.expression.expression.text === '__lx_load'
  && node.expression.arguments.length === 2 && ts.isIdentifier(node.expression.arguments[0]) && node.expression.arguments[0].text === '__lx_abort'
  && ts.isNumericLiteral(node.expression.arguments[1]) && node.expression.arguments[1].text === '0'
  && ts.isThrowStatement(node.thenStatement) && ts.isIdentifier(node.thenStatement.expression) && node.thenStatement.expression.text === '__lx_abort';

/** The checkpoint statements in `code`, which must parse. */
export function countCheckpoints(code) {
  let count = 0;
  const visit = node => { if (isCheckpoint(node)) count++; ts.forEachChild(node, visit); };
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

// No edit holds or removes a line break, so only generated columns on an edit's line move.
function remap(mappings, code, ordered, prefixLines) {
  const byLine = new Map();
  let line = 0, lineStart = 0, cursor = 0;
  for (const { at, text, remove } of ordered) {
    for (; cursor < at; cursor++) if (code.charCodeAt(cursor) === 10) { line++; lineStart = cursor + 1; }
    if (!byLine.has(line)) byLine.set(line, []);
    byLine.get(line).push({ column: at - lineStart, length: text.length, remove });
  }
  const lines = mappings.split(';').map((text, index) => {
    const shifts = byLine.get(index);
    if (!shifts || !text) return text;
    let previous = 0, previousOut = 0, column = 0;
    return text.split(',').map(segment => {
      if (!segment) return segment;
      const values = decodeSegment(segment);
      column = previous + values[0];
      previous = column;
      // A position an insert precedes moves past it; one a replacement covers stays at its start.
      let moved = column;
      for (const shift of shifts) {
        if (shift.remove && shift.column <= column && column < shift.column + shift.remove) moved -= column - shift.column;
        else if (shift.column <= column) moved += shift.length - shift.remove;
      }
      const out = encodeValue(moved - previousOut) + values.slice(1).map(encodeValue).join('');
      previousOut = moved;
      return out;
    }).join(',');
  });
  return ';'.repeat(prefixLines) + lines.join(';');
}
