// Everything the compiler takes from its host: files, paths, hashing, parsing, resolving and bundling.
// Compiler modules import these from here and from nowhere else; Node runs this file, and the
// engine build (scripts/build-engine.mjs) swaps in host-engine.mjs, which the lingxia CLI serves.
// Both export the same names; ENGINE_ABI in host-engine.mjs versions that set.
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

export { existsSync, readFileSync, readdirSync, realpathSync, statSync } from 'node:fs';
export { copyFile, readFile, mkdir, writeFile, realpath, rename, rm, stat } from 'node:fs/promises';
export { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
export { fileURLToPath } from 'node:url';
export { createHash, randomInt } from 'node:crypto';
export { createRequire } from 'node:module';
export { build } from 'esbuild';
export { parseSync } from 'rolldown/utils';
export { ResolverFactory } from 'rolldown/experimental';

/** The absolute path of `file`, relative to the @lingxia/view package root. */
export const packagePath = file => fileURLToPath(new URL(`../${file}`, import.meta.url));

/** Tailwind's default `theme.css`. */
export const tailwindTheme = () => readFile(fileURLToPath(import.meta.resolve('tailwindcss/theme.css')), 'utf8');
