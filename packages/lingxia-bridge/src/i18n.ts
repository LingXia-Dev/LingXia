import { getLanguage } from './runtime-env';

declare global {
  /** The lxapp's messages and their arguments, declared by the generated `.lingxia/types/i18n.generated.d.ts`. */
  interface LxAppMessages {}
}

/** A key from the lxapp's `i18n/` catalogues (or `string` until the build generates `LxAppMessages`). */
export type MessageKey = keyof LxAppMessages extends never ? string : keyof LxAppMessages & string;

type MessageArgs<K extends MessageKey> = keyof LxAppMessages extends never
  ? [args?: Readonly<Record<string, unknown>>]
  : K extends keyof LxAppMessages
    ? {} extends LxAppMessages[K]
      ? [args?: LxAppMessages[K]]
      : [args: LxAppMessages[K]]
    : [args?: Readonly<Record<string, unknown>>];

type Message = (args: Record<string, unknown>, formatter: unknown) => unknown;

/** What the lxapp build compiles `i18n/` to; the page entry registers it before the page renders. */
export interface CompiledCatalogues {
  source: string;
  languages: Record<string, Record<string, Message>>;
  formatter(tag: string): unknown;
}

let catalogues: CompiledCatalogues | null = null;
const formatters = new Map<string, unknown>();
const resolvedTags = new Map<string, string>();

export function registerCatalogues(compiled: CompiledCatalogues): void {
  catalogues = compiled;
  formatters.clear();
  resolvedTags.clear();
}

function effectiveScript(tag: string): string | null {
  const parts = tag.toLowerCase().split(/[-_]/);
  const lang = parts[0];
  let script: string | null = null;
  let region: string | null = null;
  for (let i = 1; i < parts.length; i++) {
    const p = parts[i];
    if (!script && !region && /^[a-z]{4}$/.test(p)) script = p;
    else if (!region && (/^[a-z]{2}$/.test(p) || /^\d{3}$/.test(p))) region = p;
  }
  if (script) return script;
  if (lang === 'zh') {
    if (region === 'tw' || region === 'hk' || region === 'mo') return 'hant';
    if (region === 'cn' || region === 'sg' || region === 'my') return 'hans';
  }
  return null;
}

/** The page's language narrowed to a catalogue: exact tag, then same language/script, then the source. */
function catalogueFor(compiled: CompiledCatalogues, language: string): string {
  const cached = resolvedTags.get(language);
  if (cached !== undefined) return cached;
  const tags = Object.keys(compiled.languages);
  const lower = language.toLowerCase();
  const exact = tags.find((entry) => entry.toLowerCase() === lower);
  let tag = exact;
  if (!tag) {
    const primary = lower.split(/[-_]/)[0];
    const wantScript = effectiveScript(lower);
    let bestScore = -1;
    for (const entry of tags) {
      const entryLower = entry.toLowerCase();
      if (entryLower.split(/[-_]/)[0] !== primary) continue;
      const candScript = effectiveScript(entryLower);
      if (wantScript && candScript && wantScript !== candScript) continue;
      const score = wantScript && candScript && wantScript === candScript ? 2 : 1;
      if (score > bestScore) {
        bestScore = score;
        tag = entry;
      }
    }
  }
  const resolved = tag ?? compiled.source;
  resolvedTags.set(language, resolved);
  return resolved;
}

/**
 * The lxapp's message `key` in the page's language (`getLanguage()`). Reads the language at the call,
 * so re-render on `subscribeLanguage`; React's `useText()` does.
 */
export function t<K extends MessageKey>(key: K, ...rest: MessageArgs<K>): string {
  const args = rest[0];
  if (!catalogues) throw Error(`VIEW_I18N: t('${key}') but the lxapp has no i18n/ catalogues`);
  const tag = catalogueFor(catalogues, getLanguage());
  const message = catalogues.languages[tag]?.[key] ?? catalogues.languages[catalogues.source]?.[key];
  if (!message) throw Error(`VIEW_I18N: no message '${key}'`);
  let formatter = formatters.get(tag);
  if (formatter === undefined) formatters.set(tag, (formatter = catalogues.formatter(tag)));
  const text = message((args ?? {}) as Record<string, unknown>, formatter);
  return Array.isArray(text) ? text.join('') : String(text);
}
