import { lx } from '@lingxia/logic';

/** A search engine: `template` is an https URL with one `%s` where the words go. */
export interface Engine {
  id: string;
  name: string;
  template: string;
  /** One of the browser's own engines, which cannot be removed. */
  builtIn: boolean;
}

export interface EnginesView {
  items: Engine[];
  defaultId: string;
}

type CustomEngine = Omit<Engine, 'builtIn'>;
interface Stored {
  defaultId: string;
  custom: CustomEngine[];
}

const BUILT_IN: readonly CustomEngine[] = [
  { id: 'google', name: 'Google', template: 'https://www.google.com/search?q=%s' },
  { id: 'bing', name: 'Bing', template: 'https://www.bing.com/search?q=%s' },
  { id: 'duckduckgo', name: 'DuckDuckGo', template: 'https://duckduckgo.com/?q=%s' },
  { id: 'baidu', name: 'Baidu', template: 'https://www.baidu.com/s?wd=%s' },
];
const DEFAULT_ID = 'google';
/** The first run's engine by the device locale's region. */
const REGION_DEFAULTS: Readonly<Record<string, string>> = { CN: 'baidu' };
const STORAGE_KEY = 'searchEngines';
export const MAX_CUSTOM_ENGINES = 16;
const MAX_TEMPLATE_BYTES = 2048;
const MAX_NAME_CHARS = 64;
// Letters only, so a template that puts it in the host still parses and is refused for where it is.
const SENTINEL = 'lingxiasearchterms';

/** Whether `template` is one `%s` in the path or query of an https URL with no user or password. */
export function isValidTemplate(template: string): boolean {
  if (new TextEncoder().encode(template).length > MAX_TEMPLATE_BYTES) return false;
  if (template.split('%s').length !== 2) return false;
  let url: URL;
  try {
    url = new URL(template.replace('%s', SENTINEL));
  } catch {
    return false;
  }
  if (url.protocol !== 'https:' || url.username || url.password || !url.hostname) return false;
  if (url.hostname.includes(SENTINEL) || url.hash.includes(SENTINEL)) return false;
  return url.pathname.includes(SENTINEL) || url.search.includes(SENTINEL);
}

export function isValidName(name: string): boolean {
  const chars = [...name.trim()].length;
  return chars >= 1 && chars <= MAX_NAME_CHARS;
}

/** The URL `template` makes for `words`: a query value (spaces as `+`) or one path segment. */
export function searchUrl(template: string, words: string): string {
  const at = template.indexOf('%s');
  const before = template.slice(0, at);
  const after = template.slice(at + 2);
  const text = words.trim();
  const inQuery = before.split('#')[0].includes('?');
  const encoded = inQuery
    ? new URLSearchParams({ q: text }).toString().slice(2)
    : encodeURIComponent(text).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  return `${before}${encoded}${after}`;
}

/** The region subtag of a locale tag that names one (`zh-Hans-CN` → `CN`). */
export function regionOf(tag: string): string | undefined {
  return tag.split(/[-_]/).slice(1).find((part) => /^[a-z]{2}$/i.test(part))?.toUpperCase();
}

function deviceRegion(): string | undefined {
  return regionOf(new Intl.DateTimeFormat().resolvedOptions().locale);
}

function view(stored: Stored): EnginesView {
  const items: Engine[] = [
    ...BUILT_IN.map((engine) => ({ ...engine, builtIn: true })),
    ...stored.custom.map((engine) => ({ ...engine, builtIn: false })),
  ];
  const defaultId = items.some((item) => item.id === stored.defaultId) ? stored.defaultId : DEFAULT_ID;
  return { items, defaultId };
}

function decode(value: unknown): Stored | undefined {
  const stored = value as Partial<Stored> | null;
  if (typeof stored?.defaultId !== 'string' || !Array.isArray(stored.custom)) return undefined;
  const custom = stored.custom.filter((engine): engine is CustomEngine =>
    typeof engine?.id === 'string' && typeof engine.name === 'string' && typeof engine.template === 'string');
  return { defaultId: stored.defaultId, custom };
}

/** The stored choice; a first run keeps its region's engine, so a later move never changes it. */
async function load(region: () => string | undefined = deviceRegion): Promise<Stored> {
  const stored = await lx.storage.get(STORAGE_KEY, { decode });
  if (stored) return stored;
  const first: Stored = { defaultId: REGION_DEFAULTS[region() ?? ''] ?? DEFAULT_ID, custom: [] };
  await lx.storage.set(STORAGE_KEY, first as never);
  return first;
}

const watchers = new Set<(view: EnginesView) => void>();

async function save(stored: Stored): Promise<EnginesView> {
  await lx.storage.set(STORAGE_KEY, stored as never);
  const next = view(stored);
  for (const watcher of watchers) watcher(next);
  return next;
}

export async function readEngines(region?: () => string | undefined): Promise<EnginesView> {
  return view(await load(region));
}

/** Calls back with the engines now, then after each change any page makes. */
export function watchEngines(onView: (view: EnginesView) => void, signal: AbortSignal): void {
  watchers.add(onView);
  signal.addEventListener('abort', () => watchers.delete(onView), { once: true });
  void readEngines().then((current) => { if (!signal.aborted) onView(current); });
}

export async function setDefaultEngine(id: string): Promise<EnginesView> {
  const stored = await load();
  if (!view(stored).items.some((item) => item.id === id)) return view(stored);
  return save({ ...stored, defaultId: id });
}

export type AddProblem = 'name' | 'template' | 'full';

/** Adds a custom engine; an engine with the same template is answered as it is. */
export async function addEngine(name: string, template: string): Promise<Engine | AddProblem> {
  const [trimmedName, trimmedTemplate] = [name.trim(), template.trim()];
  if (!isValidName(trimmedName)) return 'name';
  if (!isValidTemplate(trimmedTemplate)) return 'template';
  const stored = await load();
  const existing = view(stored).items.find((item) => item.template === trimmedTemplate);
  if (existing) return existing;
  if (stored.custom.length >= MAX_CUSTOM_ENGINES) return 'full';
  const engine = { id: `custom-${Date.now().toString(36)}-${stored.custom.length}`, name: trimmedName, template: trimmedTemplate };
  await save({ ...stored, custom: [...stored.custom, engine] });
  return { ...engine, builtIn: false };
}

/** Removes a custom engine; removing the default falls back to the browser's. */
export async function removeEngine(id: string): Promise<EnginesView> {
  const stored = await load();
  if (!stored.custom.some((engine) => engine.id === id)) return view(stored);
  return save({
    defaultId: stored.defaultId === id ? DEFAULT_ID : stored.defaultId,
    custom: stored.custom.filter((engine) => engine.id !== id),
  });
}

/** The default engine's URL for `words`. */
export async function searchFor(words: string): Promise<string> {
  const current = await readEngines();
  const engine = current.items.find((item) => item.id === current.defaultId) ?? current.items[0];
  return searchUrl(engine.template, words);
}
