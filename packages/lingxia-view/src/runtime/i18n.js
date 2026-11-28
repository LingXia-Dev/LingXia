// `t(key, args)`: the lxapp's message in the page's language. The lxapp build compiles each
// `i18n/<tag>.json` to one function per message and the page compiler registers them here.
import { render, page } from './state.js';
import { envOf } from './hooks.js';
import { noteEnv } from './memo.js';

let catalogues = null;
const resolvedCatalogues = new Map();

/** `{ source, languages: { [tag]: { [key]: (args, f) => text } }, formatter(tag) }`, from the page compiler. */
export function registerCatalogues(compiled) { catalogues = compiled; formatters.clear(); resolvedCatalogues.clear(); }

/** Registers one per-language catalogue module (`lx:view/<id>/<tag>`), evaluated by the host
 *  before a frame needs it; `declared` is every tag the lxapp has, loaded or not. */
export function registerLanguageCatalogue(tag, messages, formatter, source, declared) {
  catalogues ??= { source, declared, languages: {}, formatter };
  catalogues.languages[tag] = messages;
  formatters.delete(tag);
  resolvedCatalogues.clear();
}

/** The page's language narrowed to a catalogue: exact tag, then same language, then the source. */
function catalogueFor(language) {
  const key = String(language ?? '');
  let found = resolvedCatalogues.get(key);
  if (found) return found;
  const tags = catalogues.declared ?? Object.keys(catalogues.languages);
  const lower = key.toLowerCase();
  const exact = tags.find(tag => tag.toLowerCase() === lower);
  const primary = lower.split('-')[0];
  const tag = exact ?? tags.find(tag => tag.toLowerCase().split('-')[0] === primary) ?? catalogues.source;
  found = { tag, messages: catalogues.languages[tag] };
  resolvedCatalogues.set(key, found);
  return found;
}

export function t(key, args) {
  if (!catalogues) throw Error(`UI_I18N: t('${key}') but the lxapp has no i18n/ catalogues`);
  // Elsewhere (a handler) it is a plain read in the shown page's language.
  const view = render.active ? render.view : page.committed?.view;
  if (!view) throw Error(`UI_SCOPE: t('${key}') before the page's first frame; call it in render or an event handler`);
  if (render.active) noteEnv('language');
  const { tag, messages } = catalogueFor(envOf(view)?.language);
  const message = messages?.[key] ?? catalogues.languages[catalogues.source]?.[key];
  if (!message) throw Error(`UI_I18N: no message '${key}'`);
  return message(args ?? {}, formatter(tag));
}

export function packageText(words, key, args) {
  if (!render.active) throw Error('UI_SCOPE: packageText outside render');
  noteEnv('language');
  const language = envOf(render.view)?.language;
  const own = lxappText(key, language, args);
  if (own !== undefined) return own;
  const primary = String(language ?? '').split(/[-_]/)[0].toLowerCase();
  const tag = Object.keys(words.languages).find(tag => tag.toLowerCase().split('-')[0] === primary) ?? words.source;
  const message = words.languages[tag][key] ?? words.languages[words.source][key];
  if (!message) throw Error(`UI_I18N: no package word '${key}'`);
  return join(message(args ?? {}, words.formatter(tag)));
}

const join = text => Array.isArray(text) ? text.join('') : String(text);

/** The lxapp's own `@view.*` word in the page's catalogue. Only that catalogue's: an override in
 *  the source language must not replace the View's word in another. */
export function lxappText(key, language, args) {
  if (!catalogues) return undefined;
  const { tag, messages } = catalogueFor(language);
  const message = messages?.[key];
  return message ? join(message(args ?? {}, formatter(tag))) : undefined;
}

const formatters = new Map();
function formatter(tag) {
  let f = formatters.get(tag);
  if (!f) formatters.set(tag, f = catalogues.formatter(tag));
  return f;
}
