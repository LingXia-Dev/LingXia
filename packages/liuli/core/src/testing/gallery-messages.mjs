// The gallery's catalogues compiled for Node renders, which have no `lingxia build`. It takes only
// the ICU the gallery writes (plain `{arg}`, `select`, and a `plural` with `#`), and throws on anything else, so
// a catalogue that outgrows it fails here rather than rendering wrong.
import { mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const gallery = resolve(dirname(fileURLToPath(import.meta.url)), '../../../gallery');

/** `{ key: message }` per declared tag, the source first. */
export function galleryCatalogues() {
  const { languages } = JSON.parse(readFileSync(join(gallery, 'lxapp.json'), 'utf8'));
  const files = new Set(readdirSync(join(gallery, 'i18n')));
  return Object.fromEntries(languages.map(tag => {
    if (!files.has(`${tag}.json`)) throw Error(`gallery: ${tag} is declared but i18n/${tag}.json is missing`);
    const raw = JSON.parse(readFileSync(join(gallery, 'i18n', `${tag}.json`), 'utf8'));
    return [tag, Object.fromEntries(Object.entries(raw).map(([key, entry]) => [key, entry.defaultMessage]))];
  }));
}

/** The argument names a message reads, sorted. */
export function argumentsOf(message) {
  const names = new Set();
  // Top-level `{…}` spans; a select or plural's case texts are messages of their own.
  const spans = text => {
    const out = [];
    for (let i = 0, depth = 0, start = 0; i < text.length; i++) {
      if (text[i] === '{' && depth++ === 0) start = i + 1;
      else if (text[i] === '}' && --depth === 0) out.push(text.slice(start, i));
    }
    return out;
  };
  const visit = text => {
    for (const body of spans(text)) {
      const head = body.match(/^\s*([a-zA-Z]\w*)\s*(?:,\s*(\w+)\s*,)?/);
      if (!head) continue;
      names.add(head[1]);
      if (head[2] === 'select' || head[2] === 'plural') for (const text of spans(body.slice(head[0].length))) visit(text);
    }
  };
  visit(message);
  return [...names].sort();
}

const pluralOf = tag => (tag.split('-')[0] === 'en' ? 'n === 1 ? "one" : "other"' : '"other"');

/** One message as a JS expression over `a` (the arguments) and `n` (the plural count, for `#`). */
function compile(message, tag, key) {
  const parts = [];
  let i = 0;
  let text = '';
  const flush = () => { if (text) parts.push(JSON.stringify(text)); text = ''; };
  while (i < message.length) {
    const c = message[i];
    if (c === '#') { flush(); parts.push('String(n)'); i++; continue; }
    if (c !== '{') { text += c; i++; continue; }
    flush();
    let depth = 0;
    let end = i;
    for (; end < message.length; end++) {
      if (message[end] === '{') depth++;
      else if (message[end] === '}' && --depth === 0) break;
    }
    const body = message.slice(i + 1, end);
    i = end + 1;
    const plain = body.match(/^\s*([a-zA-Z]\w*)\s*$/);
    if (plain) { parts.push(`String(a[${JSON.stringify(plain[1])}])`); continue; }
    const select = body.match(/^\s*([a-zA-Z]\w*)\s*,\s*select\s*,([\s\S]*)$/);
    if (select) {
      const cases = Object.fromEntries([...select[2].matchAll(/\s*([\w-]+)\s*\{((?:[^{}]|\{[^{}]*\})*)\}/g)].map(match => [match[1], compile(match[2], tag, key)]));
      if (!('other' in cases)) throw Error(`gallery i18n/${tag}.json ${key}: a select needs an other case`);
      parts.push(`((v) => ({${Object.entries(cases).map(([which, out]) => `${JSON.stringify(which)}: () => ${out}`).join(', ')}})[Object.hasOwn(${JSON.stringify(Object.fromEntries(Object.keys(cases).map(k => [k, 1])))}, v) ? v : "other"]())(String(a[${JSON.stringify(select[1])}]))`);
      continue;
    }
    const plural = body.match(/^\s*([a-zA-Z]\w*)\s*,\s*plural\s*,([\s\S]*)$/);
    if (!plural) throw Error(`gallery i18n/${tag}.json ${key}: the Node harness reads {arg}, select and plural only`);
    const cases = {};
    for (const match of plural[2].matchAll(/\s*(=\d+|zero|one|two|few|many|other)\s*\{((?:[^{}]|\{[^{}]*\})*)\}/g)) cases[match[1]] = compile(match[2], tag, key);
    const name = JSON.stringify(plural[1]);
    const exact = Object.entries(cases).filter(([which]) => which.startsWith('=')).map(([which, out]) => `n === ${which.slice(1)} ? ${out} : `).join('');
    parts.push(`((n) => { const c = ${pluralOf(tag)}; return ${exact}(${JSON.stringify(Object.keys(cases))}.includes(c) ? ({${Object.entries(cases).filter(([which]) => !which.startsWith('=')).map(([which, out]) => `${JSON.stringify(which)}: () => ${out}`).join(', ')}})[c]() : ${cases.other ?? '""'}); })(Number(a[${name}]))`);
  }
  flush();
  return parts.length ? parts.join(' + ') : '""';
}

let built = null;

/** A compiled `index.js` for `render`'s `messages`, built once per run. */
export function galleryMessages() {
  if (built) return built;
  const dir = mkdtempSync(join(tmpdir(), 'liuli-gallery-i18n-'));
  const catalogues = galleryCatalogues();
  const tags = Object.keys(catalogues);
  tags.forEach((tag, index) => {
    const body = Object.entries(catalogues[tag]).map(([key, message]) => `  ${JSON.stringify(key)}: (a) => { const n = 0; return ${compile(message, tag, key)}; },`).join('\n');
    writeFileSync(join(dir, `m${index}.js`), `export default {\n${body}\n};\n`);
  });
  writeFileSync(join(dir, 'index.js'), [
    ...tags.map((_, index) => `import m${index} from './m${index}.js';`),
    `export const source = ${JSON.stringify(tags[0])};`,
    `export const declared = ${JSON.stringify(tags)};`,
    `export const languages = { ${tags.map((tag, index) => `${JSON.stringify(tag)}: m${index}`).join(', ')} };`,
    'export function formatter() { return {}; }',
    '',
  ].join('\n'));
  built = join(dir, 'index.js');
  return built;
}
