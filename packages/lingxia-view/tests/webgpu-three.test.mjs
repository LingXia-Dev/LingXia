// three.js r187's WebGPU path through the binding, against a native side that decodes every
// stream and settles requests as a device with no errors would: the fixture's triangle
// (`MeshBasicNodeMaterial`, with and without MSAA) inits, sizes its buffers from the canvas (D2)
// and draws a frame into the canvas texture, using nothing the binding lacks.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { dirname } from 'node:path';
import { readFileSync, writeFileSync } from 'node:fs';
import { build } from 'esbuild';
import ts from 'typescript';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { gpuTaskEnd, resetGpuDevices, exposeWebGPU, interfaces, namespaces, gpu } from '../src/runtime/webgpu/index.js';
import { OffscreenCanvas } from '../src/runtime/gpu-canvas.js';
import { decode } from './support/webgpu-decode.mjs';

const fixture = fileURLToPath(new URL('../../../lingxia-sdk/fixtures/hello-webgpu/components/three-triangle.ts', import.meta.url));
const settle = () => new Promise(resolve => setImmediate(resolve));

const traceModule = fixture.replace('three-triangle.ts', 'trace.ts');
const traceFile = fixture.replace('three-triangle.ts', 'traces/three-triangle.json');

async function bundle(transform = text => text) {
  const result = await build({
    stdin: { contents: `export * from ${JSON.stringify(fixture)}; export * from ${JSON.stringify(traceModule)};`, resolveDir: dirname(fixture), loader: 'ts' },
    bundle: true, write: false, format: 'esm', target: 'es2020', platform: 'neutral', metafile: true,
    nodePaths: [fileURLToPath(new URL('../../node_modules', import.meta.url)), fileURLToPath(new URL('../node_modules', import.meta.url))],
    logLevel: 'silent',
  });
  bundle.inputs = Object.keys(result.metafile.inputs);
  return `data:text/javascript;base64,${Buffer.from(transform(result.outputFiles[0].text)).toString('base64')}`;
}

function native(t) {
  const commands = [], news = [], warnings = [];
  let frames = [];
  const answer = command => {
    if (!command.request) return null;
    if (command.op === 'popErrorScope') return { request: command.request, scope: null };
    if (command.op === 'createRenderPipeline' || command.op === 'createComputePipeline') return { request: command.request, pipeline: null };
    if (command.op === 'onSubmittedWorkDone') return { request: command.request, work: true };
    if (command.op === 'mapAsync') return { request: command.request, map: null };
    return null;
  };
  Object.assign(globalThis, {
    __lingxiaWarn: message => warnings.push(message),
    __lingxiaGpuAdapter: () => JSON.stringify({ features: ['core-features-and-limits', 'float32-filterable'], limits: {}, info: { vendor: 'apple' } }),
    __lingxiaGpuPreferredFormat: () => 'bgra8unorm',
    __lingxiaGpuWgslFeatures: () => '[]',
    __lingxiaGpuRequestDevice: request => JSON.stringify({ device: 1, features: ['core-features-and-limits', ...JSON.parse(request).features], limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      for (const command of decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength))) {
        commands.push(command);
        const item = answer(command);
        if (item) news.push(item);
      }
      return news.length ? 1 : 0;
    },
    __lingxiaGpuTake: () => JSON.stringify({ done: news.splice(0), errors: [] }),
    __lingxiaGpuPoll: () => (news.length ? 1 : 0),
    __lingxiaGpuReadMapped: (id, buffer, offset, size) => new ArrayBuffer(size),
    __lingxiaGpuConfigure: (device, canvas, json) => commands.push({ op: 'configure', ...JSON.parse(json) }),
    __lingxiaGpuUnconfigure: () => {},
    __lingxiaGpuCurrentTexture: (device, canvas, id, width, height) => { frames.push([width, height]); return 0; },
    __lingxiaGpuPresent: () => commands.push({ op: 'present' }),
  });
  const globals = { ...interfaces, ...namespaces, navigator: { gpu, userAgent: 'LingXia/0.32 (Darwin)' } };
  const saved = Object.keys(globals).map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  exposeWebGPU();
  Object.defineProperty(globalThis, 'navigator', { value: globals.navigator, configurable: true, writable: true });
  // three schedules frames with `requestAnimationFrame`; the test runs them.
  const callbacks = [];
  globalThis.requestAnimationFrame = callback => callbacks.push(callback);
  // View's scope is the worker's: `self` is the global, as three reads it.
  globalThis.self = globalThis;
  globalThis.cancelAnimationFrame = () => {};
  setPageTasks(true);
  t.after(() => {
    resetGpuDevices();
    for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key];
    for (const [name, descriptor] of saved) if (descriptor) Object.defineProperty(globalThis, name, descriptor); else delete globalThis[name];
    delete globalThis.__lingxiaWarn; delete globalThis.requestAnimationFrame; delete globalThis.cancelAnimationFrame; delete globalThis.self;
  });
  return { commands, warnings, callbacks, frames: () => frames };
}

