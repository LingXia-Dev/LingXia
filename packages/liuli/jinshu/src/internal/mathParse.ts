/** LaTeX math read into parts, the text of an inline formula, and what a displayed one takes to draw. */
import { wholeAt } from './wholeText.ts';

export const SYMBOLS: Readonly<Record<string, string>> = {
  // Greek lowercase
  alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ε', varepsilon: 'ε',
  zeta: 'ζ', eta: 'η', theta: 'θ', vartheta: 'ϑ', iota: 'ι', kappa: 'κ', lambda: 'λ',
  mu: 'μ', nu: 'ν', xi: 'ξ', pi: 'π', varpi: 'ϖ', rho: 'ρ', varrho: 'ϱ',
  sigma: 'σ', varsigma: 'ς', tau: 'τ', upsilon: 'υ', phi: 'φ', varphi: 'φ',
  chi: 'χ', psi: 'ψ', omega: 'ω',
  // Greek uppercase
  Gamma: 'Γ', Delta: 'Δ', Theta: 'Θ', Lambda: 'Λ', Xi: 'Ξ', Pi: 'Π',
  Sigma: 'Σ', Upsilon: 'Υ', Phi: 'Φ', Psi: 'Ψ', Omega: 'Ω',
  // Operators & relations
  infty: '∞', pm: '±', mp: '∓', times: '×', div: '÷', cdot: '·', ast: '∗', star: '⋆', circ: '∘', bullet: '•',
  oplus: '⊕', otimes: '⊗', ominus: '⊖',
  le: '≤', leq: '≤', ge: '≥', geq: '≥', ne: '≠', neq: '≠', approx: '≈',
  equiv: '≡', cong: '≅', sim: '∼', simeq: '≃', propto: '∝', ll: '≪', gg: '≫',
  // Arrows
  to: '→', rightarrow: '→', leftarrow: '←', leftrightarrow: '↔',
  Rightarrow: '⇒', Leftarrow: '⇐', Leftrightarrow: '⇔', implies: '⇒', iff: '⇔',
  mapsto: '↦', uparrow: '↑', downarrow: '↓', rightleftharpoons: '⇌',
  // Set & logic
  in: '∈', notin: '∉', ni: '∋', subset: '⊂', supset: '⊃', subseteq: '⊆', supseteq: '⊇',
  cup: '∪', cap: '∩', setminus: '∖', emptyset: '∅', varnothing: '∅',
  mid: '∣', vert: '|', Vert: '‖', lbrace: '{', rbrace: '}', langle: '⟨', rangle: '⟩', lfloor: '⌊', rfloor: '⌋', lceil: '⌈', rceil: '⌉', prime: '′',
  forall: '∀', exists: '∃', nexists: '∄', neg: '¬', lnot: '¬', land: '∧', wedge: '∧', lor: '∨', vee: '∨',
  therefore: '∴', because: '∵',
  // Geometry & physics
  angle: '∠', measuredangle: '∡', triangle: '△', perp: '⊥', parallel: '∥', degree: '°',
  partial: '∂', nabla: '∇', hbar: 'ℏ', ell: 'ℓ', aleph: 'ℵ', Re: 'ℜ', Im: 'ℑ',
  // Dots & spacing
  ldots: '…', dots: '…', cdots: '⋯', vdots: '⋮', ddots: '⋱',
  quad: '  ', qquad: '    ',
  // Big ops fallback
  sum: '∑', prod: '∏', coprod: '∐', int: '∫', iint: '∬', iiint: '∭', oint: '∮',
  bigcup: '⋃', bigcap: '⋂',
};

export const BLACKBOARD: Readonly<Record<string, string>> = {
  A: '𝔸', B: '𝔹', C: 'ℂ', D: '𝔻', E: '𝔼', F: '𝔽', G: '𝔾', H: 'ℍ',
  I: '𝕀', J: '𝕁', K: '𝕂', L: '𝕃', M: '𝕄', N: 'ℕ', O: '𝕆', P: 'ℙ',
  Q: 'ℚ', R: 'ℝ', S: '𝕊', T: '𝕋', U: '𝕌', V: '𝕍', W: '𝕎', X: '𝕏',
  Y: '𝕐', Z: 'ℤ',
};

