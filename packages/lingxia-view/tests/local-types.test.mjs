import { test } from 'node:test';
import assert from 'node:assert/strict';
import ts from 'typescript';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import schema from '../../../contracts/view/schema.json' with { type: 'json' };

const entry = fileURLToPath(new URL('../src/index.js', import.meta.url));
const options = {
  strict: true, types: [], target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.NodeNext,
  moduleResolution: ts.ModuleResolutionKind.NodeNext, jsx: ts.JsxEmit.ReactJSX, jsxImportSource: '@lingxia/view',
  paths: { '@lingxia/view/jsx-runtime': [fileURLToPath(new URL('../src/jsx-runtime.d.ts', import.meta.url))] },
};

// Compiles `source` as a page module; returns its diagnostics and, when `emit`, its declaration file.
function compile(source, emit = false) {
  const dir = mkdtempSync(join(tmpdir(), 'lingxia-view-local-'));
  try {
    const file = join(dir, 'cells.tsx');
    writeFileSync(file, `import { useLocal, useEditor, type Local } from ${JSON.stringify(entry)};\n${source}`);
    let declaration = '';
    const host = ts.createCompilerHost(options);
    host.writeFile = (name, text) => { if (name.endsWith('cells.d.ts')) declaration = text; };
    const program = ts.createProgram([file], emit ? { ...options, declaration: true, emitDeclarationOnly: true, outDir: dir } : { ...options, noEmit: true }, host);
    const diagnostics = ts.getPreEmitDiagnostics(program).map(diagnostic => ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n'));
    if (emit) program.emit();
    return { diagnostics, declaration };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

test('useLocal results print as named types, never as an expanded object', () => {
  const { diagnostics, declaration } = compile(`export function cells() {
  return { text: useLocal(''), named: useLocal('x'), choice: useLocal<'a' | 'b'>('a'), count: useLocal(0),
    flag: useLocal(false), maybe: useLocal<string | null>(null), record: useLocal({ a: 1 }) };
}`, true);
  assert.deepEqual(diagnostics, []);
  for (const line of ['text: Local<string>;', 'named: Local<string>;', 'choice: Local<"a" | "b">;', 'count: Local<number>;',
    'flag: Local<boolean>;', 'maybe: Local<string | null>;', 'record: Local<{\n'])
    assert.ok(declaration.includes(line), `${line} in\n${declaration}`);
  assert.doesNotMatch(declaration, /readonly value:/);
});

test('a cell holds state and nothing else; an editor\'s commands are on its useEditor handle', () => {
  const absent = ["useLocal('')", "useLocal<'a' | 'b'>('a')", 'useLocal(0)'];
  const { diagnostics } = compile(`export function F() {\n${absent.map(cell => `  ${cell}.focus();`).join('\n')}\n  return null;\n}`);
  assert.equal(diagnostics.filter(text => /Property 'focus' does not exist on type 'Local<.*>'/.test(text)).length, absent.length, diagnostics.join('\n'));
  assert.deepEqual(compile(`export function F() {
  const text = useLocal(''), editor = useEditor();
  editor.focus(); editor.setSelection(0, 0); editor.replaceRange(0, 0, 'x'); editor.showPicker();
  <input ref={editor} bind={text}/>; <textarea ref={editor} value={text.value} onChange={value => text.set(value)}/>;
  return null;
}`).diagnostics, []);
  assert.equal(compile(`export function F() { const editor = useEditor(); return <view ref={editor}/>; }`).diagnostics.length, 1, 'a <view> takes no editor');
});

test('every element with a binding takes a cell of its type from useLocal', () => {
  const initial = { string: "''", boolean: 'false', number: '0' };
  const extra = {
    radio: ' options={[]}', select: ' options={[]}', slider: ' aria-label="x"', dialog: ' open aria-label="x" drag="y" dragSnapPoints={[0, 100]}',
    view: ' drag="y" dragSnapPoints={[0, 100]}', button: ' drag="y" dragSnapPoints={[0, 100]}',
    popover: ' id="p" aria-label="x" drag="y" dragSnapPoints={[0, 100]}',
  };
  const lines = [];
  for (const [name, element] of Object.entries(schema.elements)) {
    const type = element.binding?.type ?? element.props?.snapBind?.type.match(/^Local<(\w+)>$/)?.[1];
    if (!type || element.component) continue;
    const prop = element.binding ? 'bind' : 'snapBind';
    lines.push(`  const ${name}Cell = useLocal(${initial[type]}); <${name} ${prop}={${name}Cell}${extra[name] ?? ''}/>;`);
    // A cell typed in a part's props passes through too.
    lines.push(`  const ${name}Held: Local<${type}> = ${name}Cell; <${name} ${prop}={${name}Held}${extra[name] ?? ''}/>;`);
  }
  assert.ok(lines.length >= 18, 'every bindable element is covered');
  assert.deepEqual(compile(`export function F() {\n${lines.join('\n')}\n  return null;\n}`).diagnostics, []);
});

test('a text cell is a Local<string> wherever one is taken', () => {
  assert.deepEqual(compile(`function Part(props: { bind: Local<string> }) { return <input bind={props.bind}/>; }
export function F() { const text: Local<string> = useLocal(''); <Part bind={text}/>; <Part bind={useLocal('x')}/>; return null; }`).diagnostics, []);
});

test('useLocal rejects functions and built-in non-JSON objects (Set, Map, Date, RegExp, Promise)', () => {
  for (const expr of ['() => 1', 'new Set([1])', 'new Map()', 'new Date()', '/abc/', 'Promise.resolve(1)']) {
    const { diagnostics } = compile(`export function F() { useLocal(${expr}); return null; }`);
    assert.equal(diagnostics.length, 1, `${expr}: ${diagnostics.join('\n')}`);
  }
});

