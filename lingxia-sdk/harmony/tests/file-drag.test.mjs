import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const source = await readFile(new URL('../lingxia/src/main/ets/view/GpuFiles.ets', import.meta.url), 'utf8');
const ast = ts.createSourceFile('GpuFiles.ts', source, ts.ScriptTarget.Latest, true);
const named = ['TEXT_TYPES', 'FILE_TYPES', 'isOf', 'hasFiles', 'summaryTypes', 'carriesFiles'];
const parts = ast.statements.filter(node =>
  named.includes(node.name?.text ?? node.declarationList?.declarations[0].name.text));
assert.equal(parts.length, named.length);

/** The system's types, each with those above it. */
const above = {
  'general.plain-text': ['general.text', 'general.object'],
  'general.html': ['general.text', 'general.object'],
  'general.png': ['general.image', 'general.media', 'general.object'],
  'general.jpeg': ['general.image', 'general.media', 'general.object'],
};
const context = vm.createContext({
  uniformTypeDescriptor: {
    UniformDataType: {
      TEXT: 'general.text', PLAIN_TEXT: 'general.plain-text', HTML: 'general.html', HYPERLINK: 'general.hyperlink',
      FILE: 'general.file', FILE_URI: 'general.file-uri', IMAGE: 'general.image', VIDEO: 'general.video',
      AUDIO: 'general.audio', OPENHARMONY_PIXEL_MAP: 'openharmony.pixel-map',
    },
    getTypeDescriptor: type => above[type] && { belongsTo: kind => above[type].includes(kind) },
  },
});
vm.runInContext(ts.transpile(parts.map(node => node.getText(ast).replace(/^export /, '')).join('\n')), context);
const summed = summary => context.carriesFiles({ getSummary: () => ({ summary }) });
/** As a phone hands it over, not as the SDK declares it. */
const carries = (...types) => summed(types.map(type => [type, 1]));

test('a drag with a file or a picture lights a drop target', () => {
  for (const types of [['general.file'], ['general.file-uri'], ['general.png'], ['general.video'], ['openharmony.pixel-map'],
    ['general.file-uri', 'general.plain-text'], ['general.html', 'general.jpeg']]) {
    assert.equal(carries(...types), true, types.join());
  }
});

test('a drag of text or of something unknown does not', () => {
  for (const types of [[], ['general.plain-text'], ['general.html', 'general.hyperlink'],
    ['general.plain-text', 'openharmony.pixel-map'], ['com.example.card']]) {
    assert.equal(carries(...types), false, types.join());
  }
});

test('a summary in the form the SDK declares is read as well', () => {
  assert.equal(summed({ 'general.file-uri': 85 }), true);
  assert.equal(summed({ 'general.plain-text': 9 }), false);
});