const UPRIGHT_FUNCS = new Set([
  'sin', 'cos', 'tan', 'cot', 'sec', 'csc', 'arcsin', 'arccos', 'arctan',
  'sinh', 'cosh', 'tanh', 'coth', 'log', 'ln', 'lg', 'exp', 'det', 'dim',
  'gcd', 'lcm', 'Pr', 'deg', 'ker', 'hom', 'arg', 'mod', 'bmod',
]);

// How a formula is set, which has no part of its own here.
const STYLES = new Set(['displaystyle', 'textstyle', 'scriptstyle', 'scriptscriptstyle', 'limits', 'nolimits', 'nonumber', 'notag']);

const LIMIT_FUNCS = new Set(['lim', 'limsup', 'liminf', 'max', 'min', 'sup', 'inf', 'argmax', 'argmin']);
const BIG_OPS = new Set(['int', 'iint', 'iiint', 'oint', 'sum', 'prod', 'coprod', 'bigcup', 'bigcap']);

export const ACCENTS: Readonly<Record<string, string>> = {
  hat: '\u0302',
  widehat: '\u0302',
  bar: '\u0304',
  tilde: '\u0303',
  widetilde: '\u0303',
  vec: '\u20D7',
  dot: '\u0307',
  ddot: '\u0308',
};

export const SUPER_MAP: Readonly<Record<string, string>> = {
  '0': '⁰', '1': '¹', '2': '²', '3': '³', '4': '⁴', '5': '⁵', '6': '⁶', '7': '⁷', '8': '⁸', '9': '⁹',
  '+': '⁺', '-': '⁻', '−': '⁻', '=': '⁼', '(': '⁽', ')': '⁾',
  a: 'ᵃ', b: 'ᵇ', c: 'ᶜ', d: 'ᵈ', e: 'ᵉ', f: 'ᶠ', g: 'ᵍ', h: 'ʰ', i: 'ⁱ', j: 'ʲ',
  k: 'ᵏ', l: 'ˡ', m: 'ᵐ', n: 'ⁿ', o: 'ᵒ', p: 'ᵖ', r: 'ʳ', s: 'ˢ', t: 'ᵗ', u: 'ᵘ',
  v: 'ᵛ', w: 'ʷ', x: 'ˣ', y: 'ʸ', z: 'ᶻ',
};

export const SUB_MAP: Readonly<Record<string, string>> = {
  '0': '₀', '1': '₁', '2': '₂', '3': '₃', '4': '₄', '5': '₅', '6': '₆', '7': '₇', '8': '₈', '9': '₉',
  '+': '₊', '-': '₋', '−': '₋', '=': '₌', '(': '₍', ')': '₎',
  a: 'ₐ', e: 'ₑ', h: 'ₕ', i: 'ᵢ', j: 'ⱼ', k: 'ₖ', l: 'ₗ', m: 'ₘ', n: 'ₙ',
  o: 'ₒ', p: 'ₚ', r: 'ᵣ', s: 'ₛ', t: 'ₜ', u: 'ᵤ', v: 'ᵥ', x: 'ₓ',
};

export function mapChars(text: string, table: Readonly<Record<string, string>>): string | null {
  let out = '';
  for (const ch of text) {
    if (ch === ' ') { out += ' '; continue; }
    const mapped = table[ch];
    if (!mapped) return null;
    out += mapped;
  }
  return out;
}

