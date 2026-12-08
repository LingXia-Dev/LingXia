// `t(key, args)`: the lxapp's message in the page's language. The lxapp build compiles each
// `i18n/<tag>.json` to one function per message and the page compiler registers them here.
import { render, page } from './state.js';
import { envOf } from './hooks.js';
import { noteEnv } from './memo.js';
import { h, Fragment, elementType } from './nodes.js';

let catalogues = null;
const resolvedCatalogues = new Map();
let strictMissing = true;
const warnedMissing = new Set();

/** Dev builds throw on a missing key or tag function; release builds log once and fall back to text. */
export function configureI18n(strict) { strictMissing = strict !== false; }

/** `{ source, languages: { [tag]: { [key]: (args, f) => text } }, formatter(tag, timeZone) }`, from the page compiler. */
export function registerCatalogues(compiled) { catalogues = compiled; formatters.clear(); resolvedCatalogues.clear(); warnedMissing.clear(); warnedTagged.clear(); }

/** Registers one per-language catalogue module (`lx:view/<id>/<tag>`), evaluated by the host
 *  before a frame needs it; `declared` is every tag the lxapp has, loaded or not. */
export function registerLanguageCatalogue(tag, messages, formatter, source, declared) {
  catalogues ??= { source, declared, languages: {}, formatter };
  catalogues.languages[tag] = messages;
  formatters.clear();
  resolvedCatalogues.clear();
}

function effectiveScript(tag) {
  const parts = String(tag ?? '').toLowerCase().split(/[-_]/);
  const lang = parts[0];
  let script = null;
  let region = null;
  for (let i = 1; i < parts.length; i++) {
    const p = parts[i];
    if (!script && !region && p.length === 4 && /^[a-z]{4}$/.test(p)) script = p;
    else if (!region && (/^[a-z]{2}$/.test(p) || /^\d{3}$/.test(p))) region = p;
  }
  if (script) return script;
  if (lang === 'zh') {
    if (region === 'tw' || region === 'hk' || region === 'mo') return 'hant';
    if (region === 'cn' || region === 'sg' || region === 'my') return 'hans';
  }
  return null;
}

/** Narrow `language` to a candidate in `tags` without crossing scripts (e.g. zh-Hant never falls back to zh-Hans). */
export function narrowTag(language, tags, source) {
  const lower = String(language ?? '').toLowerCase();
  const exact = tags.find(tag => tag.toLowerCase() === lower);
  if (exact) return exact;
  const primary = lower.split(/[-_]/)[0];
  const wantScript = effectiveScript(lower);
  let best = null;
  let bestScore = -1;
  for (const tag of tags) {
    const candLower = tag.toLowerCase();
    if (candLower.split(/[-_]/)[0] !== primary) continue;
    const candScript = effectiveScript(candLower);
    if (wantScript && candScript && wantScript !== candScript) continue;
    const score = wantScript && candScript && wantScript === candScript ? 2 : 1;
    if (score > bestScore) { bestScore = score; best = tag; }
  }
  return best ?? source;
}

const PSEUDO_MAP = {
  a: 'á', b: 'ƀ', c: 'ç', d: 'ð', e: 'é', f: 'ƒ', g: 'ĝ', h: 'ĥ', i: 'í', j: 'ĵ', k: 'ķ', l: 'ļ', m: 'ɱ',
  n: 'ñ', o: 'ó', p: 'þ', q: 'ǫ', r: 'ŕ', s: 'š', t: 'ţ', u: 'ú', v: 'ṽ', w: 'ŵ', x: 'ẋ', y: 'ý', z: 'ž',
  A: 'Á', B: 'Ɓ', C: 'Ç', D: 'Ð', E: 'É', F: 'Ƒ', G: 'Ĝ', H: 'Ĥ', I: 'Í', J: 'Ĵ', K: 'Ķ', L: 'Ļ', M: 'Ɱ',
  N: 'Ñ', O: 'Ó', P: 'Þ', Q: 'Ǫ', R: 'Ŕ', S: 'Š', T: 'Ţ', U: 'Ú', V: 'Ṽ', W: 'Ŵ', X: 'Ẋ', Y: 'Ý', Z: 'Ž',
};

/** Pseudo-localise English text under `en-XA` as the CLI does an lxapp's catalogue, so package words
 *  (@view.*, @liuli.*) are as long as app strings: accented, two in five longer, bracketed. */
export function pseudoText(text) {
  const s = String(text);
  let out = '';
  for (let i = 0; i < s.length; i++) out += PSEUDO_MAP[s[i]] ?? s[i];
  const length = [...s].length;
  return `[${out}${'~'.repeat(Math.ceil(length / 5) * 2)}]`;
}

export function isPseudoEnXA(language) {
  return String(language ?? '').toLowerCase() === 'en-xa';
}

/** The page's language narrowed to a catalogue: exact tag, then same language/script, then the source. */
function catalogueFor(language) {
  const key = String(language ?? '');
  let found = resolvedCatalogues.get(key);
  if (found) return found;
  const tags = catalogues.declared ?? Object.keys(catalogues.languages);
  const tag = narrowTag(key, tags, catalogues.source);
  found = { tag, messages: catalogues.languages[tag] };
  resolvedCatalogues.set(key, found);
  return found;
}

