import ts from 'typescript';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';

// Options from the lxapp's tsconfig that change how esbuild emits or resolves View code.
const carried = ['experimentalDecorators', 'useDefineForClassFields', 'verbatimModuleSyntax', 'preserveValueImports'];

/**
 * The one tsconfig every bundled file compiles under: the lxapp's View project (the generated
 * `.lingxia/tsconfig.view.json`, which carries the root `tsconfig.json`'s options), with
 * JSX pinned to `h`. Without it esbuild reads the nearest tsconfig per file, so a dependency's
 * `"jsx": "react-jsx"` would switch its components to a JSX runtime the View does not have.
 */
export function viewTsconfig(root) {
  const compilerOptions = { jsx: 'react', jsxFactory: 'h', jsxFragmentFactory: 'Fragment' };
  const path = ['.lingxia/tsconfig.view.json', 'tsconfig.json'].map(name => join(root, name)).find(existsSync);
  if (!path) return { compilerOptions };
  const { config, error } = ts.readConfigFile(path, ts.sys.readFile);
  if (error) throw Error(`${path}: ${ts.flattenDiagnosticMessageText(error.messageText, '\n')}`);
  const { options } = ts.parseJsonConfigFileContent(config, ts.sys, dirname(path), undefined, path);
  // Paths without a baseUrl resolve from the tsconfig that declared them.
  if (options.paths) compilerOptions.paths = options.paths;
  const base = options.baseUrl ?? (options.paths ? options.pathsBasePath : undefined);
  if (base) compilerOptions.baseUrl = base;
  for (const key of carried) if (options[key] !== undefined) compilerOptions[key] = options[key];
  return { compilerOptions };
}

/** The audit's type checker reads pages as the lxapp's View tsconfig does: JSX from `@lingxia/view/jsx-runtime`, each page's `./$types` beside it. */
export function checkerOptions(root) {
  return { jsx: ts.JsxEmit.ReactJSX, jsxImportSource: '@lingxia/view', rootDirs: [root, join(root, '.lingxia', 'types')] };
}