/** Formats `\ce{...}` chemical formulas & equations (e.g. `2H2 + O2 -> 2H2O`, `Fe^2+`, `H2SO4`). */
function formatChemistry(raw: string): string {
  let s = raw
    .replace(/<=>/g, ' ⇌ ')
    .replace(/->/g, ' → ')
    .replace(/<-/g, ' ← ');
  // Charges like ^2+, ^-, ^{2-}
  s = s.replace(/\^\{([^}]+)\}|\^([0-9]*[+-])/g, (_m, g1: string | undefined, g2: string | undefined) => {
    const body = g1 ?? g2 ?? '';
    return mapChars(body, SUPER_MAP) ?? `^${body}`;
  });
  // Stoichiometric subscripts after element symbol or closing paren: H2 -> H₂, (OH)2 -> (OH)₂
  s = s.replace(/([A-Za-z)\]])([0-9]+)/g, (_m, prev: string, digits: string) => {
    return prev + (mapChars(digits, SUB_MAP) ?? digits);
  });
  return s.replace(/\s{2,}/g, ' ').trim();
}

export type MathNode =
  | { readonly kind: 'text'; readonly value: string; readonly italic?: boolean; readonly bold?: boolean; /** A command that is not known, as it is written. */ readonly isUnknown?: boolean }
  | { readonly kind: 'op'; readonly value: string }
  | { readonly kind: 'frac'; readonly num: readonly MathNode[]; readonly den: readonly MathNode[]; readonly noBar?: boolean }
  | { readonly kind: 'sqrt'; readonly index?: readonly MathNode[]; readonly body: readonly MathNode[] }
  | { readonly kind: 'overline' | 'underline'; readonly body: readonly MathNode[] }
  | { readonly kind: 'xarrow'; readonly dir: 'right' | 'left'; readonly above: readonly MathNode[]; readonly below?: readonly MathNode[] }
  | { readonly kind: 'script'; readonly base: MathNode; readonly sup?: readonly MathNode[]; readonly sub?: readonly MathNode[] }
  | { readonly kind: 'bigop'; readonly symbol: string; readonly isTextOp?: boolean; readonly sup?: readonly MathNode[]; readonly sub?: readonly MathNode[] }
  | { readonly kind: 'env'; readonly envName: string; readonly rows: readonly (readonly (readonly MathNode[])[])[] };

/** Fractions, roots and braces in one another: each is some elements deep, and a page takes 128. */
const MOST_LEVELS = 12;
class TooDeep extends Error {}

class LatexParser {
  private pos = 0;
  private readonly src: string;
  private level: number;

  constructor(src: string, level = 0) {
    this.src = src.trim();
    this.level = level;
  }

  /** What `read` gives, one level further in. */
  private inside<T>(read: () => T): T {
    if (this.level >= MOST_LEVELS) throw new TooDeep();
    this.level += 1;
    const out = read();
    this.level -= 1;
    return out;
  }

  private eof(): boolean {
    return this.pos >= this.src.length;
  }

  /** The whole character here, with what is joined to it; '' at the end. */
  private charAt(): string {
    let end = this.pos + 1;
    while (end < this.src.length && end - this.pos < 24 && wholeAt(this.src, end) !== end) end += 1;
    return this.src.slice(this.pos, end);
  }

  private skipWs(): void {
    while (!this.eof() && /\s/.test(this.src[this.pos])) this.pos += 1;
  }

  private readOptionalBracket(): MathNode[] | undefined {
    this.skipWs();
    if (this.src[this.pos] !== '[') return undefined;
    this.pos += 1;
    const nodes = this.inside(() => this.parseSequence(']'));
    if (this.src[this.pos] === ']') this.pos += 1;
    return nodes;
  }

  private readGroup(): MathNode[] {
    return this.inside(() => this.groupAt());
  }

  private groupAt(): MathNode[] {
    this.skipWs();
    if (this.src[this.pos] === '{') {
      this.pos += 1;
      const nodes = this.parseSequence('}');
      if (this.src[this.pos] === '}') this.pos += 1;
      return nodes;
    }
    const single = this.parseAtom();
    return single ? [single] : [];
  }

  private readRawBraceText(): string {
    this.skipWs();
    if (this.src[this.pos] !== '{') return '';
    this.pos += 1;
    let depth = 1;
    const start = this.pos;
    while (!this.eof() && depth > 0) {
      if (this.src[this.pos] === '{') depth += 1;
      else if (this.src[this.pos] === '}') depth -= 1;
      if (depth > 0) this.pos += 1;
    }
    const text = this.src.slice(start, this.pos);
    if (this.src[this.pos] === '}') this.pos += 1;
    return text;
  }