/** The message and its formatter in the language shown; `null` (after a release warning) when no catalogue has it. */
function lookup(call, key) {
  if (!catalogues) throw Error(`VIEW_I18N: ${call}('${key}') but the lxapp has no i18n/ catalogues`);
  // Elsewhere (a handler) it is a plain read in the shown page's language.
  const view = render.active ? render.view : page.committed?.view;
  if (!view) throw Error(`VIEW_SCOPE: ${call}('${key}') before the page's first frame; call it in render or an event handler`);
  if (render.active) { noteEnv('language'); noteEnv('timeZone'); }
  const env = envOf(view);
  const { tag, messages } = catalogueFor(env?.language);
  const message = messages?.[key] ?? catalogues.languages[catalogues.source]?.[key];
  if (message) return { message, f: formatter(tag, env?.timeZone) };
  if (strictMissing) throw Error(`VIEW_I18N: no message '${key}'`);
  if (!warnedMissing.has(key)) {
    warnedMissing.add(key);
    console.warn(`VIEW_I18N: missing message '${key}'`);
  }
  return null;
}

const warnedTagged = new Set();

export function t(key, args) {
  const found = lookup('t', key);
  if (!found) return `[${key}]`;
  const { message, f } = found;
  return join(message(args ?? {}, {
    ...f,
    tag: (fn, contents) => {
      if (strictMissing) throw Error(`VIEW_I18N: t('${key}') has tags; use t.rich or t.plain`);
      if (!warnedTagged.has(key)) {
        warnedTagged.add(key);
        console.warn(`VIEW_I18N: t('${key}') has tags; use t.rich or t.plain`);
      }
      return contents;
    },
  }));
}

/** The message with its tags dropped and their contents kept: text for a prop. */
t.plain = function plain(key, args) {
  const found = lookup('t.plain', key);
  if (!found) return `[${key}]`;
  const { message, f } = found;
  return join(message(args ?? {}, { ...f, tag: (fn, contents) => contents }));
};

/** The message as runs, each tag's contents handed to the caller's function for its `<span>` or `<link>`. */
t.rich = function rich(key, args) {
  const found = lookup('t.rich', key);
  if (!found) return `[${key}]`;
  const { message, f } = found;
  const seen = Object.create(null);
  return message(args ?? {}, {
    ...f,
    tag: (fn, contents, name) => {
      if (typeof fn !== 'function') {
        if (strictMissing) throw Error(`VIEW_I18N: t.rich('${key}') needs a function for <${name}>`);
        return contents;
      }
      const node = fn(contents);
      const type = elementType(node);
      if (strictMissing && type !== 'span' && type !== 'link')
        throw Error(`VIEW_I18N: t.rich('${key}') <${name}> returns ${type === undefined ? 'no element' : `<${typeof type === 'string' ? type : type.name || 'component'}>`}; return a <span> or <link>`);
      // Keyed by tag and occurrence, so a run keeps its identity when a translation or a plural
      // case moves it; isolated as an argument is, so its direction cannot reorder the sentence.
      seen[name] = (seen[name] ?? 0) + 1;
      const text = textOf(contents);
      const isolated = f.i(text)[0] !== text;
      return h(Fragment, { key: `${name}#${seen[name]}` }, ...(isolated ? ['\u2068', node, '\u2069'] : [node]));
    },
  });
};

const textOf = contents => typeof contents === 'string' ? contents
  : Array.isArray(contents) ? contents.map(part => typeof part === 'string' || typeof part === 'number' ? part : '').join('') : '';

export function packageText(words, key, args) {
  const view = render.active ? render.view : page.committed?.view;
  if (!view) throw Error(`VIEW_SCOPE: packageText('${key}') before the page's first frame; call it in render or an event handler`);
  if (render.active) { noteEnv('language'); noteEnv('timeZone'); }
  const { language, timeZone } = envOf(view) ?? {};
  const own = lxappText(key, language, args, timeZone);
  if (own !== undefined) return own;
  const tag = narrowTag(language, Object.keys(words.languages), words.source);
  const message = words.languages[tag][key] ?? words.languages[words.source][key];
  if (!message) throw Error(`VIEW_I18N: no package word '${key}'`);
  const text = join(message(args ?? {}, words.formatter(tag, zone(timeZone))));
  return isPseudoEnXA(language) ? pseudoText(text) : text;
}

const join = text => Array.isArray(text) ? text.join('') : String(text);

/** The lxapp's own `@view.*` word in the page's catalogue. Only that catalogue's: an override in
 *  the source language must not replace the View's word in another. */
export function lxappText(key, language, args, timeZone) {
  if (!catalogues) return undefined;
  const { tag, messages } = catalogueFor(language);
  const message = messages?.[key];
  return message ? join(message(args ?? {}, formatter(tag, timeZone))) : undefined;
}

// The page's zone, as `format` reads it.
const zone = timeZone => timeZone || 'UTC';

const formatters = new Map();
function formatter(tag, timeZone) {
  const key = `${tag}\u0000${zone(timeZone)}`;
  let f = formatters.get(key);
  if (!f) formatters.set(key, f = catalogues.formatter(tag, zone(timeZone)));
  return f;
}
