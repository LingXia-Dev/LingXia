/** Spacing between CJK and Latin text: typesetting an app may apply to a document, as ops. */
import { isInlineRun } from './helpers.ts';
import { isShown, textFields } from './textFields.ts';
import { unreadableIn } from './upgrade.ts';
import type { AnyJinshuOp, Inline, InlineMarks, JinshuDocument, JinshuRegistry } from './types.ts';

type Kind = 'cjk' | 'latin' | 'other';
interface Token {
  readonly at: number;
  readonly end: number;
  readonly kind: Kind;
}

const CJK_CHAR = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;
const LATIN_CHAR = /[\p{Script=Latin}0-9]/u;
const kindOfChar = (ch: string): Kind => (CJK_CHAR.test(ch) ? 'cjk' : LATIN_CHAR.test(ch) ? 'latin' : 'other');

function charTokens(text: string, offset: number, out: Token[], kind?: Kind): void {
  let at = offset;
  for (const ch of text) {
    out.push({ at, end: at + ch.length, kind: kind ?? kindOfChar(ch) });
    at += ch.length;
  }
}

/** Where a space goes between CJK and Latin text touching it: just after the left one. */
function spacePoints(tokens: readonly Token[]): number[] {
  const out: number[] = [];
  for (let i = 1; i < tokens.length; i++) {
    const [prev, tok] = [tokens[i - 1], tokens[i]];
    if ((prev.kind === 'cjk' && tok.kind === 'latin') || (prev.kind === 'latin' && tok.kind === 'cjk')) out.push(prev.end);
  }
  return out;
}

/** A space to insert into a field's runs: its offset, and the marks both neighbors share. */
interface SpaceInsert {
  readonly at: number;
  readonly marks: InlineMarks;
}

/** Where `runs` need a space between CJK and Latin text; inline code, math and atoms are left alone. */
function cjkSpaceInserts(runs: readonly Inline[]): SpaceInsert[] {
  const tokens: Token[] = [];
  const marksAt: InlineMarks[] = [];
  let at = 0;
  for (const item of runs) {
    if (isInlineRun(item)) {
      const before = tokens.length;
      charTokens(item.text, at, tokens, item.code ? 'other' : undefined);
      const { text: _text, ...marks } = item;
      for (let i = before; i < tokens.length; i++) marksAt[i] = marks;
      at += item.text.length;
    } else {
      tokens.push({ at, end: at + 1, kind: 'other' });
      marksAt.push({});
      at += 1;
    }
  }
  const index = new Map(tokens.map((t, i) => [t.end, i]));
  return spacePoints(tokens).map(point => {
    const left = marksAt[index.get(point)!];
    const right = marksAt[index.get(point)! + 1];
    const shared: Record<string, unknown> = {};
    for (const [key, value] of Object.entries(left)) if ((right as Record<string, unknown>)[key] === value) shared[key] = value;
    return { at: point, marks: shared as InlineMarks };
  });
}

/**
 * The ops that put a space between CJK and Latin text touching it in `doc`, or in the blocks
 * `blockIds` names (top-level ids); one op per place, so the length is how many. Inline code,
 * math, atoms and link targets are left alone; a document that needs none gives `[]`.
 * Custom blocks are left alone too unless `registry` can read them.
 */
export function spaceCjkOps(doc: JinshuDocument, options: { readonly blockIds?: readonly string[]; readonly registry?: JinshuRegistry } = {}): AnyJinshuOp[] {
  const only = options.blockIds && new Set(options.blockIds);
  const unreadable = options.registry && unreadableIn(doc, options.registry);
  const ops: AnyJinshuOp[] = [];
  for (const top of doc.blocks) {
    if (only && !only.has(top.id)) continue;
    for (const field of textFields(top)) {
      if (!field.runs || !isShown(field, unreadable)) continue;
      // Last first, so each offset still points where it was found.
      for (const { at, marks } of cjkSpaceInserts(field.runs).reverse()) ops.push({ op: 'text', target: field.target, from: at, to: at, insert: [{ ...marks, text: ' ' }] });
    }
  }
  return ops;
}
