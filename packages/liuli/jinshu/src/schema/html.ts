// Pasted HTML (a web page, a word processor) read into Jinshu blocks. The HTML is untrusted: only a
// fixed set of structure and marks is kept, written as Jinshu Markup and read back by `markupToBlocks`,
// so links pass the same validation as an agent's. Everything else unwraps to its text or is dropped.
import { markupToBlocks } from './markup.ts';
import { documentToMarkdown, linkedBlocks, readBlocks } from './markdown.ts';
import { MAX_LIST_DEPTH, MAX_QUOTE_DEPTH } from './fields.ts';
import { createDocument, plainText, table } from './helpers.ts';
import { Copy, newUnsaid, partsIn, Said, saidBy, type Unsaid } from './pastedCopy.ts';
import { looksLikeMarkdown, pastedTextToBlocks, plainBlocks } from './pastedText.ts';
import { TYPED_RE, visibleText } from './pastedWords.ts';
import { cellsFromTabs } from '../internal/textTools.ts';
import { checkDocument, validateLink, validateSrc } from './validate.ts';
import type { CheckOptions, HighlightTone, Inline, JinshuBlock, JinshuFormat, TableBlock } from './types.ts';

interface HtmlNode {
  readonly tag: string;
  readonly attributes: Readonly<Record<string, string>>;
  readonly children: (HtmlNode | string)[];
}

// Skipped with everything inside.
const DROPPED = new Set([
  'head', 'script', 'style', 'title', 'template', 'noscript', 'iframe', 'object', 'embed', 'svg', 'canvas',
  'audio', 'video', 'select', 'textarea', 'button', 'frameset', 'frame', 'noembed', 'noframes', 'applet', 'xml',
]);
// Their body is text up to the closing tag, never markup.
const RAW_TEXT = new Set(['script', 'style', 'textarea', 'title', 'xmp', 'noscript', 'iframe', 'noembed', 'noframes']);
const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);
const BLOCK = new Set([
  'address', 'article', 'aside', 'blockquote', 'center', 'dd', 'details', 'dialog', 'div', 'dl', 'dt', 'fieldset', 'figcaption',
  'figure', 'footer', 'form', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hgroup', 'hr', 'li', 'main', 'nav', 'ol', 'p', 'pre',
  'section', 'summary', 'table', 'tbody', 'td', 'tfoot', 'th', 'thead', 'tr', 'ul', 'body', 'html', 'caption',
]);
// An open `<p>` closes when one of these starts, as in HTML.
const CLOSES_P = new Set([...BLOCK].filter(t => !['td', 'th', 'tr', 'tbody', 'thead', 'tfoot', 'caption', 'body', 'html', 'dd', 'dt'].includes(t)));
const MAX_DEPTH = 200;
/** Columns a table keeps; a page can ask for any number with `colspan`. */
const MAX_COLUMNS = 100;
// Word's list marker (the bullet or number it draws) sits between these conditionals; the reader keeps
// it as this element so a list paragraph can tell an ordered list from a bulleted one.
const WORD_MARKER = '#word-marker';

const ENTITIES: Readonly<Record<string, string>> = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', ensp: ' ', emsp: ' ', thinsp: ' ', shy: '',
  mdash: '—', ndash: '–', hellip: '…', lsquo: '‘', rsquo: '’', ldquo: '“', rdquo: '”', laquo: '«', raquo: '»',
  bull: '•', middot: '·', copy: '©', reg: '®', trade: '™', deg: '°', times: '×', divide: '÷', euro: '€', pound: '£',
  yen: '¥', cent: '¢', sect: '§', para: '¶', plusmn: '±', larr: '←', rarr: '→', uarr: '↑', darr: '↓', zwj: '‍', zwnj: '‌',
};

/** The other names of HTML: those from U+00A0 and U+0391 on in their order, then name and character in turn. */
const NAMES: Readonly<Record<string, string>> = (() => {
  const names: Record<string, string> = {};
  'nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml'
    .split(' ').forEach((name, i) => (names[name] = String.fromCharCode(0xa0 + i)));
  'Alpha Beta Gamma Delta Epsilon Zeta Eta Theta Iota Kappa Lambda Mu Nu Xi Omicron Pi Rho - Sigma Tau Upsilon Phi Chi Psi Omega - - - - - - - alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigmaf sigma tau upsilon phi chi psi omega'
    .split(' ').forEach((name, i) => (names[name] = String.fromCharCode(0x391 + i)));
  const pairs = 'OElig Œ oelig œ Scaron Š scaron š Yuml Ÿ fnof ƒ circ ˆ tilde ˜ sbquo ‚ bdquo „ dagger † Dagger ‡ permil ‰ prime ′ Prime ″ lsaquo ‹ rsaquo › frasl ⁄ harr ↔ crarr ↵ lArr ⇐ uArr ⇑ rArr ⇒ dArr ⇓ hArr ⇔ forall ∀ part ∂ exist ∃ empty ∅ nabla ∇ isin ∈ notin ∉ ni ∋ prod ∏ sum ∑ minus − lowast ∗ radic √ prop ∝ infin ∞ ang ∠ and ∧ or ∨ cap ∩ cup ∪ int ∫ there4 ∴ sim ∼ cong ≅ asymp ≈ ne ≠ equiv ≡ le ≤ ge ≥ sub ⊂ sup ⊃ nsub ⊄ sube ⊆ supe ⊇ oplus ⊕ otimes ⊗ perp ⊥ sdot ⋅ lceil ⌈ rceil ⌉ lfloor ⌊ rfloor ⌋ loz ◊ spades ♠ clubs ♣ hearts ♥ diams ♦ check ✓ cross ✗ star ☆ starf ★ excl ! num # dollar $ percnt % lpar ( rpar ) ast * plus + comma , period . sol / colon : semi ; equals = quest ? commat @ lsqb [ bsol \\ rsqb ] lowbar _ grave ` lcub { vert | verbar | rcub }'.split(' ');
  for (let i = 0; i < pairs.length; i += 2) names[pairs[i]] = pairs[i + 1];
  return names;
})();

function decodeEntities(text: string): string {
  return text.replace(/&(#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[a-zA-Z][a-zA-Z0-9]{1,8})(;?)/g, (whole, body: string, end: string) => {
    if (body[0] === '#') {
      const code = body[1] === 'x' || body[1] === 'X' ? parseInt(body.slice(2), 16) : parseInt(body.slice(1), 10);
      if (!Number.isFinite(code) || code === 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) return '\ufffd';
      return String.fromCodePoint(code);
    }
    return ENTITIES[body] ?? (end ? NAMES[body] : undefined) ?? ENTITIES[body.toLowerCase()] ?? whole;
  });
}

