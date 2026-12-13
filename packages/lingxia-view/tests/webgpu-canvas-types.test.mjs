import { test } from 'node:test';
import assert from 'node:assert/strict';
import ts from 'typescript';
import { fileURLToPath } from 'node:url';

const jsxOptions = { jsx: ts.JsxEmit.ReactJSX, jsxImportSource: '@lingxia/view', paths: { '@lingxia/view/jsx-runtime': [fileURLToPath(new URL('../src/jsx-runtime.d.ts', import.meta.url))] } };
const filename = fileURLToPath(new URL('./fixtures/webgpu-canvas.tsx', import.meta.url));

// The templates' lib has `webworker`, whose OffscreenCanvas the event's canvas is; without it, View's.
for (const lib of [['lib.es2022.d.ts', 'lib.webworker.d.ts'], ['lib.es2022.d.ts']]) {
  test(`a WebGPU canvas's event types the engines' canvas with lib ${lib.join(' + ')}`, () => {
    const program = ts.createProgram([filename], {
      strict: true, noEmit: true, types: [], skipLibCheck: true, lib, target: ts.ScriptTarget.ES2022,
      module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler,
      ...jsxOptions,
    });
    const diagnostics = ts.getPreEmitDiagnostics(program);
    assert.equal(diagnostics.length, 0, ts.formatDiagnosticsWithColorAndContext(diagnostics, {
      getCurrentDirectory: () => '', getCanonicalFileName: value => value, getNewLine: () => '\n',
    }));
  });
}