  private parseEnvironment(envName: string): MathNode {
    const endTag = `\\end{${envName}}`;
    const endIdx = this.src.indexOf(endTag, this.pos);
    const body = endIdx >= 0 ? this.src.slice(this.pos, endIdx) : this.src.slice(this.pos);
    this.pos = endIdx >= 0 ? endIdx + endTag.length : this.src.length;

    // Split rows by `\\` (respecting brace depth)
    const rawRows: string[] = [];
    let cur = '';
    let depth = 0;
    for (let i = 0; i < body.length; i++) {
      if (body[i] === '{') depth += 1;
      else if (body[i] === '}') depth = Math.max(0, depth - 1);
      if (depth === 0 && body[i] === '\\' && body[i + 1] === '\\') {
        rawRows.push(cur.trim());
        cur = '';
        i += 1;
        continue;
      }
      cur += body[i];
    }
    if (cur.trim().length > 0) rawRows.push(cur.trim());

    const rows = rawRows.map(rowStr => {
      const cols: string[] = [];
      let cell = '';
      let d = 0;
      for (let i = 0; i < rowStr.length; i++) {
        if (rowStr[i] === '{') d += 1;
        else if (rowStr[i] === '}') d = Math.max(0, d - 1);
        if (d === 0 && rowStr[i] === '&') {
          cols.push(cell.trim());
          cell = '';
          continue;
        }
        cell += rowStr[i];
      }
      cols.push(cell.trim());
      return cols.map(c => this.inside(() => new LatexParser(c, this.level).parseSequence()));
    });

    return { kind: 'env', envName, rows };
  }

  parseSequence(stopChar?: string): MathNode[] {
    const nodes: MathNode[] = [];
    while (!this.eof()) {
      this.skipWs();
      if (this.eof() || (stopChar && this.src[this.pos] === stopChar)) break;
      const atom = this.parseAtom();
      if (!atom) break;

      let sub: MathNode[] | undefined;
      let sup: MathNode[] | undefined;
      while (!this.eof()) {
        this.skipWs();
        if (this.src[this.pos] === '_' && !sub) {
          this.pos += 1;
          sub = this.readGroup();
        } else if (this.src[this.pos] === '^' && !sup) {
          this.pos += 1;
          sup = this.readGroup();
        } else {
          break;
        }
      }

      if (atom.kind === 'bigop') {
        nodes.push({ ...atom, ...(sub ? { sub } : {}), ...(sup ? { sup } : {}) });
      } else if (sub || sup) {
        nodes.push({ kind: 'script', base: atom, ...(sub ? { sub } : {}), ...(sup ? { sup } : {}) });
      } else {
        nodes.push(atom);
      }
    }
    return nodes;
  }