/** A forgiving HTML reader: unclosed and misnested tags, unquoted attributes, comments and CDATA all read. */
function parseHtml(src: string): HtmlNode {
  const root: HtmlNode = { tag: '#root', attributes: {}, children: [] };
  const stack: HtmlNode[] = [root];
  const top = () => stack[stack.length - 1];
  const closeTo = (index: number) => {
    stack.length = Math.max(1, index);
  };
  // The nearest open `tag` above any of `bounds`, or -1.
  const openIndex = (tags: ReadonlySet<string>, bounds: ReadonlySet<string>) => {
    for (let i = stack.length - 1; i > 0; i--) {
      if (tags.has(stack[i].tag)) return i;
      if (bounds.has(stack[i].tag)) return -1;
    }
    return -1;
  };
  const TABLE_BOUNDS = new Set(['table', 'td', 'th', 'caption']);
  const implicitClose = (tag: string) => {
    if (CLOSES_P.has(tag)) {
      const p = openIndex(new Set(['p']), TABLE_BOUNDS);
      if (p > 0) closeTo(p);
    }
    let found = -1;
    if (tag === 'li') found = openIndex(new Set(['li']), new Set(['ul', 'ol', ...TABLE_BOUNDS]));
    else if (tag === 'dt' || tag === 'dd') found = openIndex(new Set(['dt', 'dd']), new Set(['dl', ...TABLE_BOUNDS]));
    else if (tag === 'tr') found = openIndex(new Set(['tr']), new Set(['table']));
    else if (tag === 'td' || tag === 'th') found = openIndex(new Set(['td', 'th']), new Set(['tr', 'table']));
    else if (tag === 'thead' || tag === 'tbody' || tag === 'tfoot') found = openIndex(new Set(['thead', 'tbody', 'tfoot']), new Set(['table']));
    else if (/^h[1-6]$/.test(tag)) found = openIndex(new Set(['h1', 'h2', 'h3', 'h4', 'h5', 'h6']), TABLE_BOUNDS);
    if (found > 0) closeTo(found);
  };

  const lower = src.toLowerCase();
  let pos = 0;
  const pushText = (text: string) => {
    if (text) top().children.push(decodeEntities(text));
  };
  while (pos < src.length) {
    const lt = src.indexOf('<', pos);
    if (lt < 0) {
      pushText(src.slice(pos));
      break;
    }
    pushText(src.slice(pos, lt));
    pos = lt;
    if (src[pos + 1] === '!' || src[pos + 1] === '?') {
      // A comment, doctype, CDATA, a word processor's `<![if ...]>`, or a processing instruction.
      const comment = src.startsWith('<!--', pos);
      const close = comment ? src.indexOf('-->', pos + 4) : src.indexOf('>', pos);
      const body = src.slice(pos + (comment ? 4 : 2), close < 0 ? src.length : close).trim().toLowerCase();
      pos = close < 0 ? src.length : close + (comment ? 3 : 1);
      if (body === '[if !supportlists]') {
        const node: HtmlNode = { tag: WORD_MARKER, attributes: {}, children: [] };
        top().children.push(node);
        if (stack.length < MAX_DEPTH) stack.push(node);
      } else if (body === '[endif]' && top().tag === WORD_MARKER) stack.pop();
      continue;
    }
    const closing = src[pos + 1] === '/';
    const nameMatch = /^[a-zA-Z][a-zA-Z0-9:_-]*/.exec(src.slice(pos + (closing ? 2 : 1), pos + (closing ? 2 : 1) + 64));
    if (!nameMatch) {
      pushText('<');
      pos += 1;
      continue;
    }
    const tag = nameMatch[0].toLowerCase();
    pos += (closing ? 2 : 1) + nameMatch[0].length;

    // Attributes, up to `>`; quotes may hold `>`.
    const attributes: Record<string, string> = {};
    let selfClosing = false;
    while (pos < src.length && src[pos] !== '>') {
      const ch = src[pos];
      if (/\s/.test(ch)) {
        pos += 1;
        continue;
      }
      if (ch === '/') {
        selfClosing = src[pos + 1] === '>';
        pos += 1;
        continue;
      }
      const attribute = /^[^\s"'>/=]+/.exec(src.slice(pos, pos + 256));
      if (!attribute) {
        pos += 1;
        continue;
      }
      pos += attribute[0].length;
      while (pos < src.length && /\s/.test(src[pos])) pos += 1;
      let value = '';
      if (src[pos] === '=') {
        pos += 1;
        while (pos < src.length && /\s/.test(src[pos])) pos += 1;
        const q = src[pos];
        if (q === '"' || q === "'") {
          const end = src.indexOf(q, pos + 1);
          value = src.slice(pos + 1, end < 0 ? src.length : end);
          pos = end < 0 ? src.length : end + 1;
        } else {
          const unquoted = /^[^\s>]*/.exec(src.slice(pos, pos + 2048))![0];
          value = unquoted;
          pos += unquoted.length;
        }
      }
      if (!closing) attributes[attribute[0].toLowerCase()] = decodeEntities(value);
    }
    pos += 1; // `>`

    if (closing) {
      for (let i = stack.length - 1; i > 0; i--) {
        if (stack[i].tag === tag) {
          closeTo(i);
          break;
        }
      }
      continue;
    }
    if (RAW_TEXT.has(tag)) {
      const end = lower.indexOf(`</${tag}`, pos);
      pos = end < 0 ? src.length : src.indexOf('>', end) + 1 || src.length;
      continue;
    }
    implicitClose(tag);
    const node: HtmlNode = { tag, attributes, children: [] };
    top().children.push(node);
    if (!VOID.has(tag) && !selfClosing && stack.length < MAX_DEPTH) stack.push(node);
  }
  return root;
}

// ---------------------------------------------------------------------------------------------
// HTML tree to Jinshu Markup

interface Marks {
  readonly bold?: boolean;
  readonly italic?: boolean;
  readonly underline?: boolean;
  readonly strike?: boolean;
  readonly script?: 'sub' | 'super';
  readonly code?: boolean;
  readonly highlight?: HighlightTone;
  readonly link?: string;
}

type Run = { readonly text: string; readonly marks: Marks } | { readonly math: string } | { readonly br: true };

interface Context {
  readonly isCopy?: boolean;
  readonly pictures?: ReadonlyMap<HtmlNode['attributes'], string>;
  readonly check?: CheckOptions;
  /** Whether the document holds a picture's caption. */
  readonly hasCaptions: boolean;
  readonly inQuote: boolean;
  readonly inItem: boolean;
  readonly listDepth: number;
  readonly quoteDepth: number;
  readonly left: LeftOut;
}

/** What went in as something else than its words, or not at all. */
interface LeftOut extends Unsaid {
  /** Whether what looks like a part of the page around a code, its label and the numbers of its lines, goes in with it. */
  readonly keepsAll: boolean;
  /** Whether the text of the copy is there to say what the person saw. */
  readonly hasText: boolean;
}

const nothingLeft = (keepsAll = false, hasText = false): LeftOut => ({ ...newUnsaid(), keepsAll, hasText });

function escapeXml(text: string): string {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function styleOf(node: HtmlNode): Record<string, string> {
  const out: Record<string, string> = {};
  for (const decl of (node.attributes.style ?? '').split(';')) {
    const colon = decl.indexOf(':');
    if (colon > 0) out[decl.slice(0, colon).trim().toLowerCase()] = decl.slice(colon + 1).replace(/!\s*important\s*$/i, '').trim().toLowerCase();
  }
  return out;
}

function isDropped(node: HtmlNode): boolean {
  if (DROPPED.has(node.tag) || node.tag === WORD_MARKER) return true;
  // The drawing of a checkbox, which its item says.
  if (node.tag === 'img' && node.attributes['aria-roledescription'] === 'checkbox') return true;
  if (node.attributes.hidden !== undefined || node.attributes['aria-hidden'] === 'true') return true;
  const style = styleOf(node);
  // A word processor's list bullets and hidden text.
  return /ignore/.test(style['mso-list'] ?? '') || style.display === 'none';
}

const HIGHLIGHTS: readonly HighlightTone[] = ['accent', 'warning', 'success', 'danger'];
function marksOf(node: HtmlNode, marks: Marks, check: CheckOptions | undefined): Marks {
  let next: { -readonly [K in keyof Marks]: Marks[K] } = { ...marks };
  switch (node.tag) {
    case 'b':
    case 'strong':
      next.bold = true;
      break;
    case 'i':
    case 'em':
    case 'cite':
    case 'dfn':
    case 'var':
      next.italic = true;
      break;
    case 'u':
    case 'ins':
      next.underline = true;
      break;
    case 's':
    case 'strike':
    case 'del':
      next.strike = true;
      break;
    case 'sub':
      next.script = 'sub';
      break;
    case 'sup':
      next.script = 'super';
      break;
    case 'code':
    case 'kbd':
    case 'samp':
    case 'tt':
      next.code = true;
      break;
    case 'mark':
      next.highlight = HIGHLIGHTS.find(tone => tone === node.attributes['data-tone']) ?? 'accent';
      break;
    case 'a': {
      const href = (node.attributes.href ?? '').trim();
      // Another page's `#anchor` points at nothing here.
      if (href && !href.startsWith('#') && validateLink(href, check) === null) next.link = href;
      break;
    }
  }
  // Inline styles, as Google Docs and word processors write marks; `font-weight: normal` undoes a `<b>` wrapper.
  const style = styleOf(node);
  const weight = style['font-weight'];
  if (weight) next.bold = /^(bold|bolder|[6-9]00)$/.test(weight) ? true : /^(normal|lighter|[1-5]00)$/.test(weight) ? false : next.bold;
  const fontStyle = style['font-style'];
  if (fontStyle) next.italic = /italic|oblique/.test(fontStyle);
  const decoration = `${style['text-decoration'] ?? ''} ${style['text-decoration-line'] ?? ''}`;
  if (/underline/.test(decoration)) next.underline = true;
  if (/line-through/.test(decoration)) next.strike = true;
  const align = style['vertical-align'];
  if (align === 'super' || align === 'sub') next.script = align;
  if (next.bold === false) {
    const { bold: _, ...rest } = next;
    next = rest;
  }
  return next;
}

function pushText(runs: Run[], raw: string, marks: Marks): void {
  let text = raw.replace(/[\t\n\r\f ]+/g, ' ');
  const last = runs[runs.length - 1];
  const atStart = !last || 'br' in last || ('text' in last && last.text.endsWith(' '));
  if (atStart) text = text.replace(/^ /, '');
  if (text) runs.push({ text, marks });
}

function trimRuns(runs: Run[]): Run[] {
  const out = runs.map(r => (!('text' in r) ? r : { ...r, text: r.text.replace(/ /g, ' ') }));
  while (out.length > 0) {
    const last = out[out.length - 1];
    if ('br' in last) {
      out.pop();
      continue;
    }
    if ('math' in last) break;
    const text = last.text.replace(/\s+$/, '');
    if (text) {
      out[out.length - 1] = { ...last, text };
      break;
    }
    out.pop();
  }
  // A break's neighbors lose the space it collapsed with.
  for (let i = 0; i < out.length; i++) {
    const r = out[i];
    if (!('text' in r)) continue;
    let text = r.text;
    if (i > 0 && 'br' in out[i - 1]) text = text.replace(/^\s+/, '');
    if (i + 1 < out.length && 'br' in out[i + 1]) text = text.replace(/\s+$/, '');
    out[i] = { ...r, text };
  }
  const first = out.findIndex(r => !('text' in r) || r.text.trim() !== '');
  return first < 0 ? [] : out.slice(first).filter(r => !('text' in r) || r.text !== '');
}

function runsMarkup(runs: readonly Run[], inHeading = false): string {
  return runs
    .map(run => {
      if ('br' in run) return inHeading ? ' ' : '<br/>';
      if ('math' in run) return `<math>${escapeXml(run.math)}</math>`;
      const m = run.marks;
      let s = escapeXml(run.text);
      if (m.code) s = `<code>${s}</code>`;
      if (m.script) s = m.script === 'sub' ? `<sub>${s}</sub>` : `<sup>${s}</sup>`;
      if (m.strike) s = `<s>${s}</s>`;
      if (m.underline) s = `<u>${s}</u>`;
      if (m.italic) s = `<i>${s}</i>`;
      if (m.bold) s = `<b>${s}</b>`;
      if (m.highlight) s = `<mark${m.highlight === 'accent' ? '' : ` tone="${m.highlight}"`}>${s}</mark>`;
      if (m.link) s = `<a href="${escapeXml(m.link)}">${s}</a>`;
      return s;
    })
    .join('');
}

/** The text of a subtree as code: whitespace kept, breaks as newlines. */
function codeText(node: HtmlNode | string): string {
  if (typeof node === 'string') return node;
  const formula = formulaOf(node);
  if (formula?.tex !== undefined) return formula.tex;
  if (isDropped(node)) return '';
  if (node.tag === 'br') return '\n';
  const inner = node.children.map(codeText).join('');
  return BLOCK.has(node.tag) && node.tag !== 'pre' && inner && !inner.endsWith('\n') ? `${inner}\n` : inner;
}

const codeIn = (node: HtmlNode): string => codeText(node).replace(/\r\n?/g, '\n').replace(/^\n/, '').replace(/\n$/, '');

/** Lines of code as a code editor copies them, in no `<pre>`; a piece of one line is text in a line. */
/** The outermost `tag` elements in `node`. */
const within = (node: HtmlNode, tag: string): HtmlNode[] => node.children.flatMap(c => (typeof c === 'string' ? [] : c.tag === tag ? [c] : within(c, tag)));

/** Every item in `node`, however deep. */
const itemsIn = (node: HtmlNode): HtmlNode[] => node.children.flatMap(c => (typeof c === 'string' ? [] : [...(c.tag === 'li' ? [c] : []), ...itemsIn(c)]));

/** Whether `text` is the numbers of lines, one below the other. */
const isLineNumbers = (text: string): boolean => {
  const numbers = text.trim().split(/\s*\n\s*/);
  return numbers.length > 1 && numbers.every((number, i) => /^\d+$/.test(number) && (i === 0 || Number(number) === Number(numbers[i - 1]) + 1));
};

/** The `pre`s in `node` that hold more than line numbers. */
const codesIn = (node: HtmlNode): HtmlNode[] => within(node, 'pre').filter(pre => codeIn(pre).trim() !== '' && !isLineNumbers(codeIn(pre)));

/** Notes the numbers `text` of the lines of `code`, which it goes without. Only those from 1 on say nothing that is copied. */
function noteNumbers(text: string, code: string, { numbers, hasText }: LeftOut): void {
  const beside = text.trim().split(/\s+/);
  const lines = code.replace(/\n+$/, '');
  if (beside[0] === '' || (hasText && !(beside.length === lines.split('\n').length && beside.every((number, i) => Number(number) === i + 1)))) return;
  numbers.set(lines, beside.join('\n'));
}

const isNumbersOfLines = (node: HtmlNode): boolean => NUMBERS_CLASS.test(node.attributes.class ?? '') && /^[\d\s]*$/.test(textOf(node));

/** `node` with the `parts` of it back that it would go without. */
function revealed(node: HtmlNode, parts: ReadonlySet<unknown>): HtmlNode {
  const isBack = parts.has(node);
  return {
    tag: isBack && !BLOCK.has(node.tag) ? 'span' : node.tag,
    attributes: isBack ? {} : node.attributes,
    children: node.children.map(child => (typeof child === 'string' ? child : revealed(child, parts))),
  };
}

/** Its text is never drawn. */
const NEVER_DRAWN = new Set(['head', 'script', 'style', 'title', 'template', 'noscript', 'iframe', 'noembed', 'noframes', 'xml']);

const A_LINE = { kind: 'line', isItem: false, isNumbered: true } as const;
const AN_ITEM = { ...A_LINE, isItem: true } as const;

/** What `page` says, and all it hides, which the text of a copy may say or not. */
function saidOn(page: HtmlNode): Said {
  const said = new Said();
  const read = (node: HtmlNode | string, isCode = false): void => {
    if (typeof node === 'string') {
      return node.split('\n').forEach((line, i) => {
        if (i > 0) said.gap();
        if (i > 0 && isCode) said.mark(A_LINE);
        said.add(line);
      });
    }
    if (NEVER_DRAWN.has(node.tag)) return;
    const formula = formulaOf(node);
    if (formula) return said.drawn(formula.tex ?? '', drawingsOf(node));
    const isBlock = BLOCK.has(node.tag) || node.tag === 'br';
    const inside = () => {
      if (isBlock) said.gap();
      if (isBlock) said.mark(node.tag === 'li' ? AN_ITEM : A_LINE);
      if (node.tag === 'q') said.maybe(() => said.add(QUOTES[0]));
      for (const child of node.children) {
        if ((node.tag === 'ul' || node.tag === 'ol') && typeof child !== 'string' && child.tag !== 'li') said.mark(AN_ITEM);
        read(child, isCode || node.tag === 'pre');
      }
      if (node.tag === 'q') said.maybe(() => said.add(QUOTES[1]));
      if (isBlock) said.gap();
    };
    // A list says its marks itself.
    if (node.tag === WORD_MARKER || /ignore/.test(styleOf(node)['mso-list'] ?? '')) said.maybe(inside);
    else if (isDropped(node) || isNumbersOfLines(node)) said.maybe(inside, node);
    else if (node.tag === 'img' || node.tag === 'input') said.maybe(() => said.add(node.attributes.alt ?? node.attributes.value ?? ''));
    else inside();
  };
  read(page);
  return said;
}

/** What a page says over a box of code in one word, beside a way to copy it: its language. */
const isLabel = (text: string): boolean => text.split(/\s+/).filter(word => word !== '' && !/^(?:copy|copied|code|复制|代码|复制代码)$/i.test(word)).length <= 1;

/** The language a page names on a code block, or on the box around it. */
function languageOf({ attributes }: HtmlNode): string | undefined {
  const named = attributes['data-language'] ?? attributes['data-lang'] ?? /(?:^|\s)(?:language|lang|highlight-source)-([^\s]+)/i.exec(attributes.class ?? '')?.[1];
  return named && /^[a-z0-9_+#-]{1,24}$/i.test(named) ? named.toLowerCase() : undefined;
}

const NUMBERS_CLASS = /(?:^|[\s_-])(?:line-?num(?:ber)?s?|linenos?|lineno|gutter)(?:$|[\s_-])/i;

/** Code without the column of numbers some pages put beside it, which go to `numbers`. */
function withoutLineNumbers(node: HtmlNode, numbers: string[]): HtmlNode {
  const isNumbers = (c: HtmlNode | string) => {
    if (typeof c === 'string' || !NUMBERS_CLASS.test(c.attributes.class ?? '') || !/^[\d\s]*$/.test(codeIn(c))) return false;
    numbers.push(codeIn(c));
    return true;
  };
  return { ...node, children: node.children.filter(c => !isNumbers(c)).map(c => (typeof c === 'string' ? c : withoutLineNumbers(c, numbers))) };
}

function isCodeLines(node: HtmlNode): boolean {
  return node.tag !== 'pre' && isInCodeFont(node) && codeIn(node).trim().includes('\n');
}
function isInCodeFont(node: HtmlNode): boolean {
  const style = styleOf(node);
  return /^pre/.test(style['white-space'] ?? '') && /mono|courier|consolas|menlo/.test(style['font-family'] ?? '');
}

const COLORS_ONLY = new Set(['color', 'background-color', 'font-style', 'font-weight', 'text-decoration']);
// Clipboard hosts may wrap the fragment and rewrite attribute names, quoting and spacing.
export function copyReference(html: string): string | undefined {
  if (!/data-jinshu-copy/i.test(html)) return;
  return copyIn(parseHtml(html))?.attributes['data-jinshu-copy'];
}

function copyIn(root: HtmlNode): HtmlNode | undefined {
  let reference: HtmlNode | undefined;
  // A wrapper can carry metadata, but any other content belongs to the paste too.
  const alone = (node: HtmlNode | string): boolean => {
    if (typeof node === 'string') return node.trim() === '';
    if (isDropped(node) || node.tag === 'meta' || node.tag === 'link') return true;
    const id = node.attributes['data-jinshu-copy'];
    if (id) {
      if (reference) return false;
      reference = node;
      return true;
    }
    return !VOID.has(node.tag) && node.children.every(alone);
  };
  return alone(root) ? reference : undefined;
}

/**
 * Whether a copy is Markdown source, or one line of any, from a code editor: all of it in its font, or in spans that only
 * color it. There `**a**` is meant as Markdown; in any other HTML it is letters. Lines of a program are none: they are code.
 */
export function isEditorSource(html: string, text: string): boolean {
  if (text.trim() === '' || (text.trim().includes('\n') && !looksLikeMarkdown(text))) return false;
  let isColored = false;
  const isSource = (node: HtmlNode | string): boolean => {
    if (typeof node === 'string') return node.trim() === '' || isColored;
    if (isDropped(node) || isInCodeFont(node)) return true;
    if (!['#root', 'html', 'body', 'meta', 'div', 'br', 'span', 'pre'].includes(node.tag)) return false;
    const was = isColored;
    const style = styleOf(node);
    if (node.tag === 'span') isColored = style.color !== undefined && Object.keys(style).every(key => COLORS_ONLY.has(key));
    const isAll = node.children.every(isSource);
    isColored = was;
    return isAll;
  };
  return isSource(parseHtml(cleanLines(html)));
}

type Picture = { readonly src: string; readonly alt?: string; readonly width?: number; readonly height?: number };

/** An icon in a line is at most this wide and high. */
const ICON_PX = 48;

/** What an `<img>` is here: a picture this document can show, else the text that stands for it; null for one that shows nothing. */
function pictureOf(node: HtmlNode, check: CheckOptions | undefined): Picture | { readonly text: string; readonly link?: string } | null {
  const { attributes } = node;
  const style = styleOf(node);
  const sizeOf = (key: 'width' | 'height') => {
    const value = Math.round(parseFloat(attributes[key] ?? (/^[\d.]+px$/.test(style[key] ?? '') ? style[key] : '')));
    return Number.isFinite(value) && !attributes[key]?.includes('%') ? value : undefined;
  };
  const [width, height] = [sizeOf('width'), sizeOf('height')];
  const known = [width, height].filter(size => size !== undefined);
  if (known.some(size => size <= 2)) return null;
  const alt = attributes.alt?.replace(/\s+/g, ' ').trim();
  const isIcon = known.length > 0 && known.every(size => size <= ICON_PX);
  if (isIcon && alt === '') return null;
  if (alt && /^[\p{Extended_Pictographic}\p{Emoji_Component}]+$/u.test(alt) && /\p{Extended_Pictographic}/u.test(alt)) return { text: alt };
  // A page that loads its pictures late keeps the address elsewhere until then.
  const addresses = [attributes.src, attributes['data-src'], attributes['data-original'], attributes.srcset?.trim().split(/\s/)[0]]
    .map(address => (address ?? '').trim().replace(/^\/\//, 'https://'));
  // A path, a mail's part or another app's bytes lead nowhere from here.
  const src = addresses.find(address => /^[a-z][a-z0-9+.-]*:/i.test(address) && !/^(?:blob|cid|about):/i.test(address) && validateSrc(address, check) === null);
  const from = src ?? addresses.find(address => address !== '') ?? '';
  const type = /^data:image\/([a-z]+)/i.exec(from)?.[1];
  const file = /^(?:data|cid|blob|about|javascript):/i.test(from) ? '' : from.split(/[?#]/)[0].split(/[\\/]/).pop()!;
  const name = alt || file || (type ? `image.${type}` : 'image');
  if (!src) return { text: `[${name}]` };
  if (isIcon) return { text: name, link: src };
  return { src, ...(alt !== undefined ? { alt } : {}), ...(width && height ? { width, height } : {}) };
}

/** The picture as text, for where only text can stand. */
function pushPicture(runs: Run[], node: HtmlNode, marks: Marks, { check, left }: Context): void {
  const picture = pictureOf(node, check);
  if (!picture) return;
  const { text, link } = 'src' in picture ? { text: picture.alt || picture.src.split(/[?#]/)[0].split('/').pop() || picture.src, link: picture.src } : picture;
  left.names.push(text);
  pushText(runs, text, link && !marks.link && validateLink(link, check) === null ? { ...marks, link } : marks);
}

// ---- Formulas ----

/** The element pages draw a formula in, by a class of its own: the LaTeX is beside the drawing, one of the two hidden. */
const FORMULA_CLASS = /(?:^|\s)(?:katex|katex-display|katex-block|mathjax|mathjax_display|mathjax_svg|mwe-math-element|math-inline|math-block|math-display)(?:\s|$)/i;
const DISPLAY_CLASS = /(?:^|[\s_-])(?:katex-display|mathjax_display|math-block|math-display|(?:image|element)-(?:display|block))(?:[\s_-]|$)/i;

interface Formula {
  /** Absent when the page does not say it. */
  readonly tex?: string;
  readonly isBlock: boolean;
}

/** LaTeX as a page writes it, without the style some wrap all of it in. */
function cleanTex(tex: string): string {
  const inner = /^\s*\{\\(?:displaystyle|textstyle)\b([\s\S]*)\}\s*$/.exec(tex)?.[1];
  if (inner === undefined) return tex.trim();
  let depth = 0;
  for (const [token] of inner.matchAll(/\\[\s\S]|[{}]/g)) {
    if (token === '{') depth += 1;
    else if (token === '}' && --depth < 0) return tex.trim();
  }
  return inner.trim();
}

/** The LaTeX of a picture that stands for a formula. */
function pictureTex({ attributes }: HtmlNode): string | undefined {
  const query = /[?&](?:tex|latex)=([^&#]+)/.exec(attributes.src ?? '')?.[1];
  const alt = attributes.alt?.trim();
  if (alt && (query !== undefined || (/(?:^|[\s_-])(?:math|latex|tex)(?:[\s_-]|$)/i.test(attributes.class ?? '') && /[\\^_{}=]/.test(alt)) || /^\{\\(?:displaystyle|textstyle)\b/.test(alt))) return cleanTex(alt);
  if (query === undefined) return undefined;
  try {
    return cleanTex(decodeURIComponent(query.replace(/\+/g, ' ')));
  } catch {
    return undefined;
  }
}

/** Every LaTeX said in `node`, hidden or not. */
function texIn(node: HtmlNode, out = new Set<string>()): Set<string> {
  const { tag, attributes } = node;
  const own = attributes['data-math'] ?? attributes['data-latex'] ?? attributes['data-tex']
    ?? (tag === 'math' ? attributes.alttext : tag === 'img' ? pictureTex(node) : tag === 'annotation' && /tex/i.test(attributes.encoding ?? '') ? textOf(node) : undefined);
  if (own?.trim()) out.add(cleanTex(own));
  for (const child of node.children) if (typeof child !== 'string') texIn(child, out);
  return out;
}

/** `node` as a formula; undefined when it is none, or holds several. */
function formulaOf(node: HtmlNode): Formula | undefined {
  const { tag, attributes } = node;
  if (tag === 'math' && isDropped(node)) return undefined;
  const isMath = tag === 'math' || tag === 'mjx-container';
  if (!isMath && tag !== 'img' && !FORMULA_CLASS.test(attributes.class ?? '')) return undefined;
  const isShownAsBlock = ({ attributes: a, children }: HtmlNode): boolean =>
    a.display === 'block' || a.display === 'true' || DISPLAY_CLASS.test(a.class ?? '') || children.some(child => typeof child !== 'string' && isShownAsBlock(child));
  const [tex, other] = texIn(node);
  if (tag === 'img' && tex === undefined) return undefined;
  if (other !== undefined && !isMath) return undefined;
  return { ...(tex !== undefined ? { tex } : {}), isBlock: isShownAsBlock(node) };
}

/** What a formula without LaTeX shows, in a line of text. */
function pushMathWords(runs: Run[], node: HtmlNode, marks: Marks): void {
  const elements = node.children.filter((child): child is HtmlNode => typeof child !== 'string');
  const wordsOf = (part: HtmlNode | undefined, partMarks: Marks) => {
    if (part) pushMathWords(runs, part, partMarks);
  };
  const grouped = (part: HtmlNode | undefined) => {
    const isLong = part !== undefined && textOf(part).replace(/\s/g, '').length > 1;
    if (isLong) runs.push({ text: '(', marks });
    wordsOf(part, marks);
    if (isLong) runs.push({ text: ')', marks });
  };
  const [first, second, third] = elements;
  switch (node.tag) {
    case 'annotation':
    case 'annotation-xml':
      return;
    case 'msup':
    case 'msub':
    case 'msubsup':
      wordsOf(first, marks);
      wordsOf(second, { ...marks, script: node.tag === 'msup' ? 'super' : 'sub' });
      wordsOf(third, { ...marks, script: 'super' });
      return;
    case 'mfrac':
      grouped(first);
      runs.push({ text: '/', marks });
      grouped(second);
      return;
    case 'msqrt':
      runs.push({ text: '√', marks });
      grouped({ ...node, tag: 'mrow' });
      return;
  }
  for (const child of node.children) {
    if (typeof child !== 'string') wordsOf(child, marks);
    else if (child.trim()) runs.push({ text: child.replace(/[\s\u200b\u2061-\u2064]+/g, ''), marks });
  }
}

/** LaTeX without its comments, on one line. */
const plainTex = (tex: string): string => tex.replace(/(?<!\\)%[^\n]*(?:\n|$)/g, '').replace(/\s+/g, ' ').trim();

/** What a page can draw `node` as: all of it, or what is not hidden. */
function drawingsOf(node: HtmlNode): string[] {
  const shown = (part: HtmlNode | string): string => (typeof part === 'string' ? part : isDropped(part) ? '' : part.children.map(shown).join(''));
  return [...new Set([textOf(node), shown(node)])];
}

/** Notes how `node` draws `tex`. */
function noteFormula(node: HtmlNode, tex: string, { formulas }: LeftOut): void {
  for (const written of new Set([tex, plainTex(tex)])) {
    const key = written.replace(/\s/g, '');
    // Twice the same can be drawn in two ways.
    formulas.set(key, [...new Set([...(formulas.get(key) ?? []), ...drawingsOf(node)])]);
  }
}

/** A formula in a line of text. Drawn in a way that says neither LaTeX nor words, it leaves its name in brackets, as a picture does. */
function pushFormula(runs: Run[], node: HtmlNode, { tex }: Formula, marks: Marks, left: LeftOut): void {
  if (tex !== undefined) {
    noteFormula(node, tex, left);
    runs.push({ math: plainTex(tex) });
    return;
  }
  const mathIn = (from: HtmlNode): HtmlNode | undefined => {
    if (from.tag === 'math') return from;
    for (const child of from.children) {
      const found = typeof child !== 'string' && mathIn(child);
      if (found) return found;
    }
    return undefined;
  };
  const words: Run[] = [];
  pushMathWords(words, mathIn(node) ?? node, marks);
  if (words.length === 0) words.push({ text: node.attributes['aria-label']?.trim() || '[formula]', marks });
  for (const word of words) if ('text' in word) left.names.push(word.text);
  runs.push(...words);
}

/** What a page draws around a `<q>`. */
const QUOTES = ['“', '”'] as const;

/** What a field of a form holds. */
function pushTyped(runs: Run[], { attributes }: HtmlNode, marks: Marks, left: LeftOut): void {
  if (!attributes.value?.trim() || !TYPED_RE.test(attributes.type || 'text')) return;
  left.names.push(attributes.value);
  pushText(runs, ` ${attributes.value} `, marks);
}

/** Inline content of `nodes`, block descendants flattened into the same line. */
function inlineRuns(nodes: readonly (HtmlNode | string)[], marks: Marks, ctx: Context, runs: Run[] = []): Run[] {
  for (const node of nodes) {
    const formula = typeof node === 'string' ? undefined : formulaOf(node);
    if (typeof node === 'string') pushText(runs, node, marks);
    else if (formula) pushFormula(runs, node, formula, marks, ctx.left);
    else if (isDropped(node)) continue;
    else if (node.tag === 'br') runs.push({ br: true });
    else if (node.tag === 'img') pushPicture(runs, node, marks, ctx);
    else if (node.tag === 'input') pushTyped(runs, node, marks, ctx.left);
    else {
      const [before, after] = BLOCK.has(node.tag) ? [' ', ' '] : node.tag === 'q' ? QUOTES : ['', ''];
      if (node.tag === 'q') ctx.left.names.push(...QUOTES);
      pushText(runs, before, marks);
      inlineRuns(node.children, marksOf(node, marks, ctx.check), ctx, runs);
      pushText(runs, after, marks);
    }
  }
  return runs;
}

interface WordListEntry {
  readonly node: HtmlNode;
  readonly list: string;
  level: number;
  readonly ordered: boolean;
  readonly start?: number;
  readonly marker: string;
}

function textOf(node: HtmlNode | string): string {
  return typeof node === 'string' ? node : node.children.map(textOf).join('');
}

/** A Word list paragraph: its list, level and marker. Word writes its lists as paragraphs. */
function wordListEntry(node: HtmlNode): WordListEntry | undefined {
  if (!BLOCK.has(node.tag) || /^h[1-6]$/.test(node.tag) || ['ul', 'ol', 'li', 'table', 'pre', 'blockquote'].includes(node.tag)) return undefined;
  const msoList = styleOf(node)['mso-list'] ?? '';
  const level = /\blevel\s*(\d+)/.exec(msoList);
  const find = (n: HtmlNode): HtmlNode | undefined => {
    for (const c of n.children) {
      if (typeof c === 'string') continue;
      if (c.tag === WORD_MARKER || /ignore/.test(styleOf(c)['mso-list'] ?? '')) return c;
      if (!BLOCK.has(c.tag)) {
        const inner = find(c);
        if (inner) return inner;
      }
    }
    return undefined;
  };
  const markerNode = find(node);
  if (!level && !(markerNode && /(?:^|\s)MsoListParagraph/i.test(node.attributes.class ?? ''))) return undefined;
  const marker = markerNode ? textOf(markerNode).replace(/[\s\u00a0]+/g, ' ').trim() : '';
  const ordered = /^\(?(?:\d{1,6}|[a-z]|[ivxlcdm]{1,8})[.)]$/i.test(marker);
  const number = ordered ? /\d+/.exec(marker) : null;
  return {
    node,
    list: /\b(l\d+)\b/.exec(msoList)?.[1] ?? '',
    level: level ? Number(level[1]) : 1,
    ordered,
    start: number ? Number(number[0]) : undefined,
    marker,
  };
}

/** An item of a list, with the lists that stand right after it in the list itself, as many apps nest them. */
interface ListEntry {
  children: (HtmlNode | string)[];
  readonly nested: HtmlNode[];
  /** Whether it is ticked, where the page says so on the item itself. */
  readonly isTicked?: boolean;
  /** Not in an `<li>`: what stands next to it is one item with it. */
  readonly isLoose: boolean;
}

/** Whether the checkbox `node` is, or an item is said to have, is ticked; undefined when it is none. */
function tickOf({ tag, attributes }: HtmlNode): boolean | undefined {
  if (attributes['data-checked'] !== undefined) return attributes['data-checked'] === 'true';
  if (attributes.role === 'checkbox') return attributes['aria-checked'] === 'true';
  return tag === 'input' && (attributes.type ?? '').toLowerCase() === 'checkbox' ? attributes.checked !== undefined : undefined;
}

/** All a list holds as items: whatever is in no `<li>` is one of its own. */
function listItems(list: HtmlNode): ListEntry[] {
  const items: ListEntry[] = [];
  const saysSomething = (node: HtmlNode | string): boolean => (typeof node === 'string' ? node.trim() !== '' : !isDropped(node) && (['img', 'input', 'hr'].includes(node.tag) || node.children.some(saysSomething)));
  const read = (nodes: readonly (HtmlNode | string)[]) => {
    for (const node of nodes) {
      const last = items[items.length - 1];
      if (typeof node !== 'string') {
        if (isDropped(node)) continue;
        if (node.tag === 'li') {
          const isTicked = tickOf(node);
          items.push({ children: node.children, nested: [], isLoose: false, ...(isTicked !== undefined ? { isTicked } : {}) });
          continue;
        }
        if (node.tag === 'ul' || node.tag === 'ol') {
          if (last) last.nested.push(node);
          else items.push({ children: [], nested: [node], isLoose: false });
          continue;
        }
        if (node.children.some(child => typeof child !== 'string' && child.tag === 'li')) {
          read(node.children);
          continue;
        }
      }
      if (last?.isLoose && last.nested.length === 0) last.children.push(node);
      else if (saysSomething(node)) items.push({ children: [node], nested: [], isLoose: true });
    }
  };
  read(list.children);
  return items;
}

/** A table's rows with each cell in its own column: one that spans others leaves them empty, and with `isFull` also those at the end that no cell starts in. */
function tableGrid(table: HtmlNode, isFull = false): { readonly rows: readonly { readonly cells: readonly (HtmlNode | undefined)[]; readonly head: boolean }[]; readonly width: number; readonly loose: readonly (HtmlNode | string)[]; /** Has more columns than a table can. */ readonly isCut: boolean } {
  const rows: { readonly cells: HtmlNode[]; readonly head: boolean }[] = [];
  const loose: (HtmlNode | string)[] = [];
  const read = (parent: HtmlNode, head: boolean) => {
    for (const child of parent.children) {
      if (typeof child !== 'string' && isDropped(child)) continue;
      if (typeof child === 'string') loose.push(child);
      else if (child.tag === 'tr') {
        const cells: HtmlNode[] = [];
        for (const x of child.children) {
          if (typeof x === 'string' || (x.tag !== 'td' && x.tag !== 'th')) loose.push(x);
          // One that only a reader is not told of still has its column.
          else if (!isDropped(x)) cells.push(x);
          else if (x.attributes.hidden === undefined && styleOf(x).display !== 'none') cells.push({ ...x, children: [] });
        }
        rows.push({ cells, head });
      } else if (child.tag === 'thead' || child.tag === 'tbody' || child.tag === 'tfoot') read(child, child.tag === 'thead');
      else loose.push(child);
    }
  };
  read(table, false);
  const spanOf = (cell: HtmlNode, key: 'colspan' | 'rowspan') => {
    const span = parseInt(cell.attributes[key] ?? '1', 10);
    return key === 'rowspan' && span === 0 ? Infinity : Math.max(1, span || 1);
  };
  const grid: (HtmlNode | undefined)[][] = rows.map(() => []);
  // For each column, the first row below what reaches down into it.
  const freeFrom: number[] = [];
  let isCut = false;
  rows.forEach(({ cells }, at) => {
    let column = 0;
    let rest: HtmlNode | undefined;
    for (const cell of cells) {
      while ((freeFrom[column] ?? 0) > at) column++;
      // Past the last column kept, the text of the rest goes in with it.
      if (column >= MAX_COLUMNS) {
        isCut = true;
        rest ??= grid[at][MAX_COLUMNS - 1] = { tag: 'td', attributes: {}, children: [...(grid[at][MAX_COLUMNS - 1]?.children ?? [])] };
        rest.children.push(' ', ...cell.children);
        continue;
      }
      grid[at][column] = cell;
      const end = Math.min(MAX_COLUMNS, column + spanOf(cell, 'colspan'));
      for (; column < end; column++) freeFrom[column] = at + spanOf(cell, 'rowspan');
    }
  });
  // Columns no cell starts in say nothing.
  const width = grid.reduce((most, row) => Math.max(most, row.length), isFull ? freeFrom.length : 0);
  return { rows: rows.map(({ head }, at) => ({ head, cells: Array.from({ length: width }, (_, column) => grid[at][column]) })), width, loose, isCut };
}

class BlockWriter {
  readonly blocks: string[] = [];
  private runs: Run[] = [];
  private readonly ctx: Context;

  constructor(ctx: Context) {
    this.ctx = ctx;
  }

  flush(): void {
    const runs = trimRuns(this.runs);
    this.runs = [];
    if (runs.length > 0) this.blocks.push(`<p>${runsMarkup(runs)}</p>`);
  }

  walk(nodes: readonly (HtmlNode | string)[], marks: Marks): void {
    for (let i = 0; i < nodes.length; i++) {
      const node = nodes[i];
      const entry = typeof node === 'string' || isDropped(node) ? undefined : wordListEntry(node);
      if (entry) {
        const entries = [entry];
        let j = i + 1;
        for (; j < nodes.length; j++) {
          const next = nodes[j];
          if (typeof next === 'string') {
            if (next.trim()) break;
            continue;
          }
          const e = isDropped(next) ? undefined : wordListEntry(next);
          if (!e) break;
          entries.push(e);
        }
        this.flush();
        this.wordList(entries, marks);
        i = j - 1;
        continue;
      }
      const formula = typeof node === 'string' ? undefined : formulaOf(node);
      if (typeof node === 'string') pushText(this.runs, node, marks);
      else if (formula) this.formula(node, formula, marks);
      else if (isDropped(node)) continue;
      else if (node.tag === 'br') this.runs.push({ br: true });
      else if (node.tag === 'img') this.picture(node, marks);
      else if (node.tag === 'input') pushTyped(this.runs, node, marks, this.ctx.left);
      else if (BLOCK.has(node.tag)) {
        this.flush();
        this.block(node, marks);
        this.flush();
      } else if (node.tag === 'q') {
        this.ctx.left.names.push(...QUOTES);
        this.walk([QUOTES[0], ...node.children, QUOTES[1]], marks);
      } else this.walk(node.children, marksOf(node, marks, this.ctx.check));
    }
  }

  private code(code: string, language = 'text'): void {
    let longest = 0;
    for (const m of code.matchAll(/`+/g)) longest = Math.max(longest, m[0].length);
    const fence = '`'.repeat(Math.max(3, longest + 1));
    this.blocks.push(`<code language="${escapeXml(language)}">\n${fence}\n${code}\n${fence}\n</code>`);
  }

  private formula(node: HtmlNode, formula: Formula, marks: Marks): void {
    // A list item holds no block of its own for one.
    if (formula.tex === undefined || !formula.isBlock || this.ctx.inItem) return pushFormula(this.runs, node, formula, marks, this.ctx.left);
    this.flush();
    noteFormula(node, formula.tex, this.ctx.left);
    this.blocks.push(`<math>${escapeXml(formula.tex)}</math>`);
  }

  private picture(node: HtmlNode, marks: Marks): void {
    const file = this.ctx.pictures?.get(node.attributes);
    const picture = pictureOf(file ? { ...node, attributes: { ...node.attributes, src: file } } : node, this.ctx.check);
    if (!picture || !('src' in picture)) return pushPicture(this.runs, node, marks, this.ctx);
    this.flush();
    this.blocks.push(`<image${Object.entries(picture).map(([key, value]) => ` ${key}="${escapeXml(String(value))}"`).join('')}></image>`);
  }

  /** A block HTML has no tag for, named by Jinshu's own copy. */
  private copied(node: HtmlNode, marks: Marks): boolean {
    const type = node.attributes['data-jinshu-block'];
    if (!type || this.ctx.inItem || this.ctx.inQuote) return false;
    const inside = (nodes: HtmlNode['children']) => {
      const inner = new BlockWriter(this.ctx);
      inner.walk(nodes, marks);
      inner.flush();
      return inner.blocks.join('');
    };
    if (type === 'columns') {
      const columns = node.children.filter((c): c is HtmlNode => typeof c !== 'string');
      this.blocks.push(`<columns>${columns.map(c => `<col>${inside(c.children)}</col>`).join('')}</columns>`);
    } else if (type === 'callout' || type === 'details') {
      const title = node.children.find((c): c is HtmlNode => typeof c !== 'string' && 'data-jinshu-title' in c.attributes);
      // The bold of the title is for other apps.
      const words = title ? runsMarkup(trimRuns(inlineRuns(title.children.flatMap(c => (typeof c === 'string' ? [c] : c.children)), marks, this.ctx))) : '';
      const [name, tone] = type === 'details' ? ['summary', ''] : ['title', ` tone="${escapeXml(node.attributes['data-tone'] ?? 'info')}"`];
      this.blocks.push(`<${type}${tone}>${words || type === 'details' ? `<${name}>${words}</${name}>` : ''}${inside(node.children.filter(c => c !== title))}</${type}>`);
    } else return false;
    return true;
  }

  private block(node: HtmlNode, marks: Marks): void {
    const { ctx } = this;
    const heading = /^h([1-6])$/.exec(node.tag);
    if (heading) {
      const runs = trimRuns(inlineRuns(node.children, marks, ctx));
      if (runs.length === 0) return;
      // A quote or a list item holds no heading.
      if (ctx.inQuote || ctx.inItem) this.blocks.push(`<p>${runsMarkup(runs.map(r => ('text' in r ? { ...r, marks: { ...r.marks, bold: true } } : r)))}</p>`);
      else {
        const level = Math.min(4, Number(heading[1]));
        this.blocks.push(`<h${level}>${runsMarkup(runs, true)}</h${level}>`);
      }
      return;
    }
    if (ctx.isCopy && this.copied(node, marks)) return;
    if (isCodeLines(node)) return this.code(codeIn(node));
    switch (node.tag) {
      case 'ul':
      case 'ol':
        return this.list(node, marks);
      case 'blockquote': {
        if (ctx.inItem || ctx.quoteDepth >= MAX_QUOTE_DEPTH) return this.walk(node.children, marks);
        const inner = new BlockWriter({ ...ctx, inQuote: true, quoteDepth: ctx.quoteDepth + 1 });
        inner.walk(node.children, marks);
        inner.flush();
        if (inner.blocks.length > 0) this.blocks.push(`<quote>${inner.blocks.join('')}</quote>`);
        return;
      }
      case 'pre':
        return this.pre(node);
      case 'hr':
        if (!ctx.inItem) this.blocks.push('<divider/>');
        return;
      case 'table': {
        const all = within(node, 'pre');
        const code = codesIn(node);
        // One `pre` of line numbers beside one of code, and nothing else.
        const numbers = all.find(pre => pre !== code[0]);
        const isListing = all.length === 2 && code.length === 1 && all[0] !== code[0] && textOf(node).replace(/\s/g, '') === all.map(textOf).join('').replace(/\s/g, '') && !ctx.left.keepsAll;
        if (!isListing) return this.table(node, marks);
        noteNumbers(codeIn(numbers!), codeIn(code[0]), ctx.left);
        return this.pre(code[0]);
      }
      case 'figure': {
        const caption = node.children.find((c): c is HtmlNode => typeof c !== 'string' && c.tag === 'figcaption');
        const runs = caption && ctx.hasCaptions ? trimRuns(inlineRuns(caption.children, marks, ctx)) : [];
        if (runs.length === 0) return this.walk(node.children, marks);
        const inner = new BlockWriter(ctx);
        inner.walk(node.children.filter(c => c !== caption), marks);
        inner.flush();
        const [only, ...others] = inner.blocks;
        if (!only?.startsWith('<image ') || others.length > 0) return this.walk(node.children, marks);
        this.blocks.push(only.replace('</image>', `<caption>${runsMarkup(runs)}</caption></image>`));
        return;
      }
      case 'li':
        // An item outside a list reads as its text.
        return this.walk(node.children, marks);
      default: {
        const outer = this.boxLanguage;
        const named = languageOf(node);
        if (named && codesIn(node).length === 1) this.boxLanguage = named;
        this.walk(node.children, marks);
        this.boxLanguage = outer;
      }
    }
  }

  /** The language named on the box around the one `pre` in it. */
  private boxLanguage: string | undefined;

  /** A `pre`. What a page puts over its one `code`, a language label and a Copy button, is not code; words around it are. */
  private pre(node: HtmlNode): void {
    const inside = within(node, 'code');
    const around = (c: HtmlNode | string): string => (c === inside[0] ? '\n' : typeof c === 'string' ? c : isDropped(c) ? '' : ` ${c.children.map(around).join('')} `);
    const isAlone = inside.length === 1 && node.children.every(c => typeof c !== 'string' || c.trim() === '') && isLabel(around(node)) && !this.ctx.left.keepsAll;
    const holder = isAlone ? inside[0] : node;
    const numbers: string[] = [];
    const code = codeIn(withoutLineNumbers(holder, numbers));
    if (!code.trim()) return;
    noteNumbers(numbers.join('\n'), code, this.ctx.left);
    const lang = languageOf(holder) ?? languageOf(node) ?? node.children.map(c => (typeof c === 'string' ? undefined : languageOf(c))).find(Boolean) ?? this.boxLanguage;
    this.code(code, lang ?? 'text');
  }

  private list(node: HtmlNode, marks: Marks): void {
    const { ctx } = this;
    // Deeper than a document nests: the items go on as paragraphs.
    if (ctx.listDepth >= MAX_LIST_DEPTH) return this.walk(node.children, marks);
    const items = listItems(node);
    if (items.length === 1 && items[0].children.length === 0) {
      for (const nested of items[0].nested) this.list(nested, marks);
      return;
    }
    const firstTick = (nodes: readonly (HtmlNode | string)[]): boolean | undefined => {
      for (const c of nodes) {
        if (typeof c === 'string') {
          if (c.trim()) return undefined;
          continue;
        }
        return tickOf(c) ?? (['p', 'label', 'span'].includes(c.tag) ? firstTick(c.children) : undefined);
      }
      return undefined;
    };
    const ticks = items.map(item => item.isTicked ?? firstTick(item.children));
    const isTask = ticks.some(tick => tick !== undefined);
    const written: string[] = [];
    for (const [at, item] of items.entries()) {
      const tick = ticks[at];
      const inner = new BlockWriter({ ...ctx, inItem: true, inQuote: false, listDepth: ctx.listDepth + 1 });
      for (const nested of item.nested) inner.list(nested, marks);
      inner.flush();
      const li = this.item(item.children, marks, ctx.listDepth + 1, inner.blocks, tick);
      if (li) written.push(li);
    }
    if (written.length === 0) return;
    const style = isTask ? 'task' : node.tag === 'ol' ? 'ordered' : 'bullet';
    const start = Number(node.attributes.start);
    const startAttribute = style === 'ordered' && Number.isInteger(start) && start >= 0 && start !== 1 && start < 1e6 ? ` start="${start}"` : '';
    this.blocks.push(`<list style="${style}"${startAttribute}>${written.join('')}</list>`);
  }

  /** An `<li>` of `children`, with `after` (nested lists) following the item's blocks; undefined when empty. */
  private item(children: readonly (HtmlNode | string)[], marks: Marks, listDepth: number, after: readonly string[], tick?: boolean): string | undefined {
    const inner = new BlockWriter({ ...this.ctx, inItem: true, inQuote: false, listDepth });
    inner.walk(children, marks);
    inner.flush();
    let runs = '';
    let rest = [...inner.blocks, ...after];
    if (inner.blocks[0]?.startsWith('<p>')) {
      runs = inner.blocks[0].slice(3, -4);
      rest = rest.slice(1);
    }
    const checked = tick ? ' checked="true"' : '';
    if (!runs && rest.length === 0 && tick === undefined) return undefined;
    return rest.length > 0 ? `<li${checked}><p>${runs}</p>${rest.join('')}</li>` : `<li${checked}>${runs}</li>`;
  }

  /** Consecutive Word list paragraphs as lists, nested by their `level`; their markers are dropped. */
  private wordList(entries: WordListEntry[], marks: Marks): void {
    const { ctx } = this;
    ctx.left.markers.push(...entries.map(({ marker }) => marker));
    if (ctx.listDepth >= MAX_LIST_DEPTH) {
      for (const e of entries) {
        this.walk(e.node.children, marks);
        this.flush();
      }
      return;
    }
    const maxDepth = MAX_LIST_DEPTH - ctx.listDepth - 1;
    // Levels relative to the first paragraph, never more than one deeper than the one before.
    const base = entries[0].level;
    let previous = -1;
    for (const e of entries) {
      e.level = Math.min(Math.max(0, e.level - base), previous + 1, maxDepth);
      previous = e.level;
    }
    let i = 0;
    const lists = (depth: number): string[] => {
      const out: string[] = [];
      let items: string[] = [];
      let first: WordListEntry | undefined;
      const close = () => {
        if (first && items.length > 0) {
          const start = first.ordered && first.start !== undefined && first.start !== 1 && first.start < 1e6 ? ` start="${first.start}"` : '';
          out.push(`<list style="${first.ordered ? 'ordered' : 'bullet'}"${start}>${items.join('')}</list>`);
        }
        items = [];
        first = undefined;
      };
      while (i < entries.length && entries[i].level >= depth) {
        const e = entries[i++];
        // A change of kind, or another of Word's lists, starts a new list.
        if (first && (first.ordered !== e.ordered || first.list !== e.list)) close();
        first ??= e;
        const nested = i < entries.length && entries[i].level > depth ? lists(depth + 1) : [];
        const li = this.item(e.node.children, marksOf(e.node, marks, ctx.check), ctx.listDepth + depth + 1, nested);
        if (li) items.push(li);
      }
      close();
      return out;
    };
    this.blocks.push(...lists(0));
  }

  private table(node: HtmlNode, marks: Marks): void {
    const { ctx } = this;
    const { rows, width, loose } = tableGrid(node);
    // The caption, and what stands between the cells, as a browser shows it.
    this.walk(loose, marks);
    this.flush();
    // A layout table, or one where tables cannot go, reads as its content.
    if (!width || (width === 1 && !ctx.isCopy) || ctx.inItem) {
      for (const cell of rows.flatMap(row => row.cells)) {
        this.walk(cell?.children ?? [], marks);
        this.flush();
      }
      return;
    }
    this.blocks.push(tableMarkup(rows, rows[0].head || rows[0].cells.every(c => !c || c.tag === 'th'), marks, ctx));
  }
}

function tableMarkup(rows: ReturnType<typeof tableGrid>['rows'], headerRow: boolean, marks: Marks, ctx: Context): string {
  const cellOf = (cell: HtmlNode | undefined) => `<td>${cell ? runsMarkup(trimRuns(inlineRuns(cell.children, marks, ctx))) : ''}</td>`;
  return `<table${headerRow ? ' headerRow="true"' : ''}>${rows.map(row => `<tr>${row.cells.map(cellOf).join('')}</tr>`).join('')}</table>`;
}

/** How `htmlToBlocks` reads. `format: 'markdown'` makes only what a Markdown file holds. */
export interface HtmlReadOptions extends CheckOptions {
  /** The same copy as plain text, which says what the person saw: words of it that the HTML holds in a button or a label stay, and it goes in itself where the HTML does not read whole. @default what a person sees of the HTML */
  readonly text?: string;
}

const contextOf = (options?: HtmlReadOptions, left: LeftOut = nothingLeft()): Context => ({ left, check: options, hasCaptions: options?.format !== 'markdown', inQuote: false, inItem: false, listDepth: 0, quoteDepth: 0 });

/** Jinshu Markup for pasted HTML: the structure and marks Jinshu keeps, nothing else. */
export function htmlToMarkup(html: string, options?: HtmlReadOptions): string {
  return markupOf(parseHtml(cleanLines(html)), contextOf(options));
}

const cleanLines = (html: string) => String(html ?? '').replace(/\r\n?/g, '\n');

function markupOf(root: HtmlNode, ctx: Context): string {
  const writer = new BlockWriter(ctx);
  writer.walk(root.children, {});
  writer.flush();
  return writer.blocks.join('\n');
}

/**
 * Reads pasted HTML into blocks with fresh ids: headings, paragraphs, lists, quotes, code, tables and
 * inline marks; links only where `validateLink` allows them. A picture from the web stays where it stood by its
 * address, as Markdown's does; one that nothing here can show leaves its name in brackets. In a `markdown`
 * document what Markdown cannot hold is dropped. A copy with words that would be lost goes in as plain text.
 */
export function htmlToBlocks(html: string, options?: HtmlReadOptions): JinshuBlock[] {
  return pastedHtml(html, options);
}

export const hasPicture = (html: string): boolean => within(parseHtml(cleanLines(html)), 'img').some(node => !isDropped(node));

type PictureFile = { readonly path: string; readonly name?: string };

/** Match names first. For addresses without a filename, only use clipboard order when the counts agree. */
function pictureFiles(root: HtmlNode, files: readonly PictureFile[]) {
  if (!files.length) return undefined;
  const pictures = new Map<HtmlNode['attributes'], string>();
  const remaining = [...files];
  const unnamed: HtmlNode[] = [];
  for (const node of within(root, 'img')) {
    const src = node.attributes.src?.trim();
    if (!src || isDropped(node) || !/^(?:file:|cid:|data:image\/|blob:|[^:]+$)/i.test(src)) continue;
    let name = src.replace(/^cid:/i, '').split(/[?#]/)[0].split(/[\\/]/).pop()!;
    try { name = decodeURIComponent(name); } catch { /* A literal percent sign. */ }
    const at = remaining.findIndex(file => file.name === name || file.path.endsWith('/' + name));
    if (at >= 0) pictures.set(node.attributes, remaining.splice(at, 1)[0].path);
    else unnamed.push(node);
  }
  if (remaining.length === unnamed.length) unnamed.forEach((node, i) => pictures.set(node.attributes, remaining[i].path));
  return pictures;
}

export function pastedHtml(html: string, options?: HtmlReadOptions, files: readonly PictureFile[] = []): JinshuBlock[] {
  const root = parseHtml(cleanLines(html));
  const pictures = pictureFiles(root, files);
  const copy = copyIn(root);
  const whole = readWhole(root, String(html ?? ''), options, (page, left) => blocksOf(markupOf(page, { ...contextOf(options, left), pictures, isCopy: !!copy }), options));
  if (copy && options?.text) {
    // Some apps take names and tables out of the HTML; the text still has them.
    const blocks = pastedTextToBlocks(options.text, { markdown: true, format: options.format });
    const written = (made: readonly JinshuBlock[]) => documentToMarkdown(createDocument({ blocks: made })).text;
    // Written as Markdown it is the text of the copy: the HTML has all of it, and marks Markdown has no form for.
    if (whole && blocks.length && written(whole) === written(blocks)) return whole;
    const richer = blocks.some((block, i) => {
      const shown = whole?.[i];
      return block.type !== 'paragraph' && copy.tag !== 'span' && (block.type !== shown?.type ||
        (block.type === 'code' && shown.type === 'code' && block.language && block.language !== shown.language) ||
        (block.type === 'list' && shown.type === 'list' && block.style !== shown.style));
    });
    if ((!whole || richer) && blocks.length) {
      if (!checkDocument(createDocument({ blocks }), options).some(p => p.severity === 'error')) return blocks;
      if (!whole) return plainBlocks(options.text);
    }
  }
  const grid = whole?.length === 1 && whole[0].type === 'table' ? whole[0] : null;
  // A cell that nobody saw would push the others out of their columns.
  if (whole && !grid) return whole;
  const cells = options?.text ? cellsOfPage(root, html, options.text, options) : null;
  if (whole && !(grid && cells && isMoved(grid, cells))) return whole;
  return cells ? [{ ...table(cells[0], cells.slice(1)), ...(grid ? { headerRow: grid.headerRow } : {}) }] : plainBlocks(textOfCopy(options?.text) ?? visibleText(String(html ?? '')), { links: true });
}

/** Whether a cell of `grid` stands elsewhere than in `cells`. */
function isMoved({ rows }: TableBlock, cells: Cells): boolean {
  const wordsOf = (runs: readonly Inline[]) => plainText(runs).replace(/\s+/g, ' ').trim();
  return rows.length !== cells.length || rows.some((row, at) => row.cells.length !== cells[at].length || row.cells.some(({ runs }, column) => wordsOf(runs) !== wordsOf(cells[at][column])));
}

/** What came as the text of a copy; undefined where it is but the address of the link or picture copied. */
const textOfCopy = (text: string | undefined): string | undefined => (text?.trim() && !/^\s*(?:[a-z][a-z\d+.-]*:\/\/|mailto:|tel:|data:)\S+\s*$/i.test(text) ? text : undefined);

/** What `read` makes of a page where that is what the text of the copy says, no less and no more; null where it is not. */
function readWhole(root: HtmlNode, html: string, options: HtmlReadOptions | undefined, read: (page: HtmlNode, left: LeftOut) => JinshuBlock[]): JinshuBlock[] | null {
  const text = textOfCopy(options?.text);
  // An app that writes Markdown gives that as its text.
  const texts = text === undefined ? [visibleText(html).replace(/\t/g, ' ')] : [text, ...(looksLikeMarkdown(text) ? [saidBy(pastedTextToBlocks(text)).text] : [])];
  const items = within(root, 'table').flatMap(table => itemsIn(table)).map(textOf);
  // Only hidden parts and line numbers can come back from the first reading.
  const mayReveal = (node: HtmlNode): boolean => isDropped(node) || isNumbersOfLines(node) || node.children.some(child => typeof child !== 'string' && mayReveal(child));
  const page = mayReveal(root) ? saidOn(root) : undefined;
  for (const said of texts) {
    const copy = new Copy(said);
    const parts = page ? partsIn(copy, page) ?? [] : [];
    for (const keepsAll of [false, true]) {
      const left = nothingLeft(keepsAll, text !== undefined);
      const shown = new Set(parts.filter(part => keepsAll || !isNumbersOfLines(part as HtmlNode)));
      const blocks = read(shown.size > 0 ? revealed(root, shown) : root, left);
      if (partsIn(copy, saidBy(blocks, left), { markers: left.markers, items, allowsMore: text === undefined })) return blocks;
    }
  }
  return null;
}

function blocksOf(markup: string, options?: HtmlReadOptions): JinshuBlock[] {
  const { blocks } = markupToBlocks(markup, options);
  if (options?.format !== 'markdown' || blocks.length === 0) return [...blocks];
  const { text } = documentToMarkdown(createDocument({ blocks: [...blocks] }));
  return linkedBlocks(readBlocks(text, { format: 'markdown' }));
}

type Cells = readonly (readonly (readonly Inline[])[])[];

/**
 * A range copied from a sheet or a table, as rows of cells; null when what is pasted is anything else, or one cell. Which
 * cell holds what is told by the text of the copy; its HTML adds the marks of a cell that says the same.
 */
export function pastedCells({ html, text }: { readonly html?: string; readonly text: string }, options?: HtmlReadOptions): Cells | null {
  if (!html) return cellsFromTabs(text, options?.format, 1);
  return cellsOfPage(parseHtml(cleanLines(html)), html, text, options);
}

function cellsOfPage(root: HtmlNode, html: string, text: string, options?: HtmlReadOptions): Cells | null {
  const tables: HtmlNode[] = [];
  const isOnlyTable = (node: HtmlNode | string): boolean => {
    if (typeof node === 'string') return node.trim() === '';
    if (formulaOf(node)) return false;
    if (isDropped(node)) return true;
    if (node.tag === 'table') return tables.push(node) === 1;
    return node.tag !== 'img' && node.children.every(isOnlyTable);
  };
  if (!isOnlyTable(root) || tables.length === 0) return null;
  const { rows, width, loose, isCut } = tableGrid(tables[0], true);
  // Cells hold no caption, and no more columns than a table has.
  if (isCut || loose.some(node => textOf(node).trim() !== '')) return null;
  const told = cellsFromTabs(text, options?.format, 1, true);
  // Lines of one cell each may be the lines of one cell.
  if (told && (told[0].length > 1 || told.length === rows.length)) return withMarksOf(rows.map(({ cells }) => cells), told, options);
  if (rows.length * width < 2) return null;
  // Markdown reads no table without a header row.
  const [block] = readWhole(tables[0], html, { ...options, text }, (table, left) => blocksOf(tableMarkup(tableGrid(table, true).rows, true, {}, contextOf(options, left)), options)) ?? [];
  return block?.type === 'table' ? block.rows.map(row => row.cells.map(cell => cell.runs)) : null;
}

/** The cells `told`, each as the HTML cell at its place has it, or the next that says the same; one that says anything else gives nothing. */
function withMarksOf(rows: readonly (readonly (HtmlNode | undefined)[])[], told: Cells, options: HtmlReadOptions | undefined): Cells {
  const isSame = rows.length === told.length && rows[0].length === told[0].length;
  const cells = rows.flat().filter(cell => cell !== undefined);
  const said = (text: string) => text.replace(/\s+/g, ' ').trim();
  let next = 0;
  return told.map((row, at) => row.map((runs, column) => {
    const text = plainOf(runs);
    if (text === '') return runs;
    let cell = isSame ? rows[at][column] : undefined;
    if (!isSame) {
      const found = cells.slice(next, next + 2 * told[0].length + rows[0].length).findIndex(each => said(textOf(each)) === said(text));
      if (found < 0) return runs;
      cell = cells[next + found];
      next += found + 1;
    }
    if (!cell || cell.children.every(child => typeof child === 'string')) return runs;
    const [block] = readWhole(cell, escapeXml(text), { ...options, text }, (page, left) => blocksOf(tableMarkup([{ cells: [page], head: true }], true, {}, contextOf(options, left)), options)) ?? [];
    const read = block?.type === 'table' ? block.rows[0].cells[0].runs : runs;
    // The text that is an address alone is no word on what else is there.
    return textOfCopy(text) !== undefined || said(plainOf(read)) === said(text) ? read : runs;
  }));
}
const plainOf = (runs: readonly Inline[]) => runs.map(run => ('text' in run ? run.text : 'break' in run ? '\n' : '')).join('');
