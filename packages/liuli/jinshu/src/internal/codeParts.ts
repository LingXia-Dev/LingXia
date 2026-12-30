import { COMMON_KEYWORDS, isPlainCode, tokenizeCodeLine, type CodeToken } from './codeTokens';
import { textPieces } from './longText';
import type { CodeBlock } from '../schema/types';

/** Lines one `<text>` of a code block holds; a longer block is several, and only those near the screen are built. */
const CODE_LINES = 60;

/** From this many parts on, only those near the screen are built. */
export const MANY_PARTS = 4;

export interface CodePart {
  readonly key: string;
  /** The number of its first line, from 1. */
  readonly from: number;
  readonly lines: readonly string[];
  /** It goes on with a line too long for one `<text>`, which keeps its one number. */
  readonly isRest: boolean;
}

const codePartsCache = new WeakMap<object, { readonly code: string; readonly parts: readonly CodePart[]; readonly count: number; readonly widest: number }>();

export function codeParts(block: Pick<CodeBlock, 'code'>) {
  const hit = codePartsCache.get(block);
  if (hit && hit.code === block.code) return hit;
  const parts: CodePart[] = [];
  const all = block.code.split('\n');
  let from = 1;
  let lines: string[] = [];
  let length = 0;
  let widest = 0;
  const flush = (isRest = false) => {
    if (lines.length > 0) parts.push({ key: `p${parts.length}`, from: from - lines.length, lines, isRest });
    lines = [];
    length = 0;
  };
  for (const line of all) {
    widest = Math.max(widest, line.length);
    // Three bytes a character at most, so a part's text always fits one `<text>`.
    if (lines.length >= CODE_LINES || length + line.length > 16_000) flush();
    if (line.length > 16_000) {
      textPieces(line, 48_000).forEach((piece, index) => {
        lines = [piece];
        if (index === 0) from += 1;
        flush(index > 0);
      });
      continue;
    }
    lines.push(line);
    length += line.length;
    from += 1;
  }
  flush();
  const built = { code: block.code, parts, count: all.length, widest };
  codePartsCache.set(block, built);
  return built;
}

// One <text> takes 256 runs: past this many the rest of its lines stay uncolored.
const CODE_RUNS = 220;
const runsCache = new WeakMap<CodePart, { readonly language: string | undefined; readonly runs: readonly (CodeToken & { readonly key: string })[] }>();
/** The runs a part is drawn as; plain text joins into one, so a plain part is a single one. */
export function coloredRuns(part: CodePart, language: string | undefined): readonly (CodeToken & { readonly key: string })[] {
  const hit = runsCache.get(part);
  if (hit && hit.language === language) return hit.runs;
  const runs: (CodeToken & { readonly key: string })[] = [];
  let left = CODE_RUNS;
  let plain = '';
  const flush = () => {
    if (plain !== '') runs.push({ kind: 'plain', text: plain, key: `p${runs.length}` });
    plain = '';
  };
  part.lines.forEach((line, at) => {
    if (at > 0) plain += '\n';
    if (left <= 8 || line === '') {
      plain += line || ' ';
      return;
    }
    tokenizeCodeLine(line, language, Math.min(56, left)).forEach((token, index) => {
      if (token.kind === 'plain') {
        plain += token.text;
        return;
      }
      flush();
      runs.push({ ...token, key: `l${at}-t${index}` });
      left -= 2;
    });
  });
  flush();
  runsCache.set(part, { language, runs });
  return runs;
}

// What may be colored: a comment, a string, a number, a name, or a mark that is colored in some languages.
const COLORED = /\/\/.*|\/\*.*?(?:\*\/|$)|"(?:\\.|[^"\\\n])*"?|'(?:\\.|[^'\\\n])*'?|`(?:\\.|[^`\\\n])*`?|[A-Za-z_$][\w$]*|\d[\da-fA-FxXoObB_.]*|#|--|</gm;
const mostRunsCache = new WeakMap<CodePart, number>();
/** At least as many runs as a part is drawn as, without coloring it. */
export function mostRuns(part: CodePart, language: string | undefined): number {
  if (isPlainCode(language)) return 1;
  let most = mostRunsCache.get(part);
  if (most !== undefined) return most;
  let colored = 0;
  // Names in small letters are plain, but for keywords; all else is before them in ASCII.
  for (const word of part.lines.join('\n').match(COLORED) ?? []) if (word < 'a' || COMMON_KEYWORDS.has(word.toLowerCase())) colored += 1;
  most = Math.min(CODE_RUNS + 2, 2 * colored + 1);
  mostRunsCache.set(part, most);
  return most;
}

/** The id of the part of block `id` that holds character `offset` of its code; the block's own when it is all in one. */
export function codePartId(id: string, part: CodePart): string {
  return `${id}#${part.key}`;
}
export function codePartAt(id: string, code: string, offset: number): string {
  const { parts } = codeParts({ code });
  if (parts.length === 1) return id;
  const line = code.slice(0, offset).split('\n').length;
  let at = parts[0];
  for (const part of parts) if (part.from <= line) at = part;
  return codePartId(id, at);
}