  private parseAtom(): MathNode | null {
    this.skipWs();
    if (this.eof()) return null;
    const ch = this.src[this.pos];

    if (ch === '{') {
      this.pos += 1;
      const inner = this.inside(() => this.parseSequence('}'));
      if (this.src[this.pos] === '}') this.pos += 1;
      if (inner.length === 1) return inner[0];
      return { kind: 'text', value: nodesToInlineString(inner) };
    }

    if (ch === '\\') {
      this.pos += 1;
      if (this.eof()) return null;
      const next = this.src[this.pos];
      if (!/[a-zA-Z]/.test(next)) {
        const char = this.charAt();
        this.pos += char.length;
        if (next === ',' || next === ';' || next === ':' || next === ' ') return { kind: 'text', value: ' ' };
        if (next === '!') return { kind: 'text', value: '' };
        if (next === '|') return { kind: 'op', value: '‖' };
        return { kind: 'text', value: char };
      }
      const start = this.pos;
      while (!this.eof() && /[a-zA-Z]/.test(this.src[this.pos])) this.pos += 1;
      const cmd = this.src.slice(start, this.pos);

      if (cmd === 'begin') {
        const envName = this.readRawBraceText();
        return this.parseEnvironment(envName);
      }
      if (cmd === 'frac' || cmd === 'dfrac' || cmd === 'tfrac') {
        const num = this.readGroup();
        const den = this.readGroup();
        return { kind: 'frac', num, den };
      }
      if (cmd === 'binom' || cmd === 'dbinom' || cmd === 'tbinom') {
        const num = this.readGroup();
        const den = this.readGroup();
        return { kind: 'frac', num, den, noBar: true };
      }
      if (cmd === 'sqrt') {
        const index = this.readOptionalBracket();
        const body = this.readGroup();
        return { kind: 'sqrt', ...(index ? { index } : {}), body };
      }
      if (cmd === 'overline' || cmd === 'overrightarrow') {
        return { kind: 'overline', body: this.readGroup() };
      }
      if (cmd === 'underline') {
        return { kind: 'underline', body: this.readGroup() };
      }
      if (cmd === 'xrightarrow' || cmd === 'xleftarrow') {
        const below = this.readOptionalBracket();
        const above = this.readGroup();
        return { kind: 'xarrow', dir: cmd === 'xrightarrow' ? 'right' : 'left', above, ...(below ? { below } : {}) };
      }
      if (cmd === 'ce') {
        return { kind: 'text', value: formatChemistry(this.readRawBraceText()), italic: false };
      }
      if (cmd === 'mathbb') {
        const raw = this.readRawBraceText();
        const mapped = [...raw].map(c => BLACKBOARD[c] ?? c).join('');
        return { kind: 'text', value: mapped, italic: false };
      }
      if (cmd === 'mathbf' || cmd === 'boldsymbol' || cmd === 'bm') {
        return { kind: 'text', value: nodesToInlineString(this.readGroup()), italic: false, bold: true };
      }
      if (cmd === 'text' || cmd === 'mathrm' || cmd === 'operatorname' || cmd === 'textrm' || cmd === 'mathsf' || cmd === 'mathtt' || cmd === 'mathit' || cmd === 'textit' || cmd === 'textbf') {
        return { kind: 'text', value: this.readRawBraceText(), italic: false };
      }
      if (cmd === 'mathcal' || cmd === 'mathscr') {
        return { kind: 'text', value: this.readRawBraceText(), italic: true };
      }
      if (cmd in ACCENTS) {
        const base = nodesToInlineString(this.readGroup());
        return { kind: 'text', value: base + ACCENTS[cmd], italic: true };
      }
      if (cmd === 'left' || cmd === 'right' || cmd === 'big' || cmd === 'Big' || cmd === 'bigg') {
        this.skipWs();
        if (!this.eof()) {
          if (this.src[this.pos] === '\\') {
            this.pos += 1;
            const d = this.charAt();
            this.pos += d.length;
            return { kind: 'text', value: d === '|' ? '‖' : d };
          }
          const delim = this.charAt();
          this.pos += delim.length;
          return delim === '.' ? { kind: 'text', value: '' } : { kind: 'text', value: delim };
        }
        return { kind: 'text', value: '' };
      }
      if (BIG_OPS.has(cmd)) {
        return { kind: 'bigop', symbol: SYMBOLS[cmd] ?? cmd };
      }
      if (LIMIT_FUNCS.has(cmd)) {
        return { kind: 'bigop', symbol: cmd, isTextOp: true };
      }
      if (UPRIGHT_FUNCS.has(cmd)) {
        return { kind: 'text', value: `${cmd} `, italic: false };
      }
      if (cmd in SYMBOLS) {
        return { kind: 'op', value: SYMBOLS[cmd] };
      }
      if (STYLES.has(cmd)) return { kind: 'text', value: '' };
      return { kind: 'text', value: `\\${cmd}`, italic: false, isUnknown: true };
    }

    if ('+-=<>(),[]|/:!'.includes(ch)) {
      this.pos += 1;
      return { kind: 'op', value: ch === '-' ? '−' : ch };
    }

    if (/[0-9.]/.test(ch)) {
      const start = this.pos;
      while (!this.eof() && /[0-9.]/.test(this.src[this.pos])) this.pos += 1;
      return { kind: 'text', value: this.src.slice(start, this.pos), italic: false };
    }

    const char = this.charAt();
    this.pos += char.length;
    return { kind: 'text', value: char, italic: /[a-zA-Z]/.test(char) };
  }
}

