import { test } from 'node:test';
import assert from 'node:assert/strict';
import ts from 'typescript';
import { fileURLToPath } from 'node:url';
import { acceptsProp } from '../compiler/index.mjs';
import { elements } from '../src/generated/contract.js';
import { fieldOptions } from '../src/generated/wire.js';

// Pages compile with `jsxImportSource: "@lingxia/view"`, its JSX types from the package's jsx-runtime.
const jsxOptions = { jsx: ts.JsxEmit.ReactJSX, jsxImportSource: '@lingxia/view', paths: { '@lingxia/view/jsx-runtime': [fileURLToPath(new URL('../src/jsx-runtime.d.ts', import.meta.url))] } };

test('authoring types preserve binding ownership, page contracts and children', () => {
  const filename = fileURLToPath(new URL('./fixtures/authoring.tsx', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));

  const checker = program.getTypeChecker();
  const authoring = program.getSourceFiles().find(file => file.fileName.endsWith('/generated/authoring.d.ts'));
  let intrinsics;
  const visit = node => {
    if (ts.isInterfaceDeclaration(node) && node.name.text === 'IntrinsicElements') intrinsics = node;
    ts.forEachChild(node, visit);
  };
  visit(authoring);
  const intrinsicElements = checker.getTypeAtLocation(intrinsics).getProperties();
  assert.deepEqual(intrinsicElements.map(symbol => symbol.name).sort(), Object.keys(elements).filter(name => !elements[name].component).sort());
  for (const element of intrinsicElements) {
    const type = checker.getTypeOfSymbolAtLocation(element, intrinsics);
    for (const prop of type.getProperties())
      assert.ok(acceptsProp(element.name, prop.name), `${element.name}.${prop.name} must be accepted at runtime`);
  }
  // Every role the runtime admits from page code is typed, `dialog` for a popover <view> included.
  let props;
  const find = node => {
    if (ts.isInterfaceDeclaration(node) && node.name.text === 'Props') props = node;
    ts.forEachChild(node, find);
  };
  find(authoring);
  const role = checker.getTypeAtLocation(props).getProperty('role');
  const typed = checker.getTypeOfSymbolAtLocation(role, props).types.filter(type => type.isStringLiteral()).map(type => type.value);
  assert.deepEqual(typed.sort(), [...fieldOptions.role].sort());
});

test("a link's target is checked against the project's page registry", () => {
  const filename = fileURLToPath(new URL('./fixtures/link-target.tsx', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
});

test("a page's declared error codes narrow its actions' errors", () => {
  const filename = fileURLToPath(new URL('./fixtures/action-errors.tsx', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
});

test("an action's signature reaches the View as the bridge carries it", () => {
  const filename = fileURLToPath(new URL('./fixtures/action-shapes.tsx', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
});

test("a test's environment is checked against Env", () => {
  const filename = fileURLToPath(new URL('./fixtures/testing-types.ts', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], skipLibCheck: true, target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
});

test("t's key and arguments are checked against the lxapp's catalogue", () => {
  const filename = fileURLToPath(new URL('./fixtures/message-key.tsx', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
});

test('tsc blames the trait a mistake breaks, not another trait of the element', () => {
  const filename = fileURLToPath(new URL('./fixtures/trait-mistakes.tsx', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    ...jsxOptions,
  });
  const reasons = new Map(ts.getPreEmitDiagnostics(program).map(diagnostic => {
    const name = diagnostic.file.text.slice(0, diagnostic.start).match(/(?:const|function) (\w+)[^\n]*$/)[1];
    return [name, ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n').split('\n').slice(-2).join(' ').trim()];
  }));
  for (const [name, reason] of [
    ['open', /Property 'open' does not exist on type/],
    ['undragged', /Property 'drag' is missing in type .* but required in type '\{ drag: "x" \| "y";/],
    ['deaf', /Property 'snapIndex' is missing in type .* but required in type '\{ snapIndex: number;/],
    ['deafDrag', /Property 'snapIndex' is missing in type .* but required in type '\{ snapIndex: number;/],
    ['Both', /^Types of property 'snapIndex' are incompatible\. +Type 'number' is not assignable to type 'undefined'\.$/],
    ['unheard', /Property 'onSnapIndexChange' is missing in type .* but required in type '\{ snapIndex: number; onSnapIndexChange: /],
    ['silent', /Property 'player' is missing in type .* but required in type '\{ src\?: undefined; sources\?: undefined; player: Video; \}'/],
    ['twice', /^Types of property 'sources' are incompatible\. +Type '\{ src: string; label: string; \}\[\]' is not assignable to type 'undefined'\.$/],
  ]) assert.match(reasons.get(name) ?? 'no error', reason, name);
  assert.equal(reasons.size, 8);
});

test("a page's LxError and Logic's LxError carry the same fields, and isLxError narrows by code", () => {
  const filename = fileURLToPath(new URL('./fixtures/lx-error.ts', import.meta.url));
  const program = ts.createProgram([filename], {
    strict: true, noEmit: true, types: [], target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
});

test('compiler declaration surface type-checks and matches runtime exports', async () => {
  const dtsPath = fileURLToPath(new URL('../compiler/index.d.ts', import.meta.url));
  const program = ts.createProgram([dtsPath], {
    strict: true, noEmit: true, skipLibCheck: true, target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
  });
  const diagnostics = ts.getPreEmitDiagnostics(program);
  assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
  }));
  const runtimeCompiler = await import('../compiler/index.mjs');
  const checker = program.getTypeChecker();
  const sourceFile = program.getSourceFile(dtsPath);
  const symbol = checker.getSymbolAtLocation(sourceFile);
  const declaredValues = checker.getExportsOfModule(symbol)
    .filter(exp => exp.flags & (ts.SymbolFlags.Function | ts.SymbolFlags.Variable | ts.SymbolFlags.Alias))
    .map(exp => exp.getName())
    .sort();
  assert.deepEqual(declaredValues, Object.keys(runtimeCompiler).sort());
});
