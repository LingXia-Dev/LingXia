// Versions and counts on the landing page, read from the packages at build time so they cannot drift.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const json = (path: string) => JSON.parse(readFileSync(join(process.cwd(), '../packages', path), 'utf8'));

export const LINGXIA_VERSION: string = json('lingxia-view/package.json').version;
export const LIULI_VERSION: string = json('liuli/core/package.json').version;

const LIULI = ['core', 'charts', 'jinshu'] as const;
export const liuliPackages = LIULI.map((id) => ({
  id,
  name: `@liulidesign/${id}`,
  count: json(`liuli/${id}/catalog.json`).components.length as number,
}));
export const LIULI_COUNT = liuliPackages.reduce((sum, p) => sum + p.count, 0);

/** Fills `{v}` and `{n}` in a copy string. */
export const fill = (text: string, values: { v?: string; n?: number }) =>
  text.replace('{v}', values.v ?? '').replace('{n}', String(values.n ?? ''));

/** Whether the release carries the showcase as a desktop app. Turn on once those files are in it. */
export const DESKTOP_SHOWCASE = false;
