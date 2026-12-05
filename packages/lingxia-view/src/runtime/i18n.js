// `t(key, args)`: the lxapp's message in the page's language. The lxapp build compiles each
// `i18n/<tag>.json` to one function per message and the page compiler registers them here.
import { render, page } from './state.js';
import { envOf } from './hooks.js';
import { noteEnv } from './memo.js';

let catalogues = null;
const resolvedCatalogues = new Map();
let strictMissing = true;
const warnedMissing = new Set();

/** Dev builds throw on a missing key; release builds log once and return the key. */
export function configureI18n(strict) { strictMissing = strict !== false; }

/** `{ source, languages: { [tag]: { [key]: (args, f) => text } }, formatter(tag, timeZone) }`, from the page compiler. */
export function registerCatalogues(compiled) { catalogues = compiled; formatters.clear(); resolvedCatalogues.clear(); warnedMissing.clear(); }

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

/** Pseudo-localise English text under `en-XA` so package words (@view.*, @liuli.*) match app strings. */
export function pseudoText(text) {
  const s = String(text);
  let out = '';
  for (let i = 0; i < s.length; i++) out += PSEUDO_MAP[s[i]] ?? s[i];
  return `[${out}]`;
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

export function t(key, args) {
  if (!catalogues) throw Error(`VIEW_I18N: t('${key}') but the lxapp has no i18n/ catalogues`);
  // Elsewhere (a handler) it is a plain read in the shown page's language.
  const view = render.active ? render.view : page.committed?.view;
  if (!view) throw Error(`VIEW_SCOPE: t('${key}') before the page's first frame; call it in render or an event handler`);
  if (render.active) { noteEnv('language'); noteEnv('timeZone'); }
  const env = envOf(view);
  const { tag, messages } = catalogueFor(env?.language);
  const message = messages?.[key] ?? catalogues.languages[catalogues.source]?.[key];
  if (!message) {
    if (strictMissing) throw Error(`VIEW_I18N: no message '${key}'`);
    if (!warnedMissing.has(key)) {
      warnedMissing.add(key);
      console.warn(`VIEW_I18N: missing message '${key}'`);
    }
    return String(key);
  }
  return message(args ?? {}, formatter(tag, env?.timeZone));
}

export function packageText(words, key, args) {
  if (!render.active) throw Error('VIEW_SCOPE: packageText outside render');
  noteEnv('language');
  noteEnv('timeZone');
  const { language, timeZone } = envOf(render.view) ?? {};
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
