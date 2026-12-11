import { existsSync, readFileSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, isAbsolute, join, resolve } from 'node:path';

// Options from the lxapp's tsconfig that change how esbuild emits or resolves View code.
const carried = ['experimentalDecorators', 'useDefineForClassFields', 'verbatimModuleSyntax', 'preserveValueImports'];

/** Strips JSONC comments (`//`, `/* … *\/`) and trailing commas while preserving string literals and line count. */
function parseJsonc(text, path) {
  let out = '';
  let i = 0;
  let inString = false;
  while (i < text.length) {
    const ch = text[i];
    if (inString) {
      out += ch;
      if (ch === '\\' && i + 1 < text.length) {
        out += text[i + 1];
        i += 2;
        continue;
      }
      if (ch === '"') inString = false;
      i++;
      continue;
    }
    if (ch === '"') {
      inString = true;
      out += ch;
      i++;
      continue;
    }
    if (ch === '/' && text[i + 1] === '/') {
      i += 2;
      while (i < text.length && text[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && text[i + 1] === '*') {
      i += 2;
      while (i < text.length && !(text[i] === '*' && text[i + 1] === '/')) {
        if (text[i] === '\n') out += '\n';
        i++;
      }
      i += 2;
      continue;
    }
    out += ch;
    i++;
  }
  const normalized = out.replace(/,(\s*[}\]])/g, '$1');
  try {
    return JSON.parse(normalized.replace(/^\uFEFF/, ''));
  } catch (error) {
    throw Error(`${path}: ${error.message}`);
  }
}

function resolveExtendsPath(specifier, fromDir, fromPath) {
  const tryFile = candidate => {
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
    if (!candidate.endsWith('.json') && existsSync(`${candidate}.json`) && statSync(`${candidate}.json`).isFile()) return `${candidate}.json`;
    if (existsSync(candidate) && statSync(candidate).isDirectory()) {
      const inner = join(candidate, 'tsconfig.json');
      if (existsSync(inner) && statSync(inner).isFile()) return inner;
    }
    return undefined;
  };
  if (specifier.startsWith('.') || isAbsolute(specifier)) {
    const found = tryFile(resolve(fromDir, specifier));
    if (found) return found;
  } else {
    const req = createRequire(fromPath);
    for (const target of [specifier, `${specifier}.json`, `${specifier}/tsconfig.json`]) {
      try { return req.resolve(target); } catch {}
    }
  }
  throw Error(`${fromPath}: File '${specifier}' not found.`);
}

function substituteConfigDir(value, dir) {
  if (typeof value === 'string') return value.replaceAll('${configDir}', dir);
  if (Array.isArray(value)) return value.map(item => substituteConfigDir(item, dir));
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, substituteConfigDir(v, dir)]));
  }
  return value;
}

function loadMergedCompilerOptions(configPath, seen = new Set()) {
  const real = resolve(configPath);
  if (seen.has(real)) return {};
  seen.add(real);
  const raw = readFileSync(real, 'utf8');
  const config = parseJsonc(raw, configPath);
  const dir = dirname(real);
  let merged = {};
  if (config?.extends) {
    const bases = Array.isArray(config.extends) ? config.extends : [config.extends];
    for (const spec of bases) {
      if (typeof spec !== 'string') continue;
      const parentPath = resolveExtendsPath(spec, dir, real);
      merged = { ...merged, ...loadMergedCompilerOptions(parentPath, new Set(seen)) };
    }
  }
  const own = substituteConfigDir(config?.compilerOptions ?? {}, dir);
  for (const [key, value] of Object.entries(own)) {
    if (value === undefined) continue;
    if (key === 'baseUrl') {
      merged.baseUrl = resolve(dir, value);
    } else if (key === 'paths') {
      merged.paths = value;
      merged.pathsBasePath = dir;
    } else {
      merged[key] = value;
    }
  }
  return merged;
}

export function findTsconfigPath(root) {
  return ['.lingxia/tsconfig.view.json', 'tsconfig.json'].map(name => join(root, name)).find(existsSync);
}

/**
 * The one tsconfig every bundled file compiles under: the lxapp's View project (the generated
 * `.lingxia/tsconfig.view.json`, which carries the root `tsconfig.json`'s options), with
 * JSX pinned to `h`. Without it esbuild reads the nearest tsconfig per file, so a dependency's
 * `"jsx": "react-jsx"` would switch its components to a JSX runtime the View does not have.
 */
export function viewTsconfig(root) {
  const compilerOptions = { jsx: 'react', jsxFactory: 'h', jsxFragmentFactory: 'Fragment' };
  const path = findTsconfigPath(root);
  if (!path) return { compilerOptions };
  const options = loadMergedCompilerOptions(path);
  // Paths without a baseUrl resolve from the tsconfig that declared them.
  if (options.paths) compilerOptions.paths = options.paths;
  const base = options.baseUrl ?? (options.paths ? options.pathsBasePath : undefined);
  if (base) compilerOptions.baseUrl = base;
  for (const key of carried) if (options[key] !== undefined) compilerOptions[key] = options[key];
  return { compilerOptions };
}

/** Options for cross-module Oxc resolution: the lxapp root, its generated `./$types` directory, and tsconfig path. */
export function checkerOptions(root) {
  const tsconfigPath = findTsconfigPath(root);
  return {
    root,
    rootDirs: [root, join(root, '.lingxia', 'types')],
    ...(tsconfigPath ? { tsconfigPath } : {}),
  };
}
