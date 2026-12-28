import { jinshuText } from '../i18n/text';
import { ACCENTS, BLACKBOARD, SUB_MAP, SUPER_MAP, SYMBOLS, parseLatex, spacingOf, type MathNode } from './mathParse';

/** Names in `@jinshu.math.symbol` of the signs a screen reader would skip or misread. */
const SIGNS: Readonly<Record<string, string>> = {
  '=': 'equals', '+': 'plus', '−': 'minus', '±': 'plusMinus', '∓': 'minusPlus', '×': 'times', '·': 'dot', '÷': 'divide', '/': 'divide', '∗': 'star', '⋆': 'star', '∘': 'compose',
  '<': 'less', '>': 'greater', '≤': 'atMost', '≥': 'atLeast', '≠': 'notEqual', '≈': 'approx', '≡': 'equivalent', '≅': 'congruent', '∼': 'similar', '≃': 'similar', '∝': 'proportional', '≪': 'muchLess', '≫': 'muchGreater',
  '→': 'to', '←': 'left', '↔': 'both', '⇒': 'implies', '⇐': 'impliedBy', '⇔': 'iff', '↦': 'mapsTo', '⇌': 'reversible', '↑': 'up', '↓': 'down',
  '∈': 'in', '∉': 'notIn', '∋': 'contains', '⊂': 'subset', '⊃': 'superset', '⊆': 'subsetEqual', '⊇': 'supersetEqual', '∪': 'union', '∩': 'intersect', '∖': 'without', '∅': 'empty',
  '∀': 'forAll', '∃': 'exists', '∄': 'notExists', '¬': 'not', '∧': 'and', '∨': 'or', '∴': 'therefore', '∵': 'because',
  '∠': 'angle', '∡': 'angle', '△': 'triangle', '⊥': 'perpendicular', '∥': 'parallel', '°': 'degrees', '∂': 'partial', '∇': 'nabla', '∞': 'infinity', '…': 'dots', '⋯': 'dots', '⋮': 'dots', '⋱': 'dots',
  '⊕': 'circlePlus', '⊗': 'circleTimes', '⊖': 'circleMinus',
  '(': 'open', ')': 'close', '[': 'openSquare', ']': 'closeSquare', '{': 'openBrace', '}': 'closeBrace', '|': 'bar', '‖': 'doubleBar', '!': 'factorial', "'": 'prime',
  'ℝ': 'reals', 'ℕ': 'naturals', 'ℤ': 'integers', 'ℚ': 'rationals', 'ℂ': 'complexes', 'ℜ': 'realPart', 'ℑ': 'imaginaryPart', 'ℏ': 'hBar',
};

/** Greek by name, which every voice can say. */
const GREEK = new Map(Object.entries(SYMBOLS).flatMap(([name, sign]) => (/^[\u0370-\u03ff]$/.test(sign) ? [[sign, name.replace(/^var/, '')] as const] : [])));
const BIG_OPS = new Map(['sum', 'prod', 'coprod', 'int', 'iint', 'iiint', 'oint', 'bigcup', 'bigcap'].map(name => [SYMBOLS[name], name]));
const MARKS = new Map(Object.entries(ACCENTS).flatMap(([name, mark]) => (name.startsWith('wide') ? [] : [[mark, name] as const])));
const LETTERS = new Map(Object.entries(BLACKBOARD).map(([letter, drawn]) => [drawn, letter]));
const DIGITS = new Map([...Object.entries(SUB_MAP), ...Object.entries(SUPER_MAP)].map(([plain, small]) => [small, plain]));

const FUNCTIONS = new Set(['sin', 'cos', 'tan', 'cot', 'sec', 'csc', 'arcsin', 'arccos', 'arctan', 'log', 'ln', 'exp', 'det', 'dim', 'gcd', 'lcm']);

const math = (key: string, args?: Readonly<Record<string, unknown>>) => jinshuText(`@jinshu.math.${key}`, args);
const joined = (words: readonly string[]) => words.filter(Boolean).join(' ').replace(/\s+/g, ' ').trim();

function sign(value: string): string {
  const letter = GREEK.get(value);
  if (letter) return /^[A-Z]/.test(letter) ? math('capital', { letter }) : letter;
  const name = SIGNS[value];
  return name ? math('symbol', { name }) : (LETTERS.get(value) ?? DIGITS.get(value) ?? value);
}