// TeX's atom classes for spacing: a relation takes a thick space each side, a binary operator a medium one.
const RELATIONS = new Set('=<>≤≥≠≈≡≅∼≃∝≪≫→←↔⇒⇐⇔↦↑↓⇌∈∉∋⊂⊃⊆⊇⊥∥:'.split(''));
const BINARIES = new Set('+−±∓×÷·∗⋆∘•⊕⊗⊖∪∩∖∧∨'.split(''));
type Spacing = 'rel' | 'bin' | null;

/** The space around each atom of a row: a binary with nothing to its left, or after a relation or operator, is a sign. */
export function spacingOf(nodes: readonly MathNode[]): Spacing[] {
  const out: Spacing[] = [];
  nodes.forEach((n, i) => {
    const value = n.kind === 'op' ? n.value : '';
    if (RELATIONS.has(value)) out.push('rel');
    else if (BINARIES.has(value)) {
      const prev = i > 0 ? nodes[i - 1] : undefined;
      const isSign = prev === undefined || out[i - 1] !== null || (prev.kind === 'op' && '(,[|'.includes(prev.value)) || i === nodes.length - 1;
      out.push(isSign ? null : 'bin');
    } else out.push(null);
  });
  return out;
}

export function nodesToInlineString(nodes: readonly MathNode[]): string {
  let out = '';
  const spacing = spacingOf(nodes);
  for (const [i, n] of nodes.entries()) {
    switch (n.kind) {
      case 'text':
        out += n.value;
        break;
      case 'op':
        out += spacing[i] ? ` ${n.value} ` : n.value;
        break;
      case 'frac':
        out += n.noBar
          ? `C(${nodesToInlineString(n.num)}, ${nodesToInlineString(n.den)})`
          : `(${nodesToInlineString(n.num)})/(${nodesToInlineString(n.den)})`;
        break;
      case 'sqrt': {
        const idx = n.index ? (mapChars(nodesToInlineString(n.index), SUPER_MAP) ?? nodesToInlineString(n.index)) : '';
        out += `${idx}√(${nodesToInlineString(n.body)})`;
        break;
      }
      case 'overline':
      case 'underline':
        out += nodesToInlineString(n.body);
        break;
      case 'xarrow':
        out += ` ${n.dir === 'right' ? '→' : '←'} `;
        break;
      case 'bigop': {
        const sub = n.sub ? nodesToInlineString(n.sub) : '';
        const sup = n.sup ? nodesToInlineString(n.sup) : '';
        const subM = sub ? (mapChars(sub, SUB_MAP) ?? `_${sub}`) : '';
        const supM = sup ? (mapChars(sup, SUPER_MAP) ?? `^${sup}`) : '';
        out += `${n.symbol}${subM}${supM} `;
        break;
      }
      case 'script': {
        const base = nodesToInlineString([n.base]);
        const sub = n.sub ? nodesToInlineString(n.sub) : '';
        const sup = n.sup ? nodesToInlineString(n.sup) : '';
        const subM = sub ? (mapChars(sub, SUB_MAP) ?? `_${sub}`) : '';
        const supM = sup ? (mapChars(sup, SUPER_MAP) ?? `^${sup}`) : '';
        out += `${base}${subM}${supM}`;
        break;
      }
      case 'env':
        out += n.rows.map(r => r.map(nodesToInlineString).join(', ')).join('; ');
        break;
    }
  }
  return out.replace(/\s{2,}/g, ' ').trim();
}

const MATH_CACHE_MAX = 256;
const MATH_CACHE_MAX_LEN = 2048;
const parsedLatexCache = new Map<string, readonly MathNode[]>();
const inlineLatexCache = new Map<string, string>();

