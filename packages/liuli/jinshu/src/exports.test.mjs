import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { renderPage } from './testing/harness.mjs';

test('the package root gives each component, the provider and the nav hook, which feeds core\'s Outline; tokens.css has a path', async () => {
  const { exports } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
  assert.equal(exports['.'], './src/index.ts');
  assert.equal(exports['./tokens.css'], './tokens.css');
  const screen = await renderPage(`
    import { Outline } from '@liulidesign/core/Outline';
    import { JinshuDiff, JinshuEditor, JinshuProvider, JinshuView, useJinshuNav } from '@liulidesign/jinshu';
    import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
    const doc = createDocument({ title: 'W', blocks: [heading(1, 'Limits', { id: 'h' }), paragraph('Text.', { id: 'p' })] });
    export function render() {
      const nav = useJinshuNav();
      const given = [JinshuDiff, JinshuEditor, JinshuProvider].every(part => typeof part === 'function');
      return (
        <page>
          <Outline {...nav.outline(doc)} title={given ? 'Contents' : 'missing'} />
          <JinshuView doc={doc} nav={nav} />
        </page>
      );
    }`);
  assert.ok(screen.queryAll(node => node.props.ariaLabel === 'Contents').length > 0);
});

test('the diff mode belongs to the component and package entry points', async () => {
  const { default: ts } = await import('typescript');
  const { fileURLToPath } = await import('node:url');
  const paths = ['JinshuDiff/JinshuDiff.tsx', 'index.ts', 'schema/index.ts'].map(file => fileURLToPath(new URL(file, import.meta.url)));
  const program = ts.createProgram(paths, { moduleResolution: ts.ModuleResolutionKind.Bundler, jsx: ts.JsxEmit.Preserve, allowImportingTsExtensions: true });
  const checker = program.getTypeChecker();
  const names = file => checker.getExportsOfModule(checker.getSymbolAtLocation(program.getSourceFile(file))).map(symbol => symbol.name);
  assert.deepEqual(paths.map(file => names(file).includes('JinshuDiffMode')), [true, true, false]);
});