function word(node: Extract<MathNode, { kind: 'text' }>): string {
  const value = node.value.trim();
  if (node.isUnknown) return value.slice(1);
  if (FUNCTIONS.has(value)) return math('function', { name: value });
  const accent = MARKS.get(value.slice(-1));
  if (accent) return math('accent', { accent, base: sign(value.slice(0, -1)) });
  if ([...value].length === 1) return sign(value);
  // A word set upright is read as it stands, down to small digits and arrows (H₂ + O₂ → H₂O).
  if (node.italic === false) return joined([...value].map(ch => DIGITS.get(ch) ?? (ch === '→' ? math('symbol', { name: 'yields' }) : ch === '⇌' ? sign(ch) : ch)).join('').split(' '));
  return joined([...value].map(sign));
}

/** Reads as one term, so no words are needed to say where it ends. */
const isTerm = (nodes: readonly MathNode[]): boolean => nodes.length <= 1 && nodes.every(n => n.kind === 'text' || n.kind === 'op' || (n.kind === 'script' && isTerm(n.sup ?? []) && isTerm(n.sub ?? [])));
const long = (nodes: readonly MathNode[]) => (isTerm(nodes) ? 'no' : 'yes');

function script(node: Extract<MathNode, { kind: 'script' }>): string {
  let base = spoken([node.base]);
  if (node.sub) {
    const sub = spoken(node.sub);
    base = node.base.kind === 'text' && node.base.value.trim() === 'log' ? math('logBase', { base: sub }) : math('sub', { base, sub, long: long(node.sub) });
  }
  if (!node.sup) return base;
  const [only] = node.sup.length === 1 ? node.sup : [];
  // An angle or a temperature, and a derivative.
  if (only?.kind === 'op' && (only.value === '∘' || only.value === '°')) return joined([base, sign('°')]);
  if (only?.kind === 'text' && only.value === "'") return joined([base, sign("'")]);
  const power = spoken(node.sup);
  return math('power', { base, power, kind: power === '2' ? 'square' : power === '3' ? 'cube' : 'other' });
}

function spoken(nodes: readonly MathNode[]): string {
  const spacing = spacingOf(nodes);
  return joined(nodes.map((node, index) => {
    switch (node.kind) {
      case 'text':
        return word(node);
      case 'op':
        return node.value === '−' && spacing[index] === null ? math('symbol', { name: 'negative' }) : sign(node.value);
      case 'frac': {
        const [top, bottom] = [spoken(node.num), spoken(node.den)];
        return node.noBar ? math('binomial', { n: top, k: bottom }) : math('fraction', { top, bottom, long: isTerm(node.num) && isTerm(node.den) ? 'no' : 'yes' });
      }
      case 'sqrt': {
        const root = node.index ? spoken(node.index) : '2';
        return math('root', { index: root, kind: root === '2' ? 'square' : root === '3' ? 'cube' : 'other', body: spoken(node.body), long: long(node.body) });
      }
      case 'overline':
        return math('over', { base: spoken(node.body) });
      case 'underline':
        return spoken(node.body);
      case 'xarrow':
        return math('arrow', { direction: node.dir, above: spoken([...node.above, ...(node.below ?? [])]) });
      case 'script':
        return script(node);
      case 'bigop':
        return math('operator', {
          name: BIG_OPS.get(node.symbol) ?? node.symbol,
          bounds: node.sub ? (node.sup ? 'range' : 'below') : 'none',
          from: node.sub ? spoken(node.sub) : '',
          to: node.sup ? spoken(node.sup) : '',
        });
      case 'env': {
        const rows = node.rows.map(row => row.map(spoken));
        const pause = math('rowSeparator');
        if (node.envName === 'cases') return math('cases', { count: rows.length, rows: rows.map(row => joined(row)).join(pause) });
        if (!node.envName.endsWith('matrix')) return rows.map(row => joined(row)).join(pause);
        return math('matrix', { rows: rows.length, columns: Math.max(0, ...rows.map(row => row.length)), body: rows.map((row, at) => math('matrixRow', { row: at + 1, cells: row.join(jinshuText('@jinshu.format.separator')) })).join(pause) });
      }
    }
  }));
}

/** A LaTeX formula in words of the page's language, for a screen reader: `\frac{1}{x^2}` is "1 over x squared". Call it in render. */
export function spokenMath(latex: string): string {
  return spoken(parseLatex(latex)) || latex;
}