function parsed(latex: string): readonly MathNode[] {
  try {
    return new LatexParser(latex).parseSequence();
  } catch (error) {
    if (error instanceof TooDeep) return [];
    throw error;
  }
}

/** The parts of a formula; none when they lie too deep in one another to be drawn. */
export function parseLatex(latex: string): readonly MathNode[] {
  if (latex.length > MATH_CACHE_MAX_LEN) return parsed(latex);
  const cached = parsedLatexCache.get(latex);
  if (cached !== undefined) {
    parsedLatexCache.delete(latex);
    parsedLatexCache.set(latex, cached);
    return cached;
  }
  const nodes = parsed(latex);
  if (parsedLatexCache.size >= MATH_CACHE_MAX) {
    const oldest = parsedLatexCache.keys().next().value;
    if (oldest !== undefined) parsedLatexCache.delete(oldest);
  }
  parsedLatexCache.set(latex, nodes);
  return nodes;
}

/** Converts inline LaTeX (e.g. `E = mc^2`, `\ce{H2SO4}`, `\mathbb{R}^n`) into clean Unicode math text. */
export function formatInlineLatex(latex: string): string {
  if (latex.length <= MATH_CACHE_MAX_LEN) {
    const cached = inlineLatexCache.get(latex);
    if (cached !== undefined) {
      inlineLatexCache.delete(latex);
      inlineLatexCache.set(latex, cached);
      return cached;
    }
  }
  const formatted = nodesToInlineString(parseLatex(latex)) || latex;
  if (latex.length <= MATH_CACHE_MAX_LEN) {
    if (inlineLatexCache.size >= MATH_CACHE_MAX) {
      const oldest = inlineLatexCache.keys().next().value;
      if (oldest !== undefined) inlineLatexCache.delete(oldest);
    }
    inlineLatexCache.set(latex, formatted);
  }
  return formatted;
}

/** Letters and signs alone, drawn as one small text. */
export const isFlat = (nodes: readonly MathNode[]): boolean =>
  nodes.every(
    node =>
      node.kind === 'text' ||
      node.kind === 'op' ||
      (node.kind === 'script' && isFlat([node.base]) && (!node.sup || isFlat(node.sup)) && (!node.sub || isFlat(node.sub))),
  );

interface MathWeight { readonly nodes: number; readonly px: number; /** How deep its parts lie in one another. */ readonly levels?: number; /** Too long to draw. */ readonly isWritten?: true }

/** The heights of a line: of a formula itself, of the parts of a fraction, and of a script. */
const [LINE, COMPACT, SCRIPT] = [24, 18, 16];
/** The height of a sum's or a brace's sign. */
const SIGN = 40;

/** `nodes` side by side, in `own` elements more, `px` taller than the tallest of them. */
function rowWeight(nodes: readonly MathNode[], line: number, own = 0, px = 0): MathWeight {
  let [count, tallest] = [own, line];
  for (const node of nodes) {
    const weight = nodeWeight(node, line);
    count += weight.nodes;
    tallest = Math.max(tallest, weight.px);
  }
  return { nodes: count, px: tallest + px };
}

