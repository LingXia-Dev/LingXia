// D8: every interface of the binding's table keeps its WebIDL name, minified as release pages
// are: engines read `error.constructor.name` (three tells GPUOutOfMemoryError so).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { interfaces, namespaces } from '../src/runtime/webgpu/index.js';

const entry = fileURLToPath(new URL('../src/runtime/webgpu/index.js', import.meta.url));
const minified = (async () => {
  const result = await build({ entryPoints: [entry], bundle: true, write: false, format: 'esm', target: 'es2020', minify: true, platform: 'neutral' });
  return import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString('base64')}`);
})();

for (const name of Object.keys(interfaces)) {
  test(`${name} keeps its name, minified too`, async () => {
    assert.equal(interfaces[name].name, name);
    const { interfaces: built } = await minified;
    assert.equal(built[name]?.name, name);
  });
}

test('the table is every GPU* class the binding exports, and the namespaces are not classes', async () => {
  const modules = await Promise.all(['objects', 'errors', 'gpu', 'device', 'setlike', 'canvas'].map(file => import(`../src/runtime/webgpu/${file}.js`)));
  const exported = new Set(modules.flatMap(module => Object.entries(module))
    .filter(([key, value]) => /^(GPU|WGSL)/.test(key) && typeof value === 'function' && /^class\b|^function\b/.test(Function.prototype.toString.call(value)))
    .map(([key]) => key));
  // GPUObjectBase is the spec's mixin, not an interface.
  exported.delete('GPUObjectBase');
  for (const name of exported) assert.ok(name in interfaces, `${name} is in the interface table`);
  for (const name of Object.keys(namespaces)) assert.equal(typeof namespaces[name], 'object');
});