// Drives page tasks until `promise` settles; each turn ends as a host task does.
async function done(promise) {
  let state = 'pending', value;
  promise.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  // Fast hosts can finish hundreds of setImmediate turns before the fixture's timer fires.
  const deadline = Date.now() + 2000;
  while (state === 'pending' && Date.now() < deadline) { runYields(); gpuTaskEnd(); await settle(); }
  if (state === 'error') throw value;
  if (state === 'pending') throw Error('still pending');
  return value;
}

for (const antialias of [false, true]) {
  test(`three.js draws the fixture's triangle into the canvas${antialias ? ' with MSAA' : ''}`, async t => {
    const { commands, warnings, callbacks, frames } = native(t);
    const { threeTriangle, record } = await import(await bundle());
    // A 100.5 x 60.3 pt box at scale 2: three floors to 201 x 120 px; the canvas takes it (D1).
    const canvas = new OffscreenCanvas(201, 121);
    const scene = await done(threeTriangle(canvas, { width: 100.5, height: 60.3, scale: 2 }, antialias));
    assert.deepEqual([canvas.width, canvas.height], [201, 120], 'setDrawingBufferSize sized the canvas');
    // One animation frame, as a page task.
    const frame = callbacks.shift();
    assert.equal(typeof frame, 'function', 'three asked for a frame');
    const recording = record('three-triangle');
    await done(Promise.resolve().then(() => frame(16)));
    const trace = recording.stop();
    assert.ok(trace.frame.some(([method]) => method === 'draw'), 'the recorder saw the draw');
    assert.ok(trace.frame.at(-1)[0] === 'submit' || trace.frame.some(([method]) => method === 'submit'));
    // The fixture's recorded mix is this frame's (RECORD=1 rewrites it).
    if (!antialias) {
      const text = JSON.stringify(trace, null, 1) + '\n';
      if (process.env.RECORD) writeFileSync(traceFile, text);
      assert.deepEqual(JSON.parse(readFileSync(traceFile, 'utf8')).frame.map(([method]) => method), trace.frame.map(([method]) => method));
    }
    gpuTaskEnd();
    await done(new Promise(resolve => setTimeout(resolve, 10)));
    const ops = commands.map(command => command.op);
    const configure = commands.find(command => command.op === 'configure');
    assert.equal(configure?.format, 'bgra8unorm');
    assert.ok(ops.includes('createRenderPipeline'), 'a pipeline for the material');
    assert.ok(ops.includes('draw') || ops.includes('drawIndexed'), 'the triangle is drawn');
    assert.ok(ops.includes('submit'));
    assert.ok(ops.includes('present'), 'the frame presents at the task\'s end');
    assert.deepEqual(frames().at(-1), [201, 120], 'the canvas texture is the drawing buffer');
    const attachments = commands.filter(command => command.op === 'createTexture').map(command => command.descriptor);
    const depth = attachments.find(descriptor => /depth/.test(String(descriptor?.format)));
    assert.ok(depth, 'three made its depth buffer');
    if (antialias) assert.ok(attachments.some(descriptor => descriptor?.sampleCount === 4), 'and a 4x colour buffer');
    assert.deepEqual(warnings.filter(message => /uncaptured/.test(message)), []);
    scene.resize({ width: 50, height: 30, scale: 2 });
    assert.deepEqual([canvas.width, canvas.height], [100, 60]);
    scene.dispose();
  });
}