/** The elements `renderMathNodes` draws one part as, and how tall in lines of `line` px. */
function nodeWeight(node: MathNode, line: number): MathWeight {
  switch (node.kind) {
    case 'text':
      return { nodes: 1, px: line };
    case 'op':
      return { nodes: node.value === '−' ? 3 : 1, px: line };
    case 'frac': {
      const [num, den] = [rowWeight(node.num, COMPACT), rowWeight(node.den, COMPACT)];
      return { nodes: num.nodes + den.nodes + (node.noBar ? 6 : 5), px: num.px + den.px + (node.noBar ? 2 : 5) };
    }
    case 'sqrt':
      return rowWeight(node.body, line, node.index ? 5 : 3, 1);
    case 'overline':
    case 'underline':
      return rowWeight(node.body, line, 1, 1);
    case 'xarrow': {
      const [above, below] = [rowWeight(node.above, COMPACT, 3), node.below ? rowWeight(node.below, COMPACT, 1) : { nodes: 0, px: 0 }];
      return { nodes: above.nodes + below.nodes, px: above.px + below.px + line };
    }
    case 'bigop': {
      const [sup, sub] = [node.sup, node.sub].map(limit => (limit ? rowWeight(limit, COMPACT) : { nodes: node.isTextOp ? 0 : 1, px: node.isTextOp ? 0 : SCRIPT }));
      if (node.isTextOp) return { nodes: 2 + (node.sub ? 1 + sub.nodes : 0), px: line + sub.px };
      const hasLimits = node.sup !== undefined || node.sub !== undefined;
      return { nodes: 2 + (hasLimits ? 3 + sup.nodes + sub.nodes : 0), px: Math.max(SIGN, hasLimits ? sup.px + sub.px + 4 : 0) };
    }
    case 'script': {
      const base = nodeWeight(node.base, line);
      const scripts = [node.sup, node.sub].flatMap(script => (script ? [isFlat(script) ? { nodes: 2, px: SCRIPT } : rowWeight(script, COMPACT, 1)] : []));
      const px = scripts.reduce((total, script) => total + script.px, scripts.length > 1 ? 4 : -4);
      return { nodes: scripts.reduce((total, script) => total + script.nodes, base.nodes + 2), px: Math.max(base.px, px) };
    }
    case 'env': {
      const { left, right } = envDelimiters(node.envName);
      const edge = (kind: string | null) => (kind === null ? 0 : kind === '‖' ? 3 : 1);
      let [nodes, px] = [2 + edge(left) + edge(right), 6 * (node.rows.length - 1) + 4];
      for (const row of node.rows) {
        const cells = row.map(cell => rowWeight(cell, line, 1));
        nodes += cells.reduce((total, cell) => total + cell.nodes, 1);
        px += Math.max(line, ...cells.map(cell => cell.px));
      }
      return { nodes, px: left === '{' || right === '}' ? Math.max(SIGN, px) : px };
    }
  }
}

const levelsOf = (nodes: readonly MathNode[]): number => nodes.reduce((most, node) => {
  if (node.kind === 'text' || node.kind === 'op') return most;
  const inner = Object.values(node).flatMap(part => (Array.isArray(part) ? (node.kind === 'env' ? part.flat() : [part]) : typeof part === 'object' ? [[part]] : []));
  return Math.max(most, ...inner.map(part => 1 + levelsOf(part as readonly MathNode[])));
}, 0);

/** The most nodes one formula is drawn with; a longer one is shown as written. */
export const MOST_MATH = 2_400;
/** Past this, one part alone can be more than one `<text>` holds. */
const MOST_LATEX = 20_000;
const mathWeights = new Map<string, MathWeight>();

/** The nodes a formula is drawn with, and about how tall it is; counted once for each text. */
export function mathWeight(latex: string): MathWeight {
  let weight = mathWeights.get(latex);
  if (!weight) {
    const nodes = latex.length > MOST_LATEX ? [] : parseLatex(latex);
    weight = rowWeight(nodes, LINE, 1);
    weight = { ...weight, levels: levelsOf(nodes) };
    if (nodes.length === 0 || weight.nodes > MOST_MATH) weight = { nodes: 2, px: 24 * Math.ceil(latex.length / 80), isWritten: true };
    if (mathWeights.size >= 4 * MATH_CACHE_MAX) mathWeights.clear();
    mathWeights.set(latex, weight);
  }
  return weight;
}

export function envDelimiters(envName: string): { left: string | null; right: string | null } {
  switch (envName) {
    case 'pmatrix': return { left: '(', right: ')' };
    case 'bmatrix': return { left: '[', right: ']' };
    case 'Bmatrix': return { left: '{', right: '}' };
    case 'vmatrix': return { left: '|', right: '|' };
    case 'Vmatrix': return { left: '‖', right: '‖' };
    case 'cases': return { left: '{', right: null };
    default: return { left: null, right: null };
  }
}