// D10: View pages are a worker scope, with no `window` or `document`. Every free reference to
// either in the bundle that is not a `typeof` operand becomes a recorded throw, as it would be in a
// worker; a reference behind a `typeof` guard never runs here, so only an unguarded one records.
function instrumentDom(text) {
  const file = ts.createSourceFile('bundle.js', text, ts.ScriptTarget.ES2020, true, ts.ScriptKind.JS);
  const host = ts.createCompilerHost({});
  const program = ts.createProgram({ rootNames: ['bundle.js'], options: { allowJs: true, noLib: true, noResolve: true, types: [] },
    host: { ...host, getSourceFile: name => (name === 'bundle.js' ? file : undefined), fileExists: name => name === 'bundle.js', readFile: () => text } });
  const checker = program.getTypeChecker();
  const edits = [];
  let guards = 0;
  const visit = node => {
    if (ts.isIdentifier(node) && (node.text === 'window' || node.text === 'document')) {
      const parent = node.parent;
      const shorthand = ts.isShorthandPropertyAssignment(parent);
      const free = !(parent.name === node && !shorthand)
        && !(shorthand ? checker.getShorthandAssignmentValueSymbol(parent) : checker.getSymbolAtLocation(node));
      if (free && ts.isTypeOfExpression(parent)) guards++;
      else if (free) {
        const read = `__domRead(${JSON.stringify(node.text)}, ${edits.length})`;
        edits.push([node.getStart(file), node.end, shorthand ? `${node.text}: ${read}` : read]);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  instrumentDom.found = { guards, reads: edits.length };
  let out = text;
  for (const [start, end, replacement] of edits.reverse()) out = out.slice(0, start) + replacement + out.slice(end);
  return out;
}

test("three's import and its canvas-given render path read no window or document without a guard (D10)", async t => {
  const { callbacks } = native(t);
  const touched = [];
  globalThis.__domRead = (name, site) => {
    touched.push(`${name} #${site} in ${/at ([^\s(]+)/.exec(Error().stack.split('\n')[2] ?? '')?.[1] ?? '?'}`);
    throw new ReferenceError(`${name} is not defined`);
  };
  t.after(() => { delete globalThis.__domRead; });
  assert.equal(typeof globalThis.window, 'undefined');
  assert.equal(typeof globalThis.document, 'undefined');
  const { threeTriangle } = await import(await bundle(instrumentDom));
  // The bundled three is the fixture's, so upgrading the fixture's three re-runs this on the new one.
  const resolved = bundle.inputs.find(path => /node_modules\/three\/build\//.test(path));
  assert.ok(resolved, 'three is bundled from a package');
  const pin = JSON.parse(readFileSync(fixture.replace('components/three-triangle.ts', 'package.json'), 'utf8')).devDependencies.three;
  const installed = JSON.parse(readFileSync(resolved.replace(/build\/.*$/, 'package.json'), 'utf8')).version;
  assert.equal(installed, pin, 'the tested three is the fixture\'s');
  // The probe saw three's DOM references: guarded ones, and unguarded ones on paths a canvas avoids.
  assert.ok(instrumentDom.found.guards > 0 && instrumentDom.found.reads > 0, JSON.stringify(instrumentDom.found));
  for (const antialias of [false, true]) {
    const canvas = new OffscreenCanvas(201, 121);
    const scene = await done(threeTriangle(canvas, { width: 100.5, height: 60.3, scale: 2 }, antialias));
    const frame = callbacks.shift();
    await done(Promise.resolve().then(() => frame(16)));
    scene.resize({ width: 50, height: 30, scale: 2 });
    await done(Promise.resolve().then(() => callbacks.shift()(32)));
    scene.dispose();
    gpuTaskEnd();
  }
  assert.deepEqual(touched, []);
});
