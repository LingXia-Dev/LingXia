import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, readdir, rm, symlink } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { audioProblems, audit, buildPages, identify, literalAliasHints } from '../compiler/index.mjs';
import { AUDIO_NODES } from '../src/runtime/audio-nodes.js';
import { AudioContext } from '../src/runtime/audio.js';
import { build } from './support/build.mjs';
import { viewScript } from '../compiler/compatibility.mjs';
import { stabilizeClosures } from '../compiler/stable-closures.mjs';
import { classElementProblem } from '../src/style/hints.js';
import { runInNewContext } from 'node:vm';
import { viewAbi, viewContract } from '../src/generated/wire.js';
import { tree, decode, points } from './support/wire.mjs';
import { loadScripts } from './support/script.mjs';

globalThis.__lingxiaViewHost = { viewAbi, contract: viewContract };
const clean = source => assert.deepEqual(audit(source, 'page.tsx'), []);
const flags = (source, pattern) => assert.match(audit(source, 'page.tsx').join('\n'), pattern);

async function project(files, run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-compiler-'));
  try {
    for (const [name, contents] of Object.entries(files)) {
      await mkdir(dirname(join(root, name)), { recursive: true });
      await writeFile(join(root, name), contents);
    }
    await run(root, page => build(root, [page ?? 'page.tsx'], join(root, 'dist')));
  } finally { await rm(root, { recursive: true, force: true }); }
}
async function load(root, name = 'page') {
  const source = await readFile(join(root, `dist/${name}.js`), 'utf8');
  loadScripts(null).run(source);
  return source;
}
const describePage = (view = { data: {}, env: {} }) => globalThis.__lingxiaDescribe(globalThis.__lingxiaRender, view);

test('Web Audio: missing members, DOM audio libraries and unbound three audio fail the build', () => {
  const page = 'pages/play/index.tsx';
  assert.deepEqual(audioProblems(page, ['src/a.ts'], ['const g = context.createGain(); g.connect(context.destination);']), []);
  assert.match(audioProblems(page, [], ['const a = context.createAnalyser();'])[0], /VIEW_AUDIO: createAnalyser is not in View audio, which mixes gain, stereo panner/);
  assert.match(audioProblems(page, [], ['new OfflineAudioContext(2, 48000, 48000)'])[0], /VIEW_AUDIO: OfflineAudioContext/);
  assert.match(audioProblems(page, ['node_modules/@pixi/sound/lib/index.mjs'], [])[0], /VIEW_MODULE: @pixi\/sound plays through DOM audio/);
  assert.match(audioProblems(page, ['node_modules/howler/dist/howler.js'], [])[0], /VIEW_MODULE: howler/);
  const three = ['node_modules/three/build/three.module.js'];
  assert.match(audioProblems(page, three, ["import { AudioContext } from 'three';"])[0], /VIEW_AUDIO: three's AudioContext is a holder/);
  assert.match(audioProblems(page, three, ['const listener = new THREE.AudioListener();'])[0], /setContext\(context\) with the page's context on every open/);
  assert.deepEqual(audioProblems(page, three, ['THREE.AudioContext.setContext(context); new THREE.AudioListener();']), []);
});

test('Web Audio: only a call to a missing member or class fails; feature tests and guarded files pass', () => {
  const page = 'pages/play/index.tsx';
  const fails = text => audioProblems(page, [], [text])[0]?.match(/VIEW_AUDIO: (\w+) is not/)?.[1];
  assert.equal(fails('const reverb = context.createConvolver();'), 'createConvolver');
  assert.equal(fails('const reverb = new ConvolverNode(context);'), 'ConvolverNode');
  assert.equal(fails("context.audioWorklet.addModule('dsp.js');"), 'audioWorklet');
  for (const text of [
    '// context.createConvolver() would add reverb',
    "const hint = 'createConvolver()';",
    'if (context.createConvolver) context.createConvolver();',
    'const reverb = context.createConvolver?.();',
    "if (typeof ConvolverNode === 'function') new ConvolverNode(context);",
    "if ('createConvolver' in context) context.createConvolver();",
  ]) assert.equal(fails(text), undefined, text);
  // The supported factories come from the same table the runtime installs.
  for (const { factory, mixed } of AUDIO_NODES) {
    assert.equal(fails(`context.${factory}();`), mixed ? undefined : factory, factory);
    assert.equal(typeof AudioContext.prototype[factory], mixed ? 'function' : 'undefined', factory);
  }
});

test('a compiled entry runs only on a host of its exact View contract, refusing before author code runs', () => {
  const source = viewScript('0.25.1', {}, 'globalThis.didRender = true;');
  const run = context => runInNewContext(source, context)(() => {}, { exports: {} }, {}, new Uint32Array(1));
  for (const host of [undefined, { viewAbi }, { contract: viewContract },
    { viewAbi, contract: '0000000000000000' },
    { viewAbi: viewAbi - 1, contract: viewContract },
    { viewAbi: viewAbi + 1, contract: viewContract }]) {
    const context = { __lingxiaViewHost: host };
    assert.throws(() => run(context), /VIEW_COMPAT/);
    assert.equal(context.didRender, undefined);
  }
  const context = { __lingxiaViewHost: globalThis.__lingxiaViewHost };
  run(context);
  assert.equal(context.didRender, true);
});

test('audit collects every problem with its source position', () => {
  const problems = audit('const a = <div/>;\nconst b = <text onClick={x} style={{alignItems:"center", widthPercent:1}}/>;\ndocument.title;', 'page.tsx');
  assert.deepEqual(problems, [
    'page.tsx:1:11: VIEW_TAG: unsupported tag <div>; use <view>',
    'page.tsx:2:17: VIEW_PROP: onClick is not a property of <text>',
    'page.tsx:2:37: VIEW_STYLE: alignItems is not supported on <text>',
    'page.tsx:2:58: VIEW_STYLE: unknown style property widthPercent',
    'page.tsx:3:1: VIEW_DOM: document is unavailable in GPU Views',
  ]);
});

test('component member expressions are not intrinsic tags; fragments and DOM globals are diagnosed', () => {
  clean("import * as components from './components'; export function render(){return <components.Card custom={true}/>}");
  flags('export function render(){return <unsupported/>}', /VIEW_TAG/);
  for (const source of ['const metadata = {window: 1}; metadata.window;', 'function read(document) { return document.title; }', 'const window = 1; const metadata = {window};'])
    clean(source);
  for (const source of ['window.location;', 'const metadata = {window};', 'function read(document) { return document; } document.title;']) flags(source, /VIEW_DOM/);
  flags('export function render(){ return <button onClick={() => lx.ui.toast("hi")}>Hi</button> }', /VIEW_LX: lx is Logic-only; do the call in a Logic action/);
  flags('import { lx } from "@lingxia/logic";\nexport function render(){ return <button onClick={() => lx.ui.toast("hi")}>Hi</button> }', /VIEW_LX: @lingxia\/logic is Logic-only/);
  for (const source of ['const lx = { n: 1 }; export const n = lx.n;', 'const metadata = { lx: 1 }; metadata.lx;', 'import type { NavTarget } from "@lingxia/logic"; export type T = NavTarget;']) clean(source);
  flags('export function render(){return <><text>Hello</text></>}', /VIEW_FRAGMENT/);
  flags('export const render = () => (<><text>Hello</text></>);', /VIEW_FRAGMENT/);
  clean('export function render(){return <page data-state="open" className="data-[state=open]:p-4"><text>x</text></page>}');
  flags('export function render(){return <page dataState="open"><text>x</text></page>}', /VIEW_PROP: dataState is not a property of <page>; data attributes are written data-state/);
  for (const name of ['testId', 'testID', 'dataTestId'])
    flags(`export function render(){return <text ${name}="t">x</text>}`, /; a test id is data-testid \(`id` names popover and aria targets\)/);
  clean('function Rows(){return <><text>a</text><text>b</text></>} export function render(){return <page><Rows/><>{[1].map(n => <text key={String(n)}>x</text>)}</></page>}');
});

test('HTML tags, other frameworks\' prop names and a row scroll get the View way to write them', () => {
  flags('export function render(){return <div><p>x</p></div>}', /VIEW_TAG: unsupported tag <div>; use <view>/);
  flags('export function render(){return <view><h2>x</h2></view>}', /VIEW_TAG: unsupported tag <h2>; use <text role="heading" aria-level=\{2\}>/);
  flags('export function render(){return <view><a>x</a></view>}', /VIEW_TAG: unsupported tag <a>; use <button to> for a block that navigates, or <link> inside <text>/);
  flags('export function render(){return <view><img/></view>}', /VIEW_TAG: unsupported tag <img>; use <image>/);
  flags('export function render(){return <button onclick={() => {}}>Go</button>}', /VIEW_PROP: onclick is not a property of <button>; write onClick/);
  flags('export function render(){return <button onPress={() => {}}>Go</button>}', /VIEW_PROP: onPress is not a property of <button>; write onClick/);
  flags('export function render(){return <view class="p-4" />}', /VIEW_PROP: class is not a property of <view>; write className/);
  flags('export function render(){return <view ariaLabel="Card" />}', /VIEW_PROP: ariaLabel is not a property of <view>; write aria-label/);
  flags('export function render(){return <input bind={d} aria-label="x" maxlength={3} />}', /VIEW_PROP: maxlength is not a property of <input>; write maxLength/);
  // A misspelling names the nearest prop the element takes, and a name like none of them gets no guess.
  flags('const a = <view aria-labl="Card" />;', /VIEW_PROP: aria-labl is not a property of <view>; did you mean aria-label\?/);
  flags('const a = <image alt="" onLod={f} />;', /VIEW_PROP: onLod is not a property of <image>; did you mean onLoad\?/);
  flags('const a = <button isDisabled aria-label="Save" />;', /VIEW_PROP: isDisabled is not a property of <button>; did you mean disabled\?/);
  // Two letters from `ref` and one from `bind`, and nothing to do with either.
  flags('const a = <text href="x">A</text>;', /VIEW_PROP: href is not a property of <text>(?!;)/);
  flags('const a = <input kind="x" aria-label="A" />;', /VIEW_PROP: kind is not a property of <input>(?!;)/);
  flags('const a = <view foo="Card" />;', /VIEW_PROP: foo is not a property of <view>$/);
  assert.equal(classElementProblem('flex-row', 'flexDirection', 'scroll'),
    'VIEW_CLASS_ELEMENT: flex-row does not apply to <scroll>; a <scroll> lays its children in a column: scroll sideways with overflow-x-auto and put a <view className="flex-row"> inside');
});

test('spread and explicit props obey one element contract', () => {
  for (const source of ['const view = <text {...{typo:true}}>Hello</text>;', 'const props = {typo:true}; const view = <text {...props}/>;',
    'const view = <input type="search" {...{secure:true}}/>;']) flags(source, /VIEW_PROP/);
  clean('const props = {children:"Hello",className:"text-sm"}; const view = <text {...props}/>;');
  flags('const view = <list count={keys.length} itemKeys={keys} row={renderRow}/>;', /VIEW_TAG: unsupported tag <list>; use <List> from @lingxia\/view/);
  flags('const view = <scroll itemKeys={keys}/>;', /VIEW_PROP: itemKeys is not a property of <scroll>/);
  clean('const x = <input bind={draft} aria-label="Note" placeholder="Write" type="text" inputMode="numeric" autoFocus onSubmit={save} disabled/>;');
  clean('const x = <textarea aria-label="Note" value="" onChange={change} disabled={false}/>;');
  flags('const x = <textarea enabled={false}/>;', /VIEW_PROP: enabled/);
  clean('const x = <checkbox value={true}><view className="flex-row"><text>Task</text></view></checkbox>;');
  clean('const x = <switch aria-label="Task" bind={on}/>;');
  for (const prop of ['secure', 'keyboard="text"', 'onInput={find}']) flags(`const x=<input type="search" ${prop}/>;`, /VIEW_PROP/);
  for (const name of ['onClick', 'onInput', 'onSubmit']) flags(`const x=<slider aria-label="Range" ${name}={update}/>;`, /VIEW_PROP/);
  flags('const x=<radio-option/>;', /VIEW_TAG/);
  flags('const x=<radio/>;', /VIEW_TAG/);
  flags('const icon=<vector paths={paths} onClick={click}/>;', /VIEW_PROP/);
  for (const [tag, prop] of [['text', 'lines={2}'], ['view', 'columns={3}'], ['image', 'fit="cover"']]) flags(`const x=<${tag} ${prop}/>;`, /VIEW_PROP/);
});

test('inline styles are CSS-named and checked per element', () => {
  clean('const x=<view className="grid" style={{gridTemplateColumns:3}}><text style={{lineClamp:2}}>Card</text></view>;');
  clean('const x=<view className="grid *:col-start-1 *:row-start-1"><text style={{position:"absolute",top:-5,left:10}}>Top</text></view>;');
  clean('const x=<view style={{display:"grid",gridTemplateColumns:3}}/>;');
  flags('const x=<text style={{gridTemplateColumns:3}}>A</text>;', /VIEW_STYLE: gridTemplateColumns is not supported on <text>/);
  flags('const x=<text style={{offset:{x:1}}}/>;', /VIEW_STYLE: unknown style property offset/);
  flags('const view = <view style={{animation:null}}/>;', /VIEW_ANIMATION/);
});

test('a literal role on the wrong element fails the build with where it goes', () => {
  clean('const a = <view role="tablist"><button role="tab" onClick={f}>A</button></view>;');
  clean('const a = <popover id="s" role={open ? "dialog" : undefined} mode="manual" aria-label="Sheet"/>;');
  clean('const a = <text role={label ? "img" : undefined} aria-label={label}>★</text>;');
  clean('const a = <view role={role}/>;');
  for (const [source, message] of [
    ['<view role="tab"/>', 'role="tab" belongs on a <button>'],
    ['<button role="toolbar" onClick={f}>x</button>', 'role="toolbar" belongs on a <view>'],
    ['<button role="spinbutton" onClick={f}>x</button>', 'role="spinbutton" belongs on an <input>'],
    ['<view role="combobox"/>', 'role="combobox" belongs on an <input> or a <button>'],
    ['<text role="list">x</text>', 'a <text> takes role heading, listitem, alert, status, tooltip, gridcell, columnheader, rowheader, option or img'],
    ['<button role="list" onClick={f}>x</button>', 'a <button> takes an item role'],
    ['<scroll role="option"/>', 'a <scroll> takes a container role'],
    ['<input aria-label="Find" role="listbox"/>', 'an <input> takes role combobox or spinbutton only'],
    ['<image src="a.png" alt="" role="option"/>', 'an <image> keeps its own role'],
    ['<view role="alertdialog"/>', 'role="alertdialog" goes on a <dialog>'],
    ['<view role="img"/>', 'role="img" goes on a <view> or <text> with an aria-label'],
    ['<view role="img" aria-label=" "/>', 'role="img" goes on a <view> or <text> with an aria-label'],
    ['<view role="dialog" aria-label="x"/>', 'role="dialog" goes on a <popover>'],
    ['<dialog role="group" aria-label="x"/>', 'a <dialog> keeps its own role'],
    ['<view role={wide ? "list" : "tab"}/>', 'role="tab" belongs on a <button>'],
  ]) {
    const problems = audit(`const a = ${source};`, 'page.tsx');
    assert.equal(problems.length, 1, source);
    assert.ok(problems[0].startsWith(`page.tsx:1:${source.indexOf('role') + 11}: VIEW_PROP: ${message}`), problems[0]);
  }
});

test('a prop its role or element cannot carry fails the build with what it needs', () => {
  clean('const a = <text role="heading" aria-level={2}>Title</text>;');
  clean('const a = <text role={level ? "heading" : undefined} aria-level={level}>Title</text>;');
  clean('const a = <view role={role} aria-level={2}/>;');
  clean('const a = <button role="menuitemcheckbox" aria-checked="mixed" keepOpen onClick={f}>All</button>;');
  clean('const a = <popover id="p" mode="auto" open onOpenChange={f} onCloseRequest={g} role="dialog" aria-modal aria-label="Sheet"/>;');
  clean('const a = <dialog aria-label="Done" aria-modal open/>;');
  clean('const a = <view role="grid" aria-label="Days" onPageTurn={f}/>;');
  clean('const a = <popover id="p" mode={kind} onCloseRequest={g}/>;');
  clean('const a = <popover {...rest} open/>;');
  clean('const a = <view role="progressbar" aria-valuenow={40} aria-valuetext="40%"/>;');
  clean('const a = <view onAdjust={f} aria-valuenow={4} aria-valuemin={0} aria-valuemax={9}/>;');
  clean('const a = <slider aria-label="Volume" value={v} onChange={f} aria-valuetext="loud"/>;');
  clean('const a = <input aria-label="City" role="combobox" aria-valuetext="Paris" aria-activedescendant="o1"/>;');
  // A textarea whose keys move through a list points at it as an input does.
  clean('const a = <textarea aria-label="Note" aria-controls="list" aria-activedescendant="o1"/>;');
  clean('const a = <view role="row" aria-level={2}/>;');
  clean('const a = <text role="columnheader" aria-sort="descending">Name</text>;');
  clean('const a = <button disabled={false} aria-disabled onClick={f}>x</button>;');
  clean('const a = <text interestFor="full" aria-label="5 December 2026">2h ago</text>;');
  for (const [source, prop, message] of [
    ['<text aria-level={2}>x</text>', 'aria-level', 'aria-level belongs on role="heading", "treeitem", or a "row" inside role="grid"'],
    ['<button role="tab" aria-level={2} onClick={f}>x</button>', 'aria-level', 'aria-level belongs on role="heading", "treeitem", or a "row" inside role="grid"'],
    ['<input aria-label="A" aria-controls="list"/>', 'aria-controls', 'aria-controls belongs on role="combobox" or a <textarea> whose keys move through a list'],
    ['<button role="radio" aria-checked="mixed" onClick={f}>x</button>', 'aria-checked', 'aria-checked="mixed" goes on role="menuitemcheckbox"'],
    ['<button role="tab" aria-checked={false} onClick={f}>x</button>', 'aria-checked', 'aria-checked goes on role="radio"'],
    ['<popover id="p" aria-modal/>', 'aria-modal', 'aria-modal belongs on a <popover role="dialog">'],
    ['<dialog aria-label="x" aria-modal={false}/>', 'aria-modal', 'a <dialog> is always modal'],
    ['<view onPageTurn={f}/>', 'onPageTurn', 'onPageTurn belongs to a <view role="grid">'],
    ['<button aria-actions="a" onClick={f}>x</button>', 'aria-actions', 'aria-actions belongs to an element with drag or onPointer'],
    ['<button keepOpen onClick={f}>x</button>', 'keepOpen', 'keepOpen belongs on a menu item'],
    ['<view open/>', 'open', 'open is not a property of <view>'],
    ['<view anchor="b"/>', 'anchor', 'anchor is not a property of <view>'],
    ['<view onCloseRequest={g}/>', 'onCloseRequest', 'onCloseRequest is not a property of <view>'],
    ['<view aria-valuenow={3}/>', 'aria-valuenow', 'aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar"'],
    ['<view aria-checked/>', 'aria-checked', 'aria-checked is not a property of <view>'],
    ['<input aria-label="City" role="combobox" aria-valuenow={3}/>', 'aria-valuenow', 'role="combobox" takes aria-valuetext only'],
    ['<scroll onSnapIndexChange={g}/>', 'onSnapIndexChange', 'onSnapIndexChange reports the snap index you pass in snapIndex'],
    ['<text aria-sort="ascending">x</text>', 'aria-sort', 'aria-sort belongs on role="columnheader" or "rowheader"'],
    ['<button disabled aria-disabled>x</button>', 'aria-disabled', 'disabled and aria-disabled both disable it'],
    ['<text interestFor="full">x</text>', 'interestFor', 'interestFor on a <text> or <view> needs aria-label'],
    ['<view interestFor="full"/>', 'interestFor', 'interestFor on a <text> or <view> needs aria-label'],
  ]) {
    const problems = audit(`const a = ${source};`, 'page.tsx');
    assert.equal(problems.length, 1, `${source}: ${problems.join('; ')}`);
    assert.ok(problems[0].startsWith(`page.tsx:1:${source.indexOf(` ${prop}`) + 12}: VIEW_PROP: ${message}`), problems[0]);
  }
});

test('snapBind and snapIndex on one element fail the build; either alone passes', () => {
  clean('const a = <scroll snapIndex={i} onSnapIndexChange={g}/>;');
  clean('const a = <view drag="y" snapBind={c} aria-label="S"/>;');
  clean('const a = <scroll {...rest} snapIndex={i}/>;');
  assert.deepEqual(audit('const a = <scroll snapIndex={i}/>;', 'page.tsx'), ['page.tsx:1:19: VIEW_PROP: snapIndex controls the position, so it needs onSnapIndexChange to hear where a swipe settled; use snapBind to let the element keep the index itself']);
  clean('const a = <scroll snapBind={controlled ? undefined : c} snapIndex={controlled ? i : undefined} onSnapIndexChange={controlled ? g : undefined}/>;');
  assert.deepEqual(audit('const a = <scroll snapBind={c} snapIndex={1}/>;', 'page.tsx').map(problem => problem.split(': ').slice(1).join(': ')), [
    'VIEW_PROP: snapBind and snapIndex both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange',
    'VIEW_PROP: snapIndex and snapBind both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange',
  ]);
});

test('a <video> names one source, or a player that has one', () => {
  clean('const a = <video src="a.mp4"/>;');
  clean('const a = <video player={hero}/>;');
  clean('const a = <video {...rest}/>;');
  assert.deepEqual(audit('const a = <video/>;', 'page.tsx'), ['page.tsx:1:12: VIEW_PROP: a <video> needs a source: add src (one file) or sources (a choice of quality), or player={useVideo()} to show a player another <video> gives a source']);
  assert.deepEqual(audit('const a = <video src="a.mp4" sources={list}/>;', 'page.tsx').map(problem => problem.split(': ').slice(1).join(': ')), [
    'VIEW_PROP: src and sources both name the video; give src for one file, or sources for a choice of quality',
    'VIEW_PROP: sources and src both name the video; give src for one file, or sources for a choice of quality',
  ]);
});

test('a <span> outside <text> fails the build with the fix', () => {
  clean('const a = <text>A <span className="font-bold">b</span> <link to="/t"><span>c</span></link></text>;');
  clean('function Code() { return <span>x</span>; }');
  clean('const a = <view><Code/></view>;');
  assert.deepEqual(audit('const a = <view><span>loose</span></view>;', 'page.tsx'), ['page.tsx:1:17: VIEW_TEXT: <span> belongs inside <text>; wrap it in a <text>']);
  assert.deepEqual(audit('const a = <button onClick={f}><span>Go</span></button>;', 'page.tsx'), ['page.tsx:1:31: VIEW_TEXT: <span> belongs inside <text>; wrap it in a <text>']);
});

test('a run takes only its run props: an id or aria state on a <span> or an inline <link> fails the build', () => {
  clean('const a = <text dir="rtl">A <span className="font-bold" data-testid="b" key="b">b</span> <link to="/t" aria-describedby="h">c</link></text>;');
  clean('const a = <view><button to={{ page: "t" }} id="card" aria-describedby="h" aria-busy><text>Card</text></button></view>;');
  assert.deepEqual(audit('const a = <text><span id="x">b</span></text>;', 'page.tsx'), ['page.tsx:1:23: VIEW_PROP: <span> is a run of its <text>; put id on the <text>']);
  assert.deepEqual(audit('const a = <text><link to="/t" aria-hidden>b</link></text>;', 'page.tsx'), ['page.tsx:1:31: VIEW_PROP: <link> is a run of its <text>; put aria-hidden on the <text>']);
});

test('a unitless lineHeight past the multiplier cap fails the build with both fixes', () => {
  clean('const a = <text style={{lineHeight: 1.5}}>x</text>;');
  clean('const a = <text style={{lineHeight: "24px"}}>x</text>;');
  assert.deepEqual(audit('const a = <text style={{lineHeight: 24}}>x</text>;', 'page.tsx'),
    ['page.tsx:1:25: VIEW_STYLE_VALUE: lineHeight 24 is a multiple of the font size (24×), not a length; write "24px", or a leading-* class']);
  assert.deepEqual(audit('const a = <view style={{flexGrow: 20000, width: -1, flexBasis: 16385, padding: -1, marginTop: -20000}} />;', 'page.tsx'), [
    'page.tsx:1:25: VIEW_STYLE_VALUE: flexGrow takes a number from 0 to 16384; got 20000',
    'page.tsx:1:42: VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got -1',
    'page.tsx:1:53: VIEW_STYLE_VALUE: flexBasis takes a number from 0 to 16384; got 16385',
    'page.tsx:1:71: VIEW_STYLE_VALUE: padding takes a number from 0 to 16384; got -1',
    'page.tsx:1:84: VIEW_STYLE_VALUE: marginTop takes a number from -16384 to 16384; got -20000',
  ]);
  assert.deepEqual(audit('const big = 20000; const a = <view style={{padding: big}} />;', 'page.tsx'),
    ['page.tsx:1:44: VIEW_STYLE_VALUE: padding takes a number from 0 to 16384; got 20000']);
});

test('a link is a run inside text and needs to or onClick; a block that navigates is <button to>', async () => {
  clean('const a = <view><button to={{ page: "p" }} className="p-4 gap-2 active:bg-accent focus-visible:ring-2"><text>A</text><button onClick={f}>B</button></button></view>;');
  flags('const a = <view><link to="/p"><text>A</text></link></view>;', /VIEW_PROP: a <link> is a run inside <text>; a block that navigates is <button to>/);
  clean('const a = <text>See <link to="/t" className="underline">terms</link></text>;');
  clean('const a = <text>{items.map(item => <link key={item} onClick={f}>{item}</link>)}</text>;');
  flags('const a = <text><link>x</link></text>;', /VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press/);
  flags('const a = <button to={{ page: "a" }} onClick={f}>A</button>;', /VIEW_PROP: a <button to> follows its link and does nothing else/);
  clean('const a = <button to={{ page: "a" }}><text>Read <link to="/b">more</link></text></button>;');
  flags('const a = <text><link to="/t" style={{padding: 4}}>x</link></text>;', /VIEW_STYLE: padding is not supported on <link>/);
  await project({ 'page.tsx': `export function render() {
  return <view>
    <text><link to="/t" className="p-4">x</link></text>
    <button to={{ page: 'c' }} className="p-4 rounded-lg active:bg-accent"><text>card</text></button>
  </view>;
}` }, async (root, build) => {
    const error = await build().catch(error => error);
    assert.match(error.message, /page.tsx:3:\d+: VIEW_CLASS_ELEMENT: p-4 does not apply to <link>/);
    assert.doesNotMatch(error.message, /page.tsx:4:/);
  });
});

test('in a logic: false lxapp a literal link only Logic could follow fails the build; one the build cannot see is left to the press', async () => {
  const logicOff = source => audit(source, 'page.tsx', { logic: false }).join('\n');
  const needsLogic = /VIEW_LINK: to=\{\{ (app|url|declared) \}\} needs Logic, and lxapp.json sets "logic": false; link to one of this lxapp's pages \(\{ page \}\), tabs \(\{ tab \}\) or \{ back \}, or turn Logic on/;
  for (const to of ['{ url: "https://example.com" }', '{ app: "other", page: "home" }', '{ declared: "help" }', 'ok ? { page: "a" } : ({ "url": u })'])
    assert.match(logicOff(`const a = <button to={${to}}>A</button>;`), needsLogic, to);
  assert.match(logicOff('const a = <text><link to={{ url }}>docs</link></text>;'), /page.tsx:1:\d+: VIEW_LINK: to=\{\{ url \}\}/);
  for (const to of ['{ page: "detail" }', '{ tab: "dark" }', '{ back: 1 }', 'target'])
    assert.deepEqual(audit(`const a = <button to={${to}}>A</button>;`, 'page.tsx', { logic: false }), [], to);
  clean('const a = <button to={{ url: "https://example.com" }}>A</button>;');
  // The build reads the lxapp's own lxapp.json.
  const page = `export function render() { return <view><button to={{ url: 'https://example.com' }}><text>Docs</text></button></view>; }`;
  await project({ 'lxapp.json': '{ "appId": "x", "logic": false }', 'page.tsx': page }, async (root, build) => {
    const error = await build().catch(error => error);
    assert.match(error.message, /page.tsx:1:\d+: VIEW_LINK: to=\{\{ url \}\} needs Logic/);
  });
  await project({ 'lxapp.json': '{ "appId": "x" }', 'page.tsx': page }, async (root, build) => {
    await build();
  });
});

test('one build reports every page with problems, not only the first', async () => {
  const page = cls => `export function render() { return <view className="${cls}"><text>A</text></view>; }`;
  await project({ 'a.tsx': page('not-a-utility'), 'ok.tsx': page('p-4'), 'b.tsx': page('also-not-one') }, async root => {
    const error = await build(root, ['a.tsx', 'ok.tsx', 'b.tsx'], join(root, 'dist')).catch(error => error);
    assert.match(error.message, /^a.tsx: 1 authoring problem\na.tsx:1:\d+: VIEW_CLASS_UNKNOWN: not-a-utility/);
    assert.match(error.message, /\nb.tsx: 1 authoring problem\nb.tsx:1:\d+: VIEW_CLASS_UNKNOWN: also-not-one/);
  });
});

test('a problem in a component several pages share is listed under the first of them, and each of them fails', async () => {
  const page = cls => `import { Bar } from './bar';\nexport function render() { return <view${cls ? ` className="${cls}"` : ''}><Bar/></view>; }`;
  await project({
    'bar.tsx': 'export function Bar() { return <view><button onPress={() => {}}><text>A</text></button><text className="no-such">B</text></view>; }',
    'a.tsx': page(), 'b.tsx': page('also-not-one'), 'c.tsx': page(),
  }, async root => {
    const error = await build(root, ['a.tsx', 'b.tsx', 'c.tsx'], join(root, 'dist')).catch(error => error);
    assert.deepEqual(error.message.split('\n').map(line => line.replace(/(VIEW_\w+: \S+).*/, '$1')), [
      'a.tsx: 2 authoring problems',
      'bar.tsx:1:46: VIEW_PROP: onPress',
      'bar.tsx:1:104: VIEW_CLASS_UNKNOWN: no-such',
      'b.tsx: 1 authoring problem',
      'b.tsx:2:51: VIEW_CLASS_UNKNOWN: also-not-one',
      'c.tsx: see the problems above',
    ]);
    // Alone, the page says what is wrong itself.
    await assert.rejects(build(root, ['c.tsx'], join(root, 'dist')), /^Error: c.tsx: 2 authoring problems\nbar.tsx:1:46: VIEW_PROP: onPress/);
  });
});

test('class diagnostics separate unknown, unsupported and wrong-element utilities and report all at once', async () => {
  await project({ 'page.tsx': `export function render(view) {
  return <view className="grid-cols-2 not-a-utility transition-[padding]">
    <text className={view.data.on ? "grid-cols-2" : "items-center"}>A</text>
    <view className="active:bg-danger hover:p-4 focus-visible:bg-danger read-only:opacity-70"/>
    <view className="cursor-grab active:cursor-grabbing hover:cursor-pointer" onPointer={() => {}}/>
  </view>;
}` }, async (root, build) => {
    const error = await build().catch(error => error);
    const lines = error.message.split('\n');
    assert.match(lines[0], /page.tsx: 9 authoring problems/);
    assert.ok(!lines.some(line => /active:cursor-grabbing/.test(line)), error.message);
    for (const pattern of [
      /^page.tsx:3:\d+: VIEW_CLASS_ELEMENT: grid-cols-2 does not apply to <text>; layout classes go on the element that holds it$/,
      /^page.tsx:2:\d+: VIEW_CLASS_UNKNOWN: not-a-utility is not a Tailwind utility$/,
      /^page.tsx:2:\d+: VIEW_CLASS_UNSUPPORTED: transition-\[padding\]: the native renderer does not support transition of padding animates layout/,
      /^page.tsx:3:\d+: VIEW_CLASS_ELEMENT: items-center does not apply to <text>; layout classes go on the element that holds it$/,
      /^page.tsx:4:\d+: VIEW_CLASS_ELEMENT: active:bg-danger needs a control; <view> is never pressed$/,
      /^page.tsx:4:\d+: VIEW_CLASS_ELEMENT: hover:p-4: hover styles change paint only, not paddingTop, paddingRight, paddingBottom, paddingLeft$/,
      /^page.tsx:4:\d+: VIEW_CLASS_ELEMENT: focus-visible:bg-danger needs an element that takes focus; <view> never does$/,
      /^page.tsx:5:\d+: VIEW_CLASS_ELEMENT: hover:cursor-pointer: the cursor follows the pointer already; put cursor-\* on the element, or active:cursor-\* for a press or drag$/,
      /^page.tsx:4:\d+: VIEW_CLASS_ELEMENT: read-only:opacity-70 needs an editor, <checkbox> or <switch>, which take readOnly; <view> is never read-only$/,
    ]) assert.ok(lines.some(line => pattern.test(line)), `${pattern} in\n${error.message}`);
    await assert.rejects(readFile(join(root, 'dist/page.js')), { code: 'ENOENT' });
  });
});

test('a box that scales or rotates may not hold an editor, scroll, slider or web view; entering or leaving it only warns', async () => {
  await project({ 'page.tsx': `export function render(view) {
  return <view className="hover:scale-105">
    <view className="translate-x-2">{view.data.on && <input aria-label="Name"/>}</view>
    <view className="animate-spin"><slider aria-label="Volume" bind={view.data.v}/></view>
    <slider aria-label="Level" className="rotate-90 thumb:scale-110" bind={view.data.v}/>
    <view className="scale-100 rotate-0 translate-y-1"><input aria-label="Plain"/></view>
    <view className="scale-95"><text>No editor</text></view>
  </view>;
}` }, async (root, build) => {
    const message = (await build().catch(error => error)).message;
    for (const pattern of [
      /page.tsx:2:\d+: VIEW_TRANSFORM: hover:scale-105 scales a box holding an <input> \(line 3\); editors, scrolls and sliders cannot rotate or scale/,
      /page.tsx:4:\d+: VIEW_TRANSFORM: animate-spin rotates a box holding a <slider> \(line 4\)/,
      /page.tsx:5:\d+: VIEW_TRANSFORM: rotate-90 rotates a <slider>;/,
    ]) assert.match(message, pattern);
    assert.match(message, /3 authoring problems/);
  });
  await project({ 'page.tsx': `export function render(view) {
  return <view>
    <view className="starting:scale-95 translate-x-2"><input aria-label="Name"/></view>
    <view className="exit:rotate-12"><scroll><text>A</text></scroll></view>
  </view>;
}` }, async (root, build) => {
    const transform = (await build()).warnings.filter(line => line.includes('VIEW_TRANSFORM'));
    assert.equal(transform.length, 2, transform.join('\n'));
    assert.match(transform[0], /page.tsx:3:\d+: VIEW_TRANSFORM: starting:scale-95 scales a box holding an <input> \(line 3\) as it enters; only its translation moves/);
    assert.match(transform[1], /page.tsx:4:\d+: VIEW_TRANSFORM: exit:rotate-12 rotates a box holding a <scroll> \(line 4\) as it leaves/);
  });
  await project({ 'page.tsx': `export function render() {
  return <view>
    <view className="hover:scale-105"><webview aria-label="Doc" src="https://example.com"/></view>
    <view className="starting:scale-95 translate-y-2"><webview aria-label="Map" src="https://example.com"/></view>
  </view>;
}` }, async (root, build) => {
    const message = (await build().catch(error => error)).message;
    assert.match(message, /page.tsx:3:\d+: VIEW_TRANSFORM: hover:scale-105 scales a box holding a <webview> \(line 3\); a web view cannot rotate or scale/);
    assert.match(message, /1 authoring problem/);
  });
  await project({ 'page.tsx': `export function render() {
  return <view className="starting:scale-95 exit:opacity-0"><webview aria-label="Map" src="https://example.com"/></view>;
}` }, async (root, build) => {
    const transform = (await build()).warnings.filter(line => line.includes('VIEW_TRANSFORM'));
    assert.equal(transform.length, 1, transform.join('\n'));
    assert.match(transform[0], /starting:scale-95 scales a box holding a <webview> \(line 2\) as it enters; the web page shows as a still picture while it does/);
  });
});

test('a part names the controls that draw it', async () => {
  await project({ 'page.tsx': `export function render() {
  return <view className="thumb:size-4">
    <slider aria-label="Volume" className="checked:thumb:bg-accent track:w-8"/>
    <switch aria-label="Wi-Fi" className="range:bg-accent checked:track:bg-success track:w-11"/>
  </view>;
}` }, async (root, build) => {
    const message = (await build().catch(error => error)).message;
    for (const pattern of [
      /page.tsx:2:\d+: VIEW_CLASS_ELEMENT: thumb:size-4 styles a <slider> or <switch>'s thumb, not <view>/,
      /page.tsx:3:\d+: VIEW_CLASS_ELEMENT: checked:thumb:bg-accent: a <slider> is never checked/,
      /page.tsx:3:\d+: VIEW_CLASS_ELEMENT: track:w-8: a <slider> track spans the slider/,
      /page.tsx:4:\d+: VIEW_CLASS_ELEMENT: range:bg-accent styles a <slider>'s range, not <switch>/,
    ]) assert.match(message, pattern);
    assert.doesNotMatch(message, /checked:track:bg-success|track:w-11/);
  });
});

test('flex-only utilities on a grid name the grid equivalent', async () => {
  await project({ 'page.tsx': 'export function render(){return <view className="grid flex-wrap flex-col items-center content-between justify-items-center"/>}' }, async (root, build) => {
    const message = (await build().catch(error => error)).message;
    assert.match(message, /flex-wrap does not apply to <view className="grid">; grid items wrap into rows by themselves/);
    assert.match(message, /flex-col does not apply to <view className="grid">; use grid-flow-col/);
    assert.doesNotMatch(message, /items-center|content-between|justify-items-center/);
  });
});

test('motion classes are ordinary utilities', async () => {
  const page = 'export function render(){return <button className="active:scale-95 transition-transform duration-150 motion-safe:animate-pulse" onClick={() => {}}>Go</button>}';
  await project({ 'page.tsx': page }, async (root, build) => {
    await build();
    const module = await readFile(join(root, 'dist/page.js'), 'utf8');
    assert.match(module, /transition-transform/);
    assert.match(module, /"whenReduced":"keep"/);
  });
});

test('unknown utilities name the nearest form the native renderer supports', async () => {
  await project({ 'page.tsx': 'export function render(){return <view className="itmes-center md:roundd-lg tabluar-nums zzqqxx"/>}' }, async (root, build) => {
    const message = (await build().catch(error => error)).message;
    assert.match(message, /VIEW_CLASS_UNKNOWN: itmes-center is not a Tailwind utility; nearest supported: items-center/);
    assert.match(message, /VIEW_CLASS_UNKNOWN: md:roundd-lg is not a Tailwind utility; nearest supported: md:rounded-lg/);
    assert.match(message, /VIEW_CLASS_UNKNOWN: tabluar-nums is not a Tailwind utility; nearest supported: tabular-nums/);
    assert.match(message, /VIEW_CLASS_UNKNOWN: zzqqxx is not a Tailwind utility$/m);
  });
});

test('class usage follows lexical constants, hidden branches and imported maps to their defining module', async () => {
  await project({ 'styles.ts': 'export const bad = "nope-utility"; export const variants = {good:"text-sm", bad};' }, async (root, build) => {
    for (const expression of ['"nope-utility"', 'view.data.active ? "text-sm" : "nope-utility"', 'view.data.active && "nope-utility"', 'local', '(local as string)']) {
      await writeFile(join(root, 'page.tsx'), `const local = 'nope-utility'; export function render(view){return <view className={${expression}}/>}`);
      await assert.rejects(build(), /page.tsx:1:\d+: VIEW_CLASS_UNKNOWN: nope-utility/);
    }
    for (const expression of ['bad', 'variants[view.data.mode]']) {
      await writeFile(join(root, 'page.tsx'), `import {bad, variants} from './styles'; export function render(view){return <text className={${expression}}>Hello</text>}`);
      await assert.rejects(build(), /styles.ts:1:\d+: VIEW_CLASS_UNKNOWN: nope-utility/);
    }
    await writeFile(join(root, 'page.tsx'), 'export function render(){return <text {...{className:"nope-utility"}} className="text-sm">Hello</text>}');
    await build();
    await writeFile(join(root, 'page.tsx'), "const style = 'nope-utility';\nexport function render(){const style = 'text-sm'; return <text className={style}>nope-utility</text>}");
    await build();
  });
});

test('class usage follows cx arguments, class maps and template pieces', async () => {
  await project({ 'styles.ts': 'export const recipe = { base: "text-sm", size: { sm: "p-1", md: "nope-utility" } };' }, async (root, build) => {
    const page = (expression, prelude = '') =>
      writeFile(join(root, 'page.tsx'), `import { cx, cx as join } from '@lingxia/view'; import { recipe } from './styles'; ${prelude}export function render(view){return <text className={${expression}}>Hello</text>}`);
    for (const expression of ['cx("text-sm", "nope-utility")', 'cx(view.data.on && "nope-utility")', 'cx(["p-1", ["nope-utility"]])',
      'cx({ "p-1": true, "nope-utility": view.data.on })', 'join("nope-utility")', 'local', '`p-1 ${view.data.extra} nope-utility`']) {
      await page(expression, 'const local = cx("p-1", "nope-utility"); ');
      await assert.rejects(build(), /page.tsx:1:\d+: VIEW_CLASS_UNKNOWN: nope-utility/, expression);
    }
    await page('cx(recipe.base, recipe.size[view.data.size])');
    await assert.rejects(build(), /styles.ts:1:\d+: VIEW_CLASS_UNKNOWN: nope-utility/);
    // A class name an interpolation joins is unknowable, so it is not checked.
    for (const expression of ['`p-${view.data.n}`', '`nope-${view.data.n} text-sm`', '`${view.data.a}nope-utility`'])
      await page(expression), await build();
    // A local helper named cx is not traced.
    await writeFile(join(root, 'page.tsx'), 'const cx = (...a) => a.join(" "); export function render(){return <text className={cx("nope-utility")}>Hello</text>}');
    await build();
    await writeFile(join(root, 'page.tsx'), `import { cx } from '@lingxia/view';
      export function render(view){return <text className={cx('text-sm', { 'p-4': view.data.on }, view.data.off && 'p-1')}>Hello</text>}`);
    await build();
    await load(root);
    const props = on => tree(describePage({ data: { on, off: false }, env: {} })).props;
    assert.equal(points(props(true).paddingTop), 16);
    assert.equal(props(false).paddingTop, undefined);
  });
});

test('only a dev build stamps JSX sites with their source positions; a release error still names the element', async () => {
  await project({ 'page.tsx': 'function Total() {\n  return <view><text>{({}).price.toFixed(2)}</text></view>;\n}\nexport function render() {\n  return <view><Total/></view>;\n}' }, async root => {
    for (const dev of [false, true]) {
      await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev });
      assert.equal(/__loc: "page\.tsx/.test(await readFile(join(root, 'dist/page.js'), 'utf8')), dev);
      await load(root);
      const error = (() => { try { describePage(); } catch (error) { return error; } })();
      assert.match(error.message, dev ? /\n {2}at Total \(page\.tsx:5:\d+\)/ : /\n {2}at Total(\n|$)/);
    }
  });
});

async function authorColumn(body, lineNumber) {
  let column;
  await project({ 'page.tsx': `${body}\nexport function render() {\n  return <view><Total/></view>;\n}` }, async root => {
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    await load(root);
    const error = (() => { try { describePage(); } catch (error) { return error; } })();
    column = Number(new RegExp(`\\n {2}at page\\.tsx:${lineNumber}:(\\d+)`).exec(error.message)?.[1]);
  });
  return column;
}

test('dev builds name the author column of a runtime error on a JSX line', async () => {
  const line = '  return <view><text>{first.price.toFixed(2)}</text></view>;';
  const column = await authorColumn(`function Total() {\n  const first = {};\n${line}\n}`, 3);
  assert.ok(column > line.indexOf('first') && column <= line.indexOf('(2)') + 1, `column ${column} of ${JSON.stringify(line)}`);
});

test('dev build columns hold after two JSX sites on one line and inside a multi-line element', async () => {
  const line = '  const a = <text>x</text>, b = <text>y</text>; return <view>{a}{b}{first.price.toFixed(2)}</view>;';
  const column = await authorColumn(`function Total() {\n  const first = {};\n${line}\n}`, 3);
  assert.ok(column > line.indexOf('first') && column <= line.indexOf('(2)') + 1, `column ${column} of ${JSON.stringify(line)}`);
  const inner = '      {first.price.toFixed(2)}';
  const multi = await authorColumn(`function Total() {\n  const first = {};\n  return <view\n    style={{ width: 1 }}>\n    <text>\n${inner}\n    </text>\n  </view>;\n}`, 6);
  assert.ok(multi > inner.indexOf('first') && multi <= inner.indexOf('(2)') + 1, `column ${multi} of ${JSON.stringify(inner)}`);
});

test('runtime errors in compiled pages name the JSX site and component chain', async () => {
  await project({ 'page.tsx': `function Card({ children }) {
  return <view>{children}</view>;
}
export function render() {
  return <Card><text onClick={() => {}}>x</text></Card>;
}` }, async root => {
    // A spread the checker cannot see past reaches the runtime, which reports the JSX chain.
    await writeFile(join(root, 'page.tsx'), `function Card({ children }) {
  return <view>{children}</view>;
}
const extra = JSON.parse('{"onClick":1}');
export function render() {
  return <Card><text {...extra}>x</text></Card>;
}`);
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    await load(root);
    assert.throws(() => describePage(), /VIEW_PROP: onClick is not a property of <text>\n  at <text> \(page.tsx:6:16\)\n  at <view> \(page.tsx:2:10\)\n  at Card \(page.tsx:6:10\)/);
  });
});

test('wrapper components forward children; a page config naming a renderer is refused', async () => {
  await project({ 'page.tsx': `
      function Card(props){return <view {...props}/>}
      export function render(){return <Card><text children="Replaced">Visible{true}{false}{null}{''}</text></Card>}
    ` }, async (root, build) => {
    await build(); await load(root);
    const card = tree(describePage());
    assert.equal(card.children[0].text, 'Visible');
    await writeFile(join(root, 'components.tsx'), 'export function Card(props){return <view {...props}/>}');
    await writeFile(join(root, 'page.tsx'), "import * as components from './components';export function render(){return <components.Card className='flex flex-col'><text>Member</text></components.Card>}");
    await build(); await load(root);
    assert.equal(tree(describePage()).props.flexDirection, 'column');
    await assert.rejects(build('../outside.tsx'), /Invalid GPU page path/);
  });
});

test('compiled transparent and empty components follow the public children contract', async () => {
  await project({ 'page.tsx': `
      function Forward({children}: {children: JSX.Element}) { return children; }
      function Optional(): JSX.Element | null { return null; }
      export function render() { return <view><Forward><text>One</text></Forward><Optional/></view>; }
    ` }, async (root, build) => {
    await build(); await load(root);
    const column = tree(describePage());
    assert.deepEqual(column.children.map(child => child.text), ['One']);
  });
});

test('page builds reject invalid keyframes and inline animation before installing a module', async () => {
  await project({ 'page.tsx': 'export function render(){return <view style={{ animation: "spin 1s" }}><text>Pending</text></view>;}' }, async (root, build) => {
    await assert.rejects(build(), /VIEW_ANIMATION: inline animation is not supported; use animate-\* utilities/);
    await assert.rejects(readFile(join(root, 'dist/page.js')), { code: 'ENOENT' });
    await writeFile(join(root, 'tokens.css'), '@theme {--animate-enter:enter 1s;@keyframes enter{from{width:0px}to{width:10px}}}');
    await writeFile(join(root, 'page.tsx'), 'import "./tokens.css";export function render(){return <view className="animate-enter"/>;}');
    await assert.rejects(build(), /VIEW_ANIMATION|VIEW_CLASS_UNSUPPORTED/);
    await writeFile(join(root, 'tokens.css'), '@theme {--animate-enter:enter 1s;@keyframes enter{from{opacity:0}to{opacity:1}}}');
    await build();
  });
});

test('theme/index.css reaches every page without an import; a page keeps one stylesheet of its own but never the entry again', async () => {
  await project({ 'page.tsx': 'export function render(){return <view className="rounded-brand"/>;}' }, async (root, build) => {
    await mkdir(join(root, 'theme'));
    await writeFile(join(root, 'theme/index.css'), '@theme { --radius-brand: 3px; }');
    const { inputs } = await build();
    assert.ok(inputs['page.tsx'].includes('theme/index.css'), inputs['page.tsx'].join());
    await writeFile(join(root, 'page.tsx'), 'export {};\nimport "./theme/index.css";\nexport function render(){return <view className="rounded-brand"/>;}');
    await assert.rejects(build(), /page\.tsx:2: VIEW_CSS: the build applies theme\/index\.css to every page; remove this import/);
    // A page's own stylesheet still works beside the injected entry.
    await writeFile(join(root, 'other.css'), '@theme { --radius-other: 2px; }');
    await writeFile(join(root, 'page.tsx'), 'import "./other.css";\nexport function render(){return <view className="rounded-brand rounded-other"/>;}');
    assert.ok((await build()).inputs['page.tsx'].includes('other.css'));
    await writeFile(join(root, 'second.css'), '@theme { --radius-second: 1px; }');
    await writeFile(join(root, 'page.tsx'), 'import "./other.css";\nimport "./second.css";\nexport function render(){return <view/>;}');
    await assert.rejects(build(), /VIEW_CSS: import one shared @theme stylesheet per page/);
    // An own stylesheet that pulls the entry in again duplicates it.
    await writeFile(join(root, 'other.css'), '@import "./theme/index.css";\n@theme { --radius-other: 2px; }');
    await writeFile(join(root, 'page.tsx'), 'import "./other.css";\nexport function render(){return <view/>;}');
    await assert.rejects(build(), /other\.css: VIEW_CSS: the build applies theme\/index\.css to every page; remove its @import here/);
  });
});

test('compiler emits an executable UI script and carries the action catalog; the page config stays the CLI\'s', async () => {
  await project({
    'page.tsx': `export const config = { navigationBar: 'none', title: 'hidden' };
    export function render() { return <view>
      <view className="grid *:col-start-1 *:row-start-1"><text>Back</text><text style={{position:"absolute",left:12,top:-4}}>Front</text></view>
      <view className="grid" style={{gridTemplateColumns:2}}><text style={{lineClamp:2}}>Hello, world!</text><text>Second card</text></view>
      <input type="search" aria-label="Search" placeholder="Find a moment"/><slider aria-label="Volume" value={40}/>
    </view>; }`,
  }, async root => {
    const catalog = { __names: ['increment'], __modes: { increment: 'call' } };
    await build(root, ['page.tsx'], join(root, 'dist'), { 'page.tsx': catalog });
    const module = await load(root);
    assert.match(module, /^\/\/ LingXia View module/);
    assert.deepEqual(globalThis.__lingxiaActionCatalog, catalog);
    const records = decode(describePage({ data: {}, actions: {}, env: {} }));
    const named = text => records.find(record => record.text === text);
    assert.equal(named('Hello, world!').props.textLines, 2);
    assert.deepEqual([named('Front').props.insetLeft, named('Front').props.insetTop], [12, -4]);
    assert.equal(records.find(record => record.props.display === 'grid' && record.props.gridTemplateColumns).props.gridTemplateColumns, 'repeat(2, minmax(0, 1fr))');
    assert.equal(records.find(record => record.props.keyboard === 'search').props.placeholder, 'Find a moment');
    assert.equal(records.find(record => record.tag === 'slider').props.sliderValue, 40);
    await assert.rejects(readFile(join(root, 'dist/page.json')), { code: 'ENOENT' });
    // Config values are not class candidates: the title 'hidden' would otherwise compile as a utility.
    assert.doesNotMatch(module, /"name":"hidden"/);
    await assert.rejects(build(root, ['page.tsx'], join(root, 'dist'), { 'page.tsx': { __names: ['watch'], __modes: { watch: 'channel' } } }), /action metadata/);
  });
});

test('bundled TSX classes lower roles, conditional strings and explicit style overrides', async () => {
  await project({
    'theme.css': '@theme { --text-sm: 0.875rem; }',
    'page.tsx': `
      import './theme.css';
      function Label({ className, children }) { return <text className={className} style={{ fontSize: 17 }}>{children}</text>; }
      export function render(view) { return <Label className={view.data.active ? 'text-sm text-accent' : 'text-sm text-muted/60'}>Hello</Label>; }
    `,
  }, async (root, build) => {
    await build();
    const source = await load(root);
    const label = (active, theme) => tree(describePage({ data: { active }, env: { theme } })).props;
    const light = label(true, 'light');
    assert.deepEqual(points([light.color, light.fontSize, light.lineHeight]), ['accent', 17, 18], 'the pack\'s leading is a fixed height');
    assert.equal(label(true, 'dark').color, 'accent', 'roles follow appearance natively');
    assert.equal(label(false, 'dark').color, 'text-muted/60');
    assert.doesNotMatch(source, /function compileUtilities|function declarations\(/);
    await writeFile(join(root, 'page.tsx'), 'export function render() { return <text className="backdrop-invert">Hello</text>; }');
    await assert.rejects(build(), /page.tsx:1:\d+: VIEW_CLASS_UNSUPPORTED: backdrop-invert/);
  });
});

test('@font-face declares bundled faces the page names by family, with a generic fallback', async () => {
  await project({
    'brand.ttf': 'face bytes',
    'theme.css': '@font-face { font-family: "Brand Serif"; src: url("./brand.ttf") format("truetype"); font-weight: 400; }\n@theme { --font-brand: "Brand Serif", serif; }',
    'page.tsx': `
      import './theme.css';
      export function render() { return <view><text className="font-brand">A</text><text style={{ fontFamily: 'Brand Serif, monospace' }}>B</text><text className="font-serif">C</text></view>; }
    `,
  }, async (root, build) => {
    await build();
    const source = await load(root);
    assert.match(source, /configureFonts\(\[\{"family":"Brand Serif","src":"brand.ttf","weight":"400"\}\]\)/);
    assert.deepEqual(JSON.parse(globalThis.__lingxiaFonts()), [{ family: 'Brand Serif', src: 'brand.ttf', weight: '400' }]);
    assert.deepEqual(tree(describePage()).children.map(child => child.props.fontFamily), ['Brand Serif,serif', 'Brand Serif,mono', 'serif']);
    await writeFile(join(root, 'theme.css'), '@font-face { font-family: Brand; src: url("./gone.ttf"); }');
    await assert.rejects(build(), /theme\.css:1: VIEW_FONT: gone\.ttf is declared by @font-face but missing/);
    await writeFile(join(root, 'theme.css'), '@font-face { font-family: Brand; src: url("../outside.ttf"); }');
    await assert.rejects(build(), /VIEW_FONT: \.\.\/outside\.ttf is outside the lxapp/);
    await writeFile(join(root, 'theme.css'), '@font-face { font-family: Brand; src: url("./brand.woff2"); }');
    await assert.rejects(build(), /VIEW_FONT: @font-face src is one url\(…\) of a bundled \.ttf, \.otf or \.ttc file/);
  });
});

test('a theme that redefines --font-sans re-fonts the whole page from its root', async () => {
  await project({
    'brand.ttf': 'face bytes',
    'theme.css': '@font-face { font-family: Brand; src: url("./brand.ttf"); }\n@theme { --font-sans: Brand, sans-serif; }',
    'page.tsx': `
      import './theme.css';
      export function render() { return <view><text>A</text><button>B</button></view>; }
    `,
  }, async (root, build) => {
    await build();
    assert.match(await load(root), /configureFonts\(\[\{"family":"Brand","src":"brand.ttf"\}\], "Brand, sans-serif"\)/);
    const page = tree(describePage());
    assert.equal(page.props.fontFamily, 'Brand,sans');
    assert.deepEqual(page.children.map(child => child.props.fontFamily), [undefined, undefined], 'children inherit natively');
    await writeFile(join(root, 'page.tsx'), `import './theme.css';\nexport function render() { return <view className="font-mono"><text>A</text></view>; }`);
    await build();
    await load(root);
    assert.equal(tree(describePage()).props.fontFamily, 'mono', "the root's own class wins");
    await writeFile(join(root, 'theme.css'), '@theme { --font-display: serif; }');
    await writeFile(join(root, 'page.tsx'), `import './theme.css';\nexport function render() { return <view><text>A</text></view>; }`);
    await build();
    assert.doesNotMatch(await load(root), /configureFonts\(\[/);
    assert.equal(tree(describePage()).props.fontFamily, undefined, 'the default stack leaves the engine default');
    await writeFile(join(root, 'theme.css'), '@theme { --font-sans: Missing, sans-serif; }');
    await assert.rejects(build(), /VIEW_FONT: --font-sans: unsupported font-family: Missing is not declared with @font-face/);
  });
});

// The exact color diagnostics the docs reference quotes.
test('a palette class and a hex style are colors; dark: on a role and a malformed color fail', async () => {
  await project({ 'page.tsx': '' }, async (root, build) => {
    const fails = async (page, message) => {
      await writeFile(join(root, 'page.tsx'), page);
      await assert.rejects(build(), error => { assert.match(error.message, /page\.tsx:1:\d+: VIEW_COLOR/); assert.ok(error.message.includes(message), error.message); return true; });
    };
    await fails('export function render() { return <view className="bg-surface dark:bg-surface-raised" />; }',
      'VIEW_COLOR: dark:bg-surface-raised: roles follow appearance; drop dark:');
    for (const name of ['bg-shell', 'hover:bg-shell/40', 'border-shell'])
      await fails(`export function render() { return <button className="${name}">A</button>; }`,
        `VIEW_COLOR: ${name}: shell belongs to the host's theme; leave the page's background out, and use 'surface' for what lies on it`);
    await fails(`export function render() { return <view style={{ backgroundColor: '#12345' }} />; }`,
      'VIEW_COLOR: backgroundColor: ');
    await fails(`export function render() { return <view style={{ backgroundColor: 'rgb(from red r g b)' }} />; }`,
      'is valid CSS but not supported');
    await writeFile(join(root, 'page.tsx'), `export function render() { return <view className="text-gray-500 bg-transparent dark:p-2 border-line-strong shadow-md" style={{ backgroundColor: '#fff' }} />; }`);
    await build();
    await load(root);
    const view = tree(describePage());
    assert.equal(view.props.color, '#6a7282');
    assert.equal(view.props.background, '#ffffff', 'short hex is widened before it reaches the wire');
  });
});

test("an app's own colors are classes and style values; other names fail listing them", async () => {
  const colors = { surface: '#ffffff', 'app.brand-band': '#1d4ed8', 'app.on-brand-band': '#ffffff', 'app.trend-up': '#0f7b3f' };
  const page = `export function render() { return <view className="bg-brand-band border-trend-up"><text className="text-on-brand-band">A</text><text style={{ color: 'app.trend-up/40' }}>B</text></view>; }`;
  await project({ 'page.tsx': page }, async root => {
    const build = () => buildPages(root, ['page.tsx'], join(root, 'dist'), {}, { messages: null, inputsRecord: join(root, 'inputs.json'), chunks: false, looks: { light: colors, dark: colors } });
    await build();
    await load(root);
    const view = tree(describePage());
    assert.equal(view.props.background, 'app.brand-band');
    assert.equal(view.props.borderColor, 'app.trend-up');
    assert.deepEqual(view.children.map(child => child.props.color), ['app.on-brand-band', 'app.trend-up/40']);
    await writeFile(join(root, 'page.tsx'), `export function render() { return <text style={{ color: 'app.trend-down' }}>Hi</text>; }`);
    await assert.rejects(build(), error => {
      assert.ok(error.message.includes(`VIEW_COLOR: color: app.trend-down is not in this app's theme; this app's colors: app.brand-band, app.on-brand-band, app.trend-up`), error.message);
      return true;
    });
  });
});

test('text on a gradient over an app color names its pair and reads against every stop in each look', async () => {
  const page = className => `export function render() { return <view className="${className}"><text>A</text></view>; }`;
  const looks = {
    light: { 'app.brand-band': '#1d4ed8', 'app.on-brand-band': '#ffffff', accent: '#2a55e0', 'accent-soft': '#fff6a0', text: '#172033' },
    dark: { 'app.brand-band': '#1e40af', 'app.on-brand-band': '#e6e9f0', accent: '#1e3a8a', 'accent-soft': '#1e3a8a', text: '#e6e9f0' },
  };
  await project({ 'page.tsx': page('bg-linear-to-r from-brand-band to-accent text-on-brand-band') }, async root => {
    const build = options => buildPages(root, ['page.tsx'], join(root, 'dist'), {}, { messages: null, inputsRecord: join(root, 'inputs.json'), looks, ...options });
    await build();
    const fails = async (className, message) => {
      await writeFile(join(root, 'page.tsx'), page(className));
      await assert.rejects(build(), error => { assert.ok(error.message.includes(message), error.message); return true; });
    };
    await fails('bg-linear-to-r from-brand-band to-accent-soft text-on-brand-band',
      'VIEW_COLOR: text-on-brand-band is 1.11:1 on to-accent-soft in light; text on a gradient needs 4.5:1 against every stop');
    await fails('bg-linear-to-r from-brand-band to-accent text-on-brand-band hover:to-accent-soft',
      'VIEW_COLOR: text-on-brand-band is 1.11:1 on hover:to-accent-soft in light; text on a gradient needs 4.5:1 against every stop');
    await fails('sm:bg-linear-to-r sm:from-brand-band sm:to-accent-soft sm:text-on-brand-band',
      'VIEW_COLOR: sm:text-on-brand-band is 1.11:1 on sm:to-accent-soft in light; text on a gradient needs 4.5:1 against every stop');
    await fails('bg-linear-to-r from-brand-band/80 to-accent text-on-brand-band',
      'VIEW_COLOR: text-on-brand-band on a gradient with translucent stop from-brand-band/80 cannot be checked; use opaque stops under text');
    await fails('bg-linear-to-r from-brand-band/80 to-accent text-text',
      "VIEW_COLOR: text-text on a gradient over an app color cannot be checked; name the stop's pair, such as text-on-brand-band");
    await fails('bg-linear-to-r from-brand-band to-accent text-text',
      "VIEW_COLOR: text-text on a gradient over an app color cannot be checked; name the stop's pair, such as text-on-brand-band");
    await writeFile(join(root, 'page.tsx'), 'export function render() { return <text className="bg-clip-text text-transparent bg-linear-to-r from-brand-band to-accent">A</text>; }');
    await build();
  });
});

test('a fixed color builds in every slot, and dark: may change it', async () => {
  await project({ 'page.tsx': `export function render() { return <view className="bg-[#ff0000] dark:bg-white" style={{ borderColor: 'oklch(0.6 0.2 250)' }} />; }` }, async root => {
    await build(root, ['page.tsx'], join(root, 'dist'));
    await load(root);
    assert.equal(tree(describePage()).props.background, '#ff0000');
    assert.equal(tree(describePage()).props.borderColor, '#0081f1');
  });
});

test('a color or font literal the build sees fails at the literal, naming the fix', () => {
  for (const [source, pattern] of [
    [`<view style={{ color: 'reed' }}/>`, /VIEW_COLOR: color: 'reed' is not a color; did you mean 'red'\?/],
    [`<view style={{ backgroundColor: on ? 'surface' : '#ggg' }}/>`, /VIEW_COLOR: backgroundColor: #ggg is not a hex color/],
    [`<view style={{ backgroundColor: 'shell' }}/>`, /VIEW_COLOR: backgroundColor: shell belongs to the host's theme/],
    [`<view style={{ color: 'rgb(from red r g b)' }}/>`, /VIEW_COLOR: color: relative color syntax .* is valid CSS but not supported/],
    [`<vector paths={[{ d: 'M0 0', fill: '#12' }]}/>`, /VIEW_COLOR: a vector fill: #12 is not a hex color/],
    [`<text style={{ font: 'bold serif' }}>x</text>`, /VIEW_FONT: font: /],
    [`<text style={{ fontWeight: 'heavy' }}>x</text>`, /VIEW_FONT: fontWeight: /],
  ]) flags(`export function render(){ return ${source}; }`, pattern);
  for (const source of [
    `<view style={{ color: on ? '#f00' : 'text-muted', backgroundColor: 'color-mix(in oklab, accent 40%, surface)' }}/>`,
    `<vector paths={[{ d: 'M0 0', fill: '#f00', stroke: 'none' }]}/>`,
    `<text style={{ font: '600 15px/1.4 sans-serif', fontStretch: 'condensed' }}>x</text>`,
  ]) assert.deepEqual(audit(`export function render(){ return ${source}; }`, 'page.tsx'), [], source);
});

test('controls a screen reader announces need a name, and the message names the fix', () => {
  for (const [source, pattern] of [
    ['<input placeholder="Date"/>', /VIEW_A11Y: <input> needs an accessible name; add aria-label="…" \(a placeholder is a hint, not a name\)/],
    ['<slider value={1}/>', /VIEW_A11Y: <slider> needs an accessible name/],
    ['<canvas canvas={c}/>', /VIEW_A11Y: <canvas> needs an accessible name/],
    ['<button onClick={f}><image src="x.png" alt=""/></button>', /VIEW_A11Y: <button> has no text to name it/],
    ['<checkbox value={v}/>', /VIEW_A11Y: <checkbox> has no text to name it/],
    ['<image src="x.png"/>', /VIEW_A11Y: <image> needs alt/],
  ]) flags(`export function render(){ return ${source}; }`, pattern);
  for (const source of [
    '<input aria-label="Date" placeholder="Pick a date"/>',
    '<button onClick={f}>Save</button>',
    '<button onClick={f}>{label}</button>',
    '<button onClick={f} aria-label="Close"><image src="x.png" alt=""/></button>',
    '<button onClick={f}><view className="flex-row"><text>Pay</text></view></button>',
    '<input {...props}/>',
    '<image src="x.png" alt=""/>',
  ]) clean(`export function render(){ return ${source}; }`);
});

test('build problems read top-down: the page first in line order, imports after, one line per repeated message', async () => {
  await project({
    'page.tsx': `import { Card } from './card';
export function render() {
  return <view className="itmes-center">
    <text className="cursor-wait">A</text>
    <Card/>
    <text className="cursor-wait">B</text>
    <button bogus={1}>Go</button>
  </view>;
}`,
    'card.tsx': 'export function Card() { return <view className="skew-x-3"><image src="a.png"/></view>; }',
  }, async (root, build) => {
    const lines = (await build().catch(error => error)).message.split('\n');
    assert.match(lines[0], /page.tsx: 5 authoring problems/);
    assert.deepEqual(lines.slice(1).map(line => line.match(/^([\w.]+):([\d:, ]+): (VIEW_\w+)/).slice(1, 4)), [
      ['page.tsx', '3:26', 'VIEW_CLASS_UNKNOWN'],
      ['page.tsx', '4:21, 6:21', 'VIEW_CLASS_UNSUPPORTED'],
      ['page.tsx', '7:13', 'VIEW_PROP'],
      ['card.tsx', '1:49', 'VIEW_CLASS_UNSUPPORTED'],
      ['card.tsx', '1:60', 'VIEW_A11Y'],
    ]);
  });
});

test('dev builds name the author line of a runtime error', async () => {
  await project({ 'page.tsx': `function Total({ items }) {
  const first = items[0];
  return <text>{first.price.toFixed(2)}</text>;
}
export function render() {
  return <view>
    <button onClick={() => {}}>Clear</button>
    <Total items={[{}]}/>
  </view>;
}` }, async root => {
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    const source = await load(root);
    const inputs = JSON.parse(await readFile(join(root, '.lingxia/gpu-inputs.json'), 'utf8'));
    // Besides the page, only this workspace View's own sources and the linked Logic modules it imports.
    assert.deepEqual(inputs['page.tsx'].filter(path => !/\/lingxia-(view\/src|logic\/dist)\//.test(path)), ['page.tsx']);
    assert.match(source, /\n__lxView\.configureSourceMap\(\{/);
    const error = (() => { try { describePage(); } catch (error) { return error; } })();
    assert.match(error.message, /\n  at page.tsx:3:\d+\n  at Total \(page.tsx:8:5\)/);
    await build(root, ['page.tsx'], join(root, 'dist'));
    assert.doesNotMatch(await readFile(join(root, 'dist/page.js'), 'utf8'), /\n__lxView\.configureSourceMap\(\{/);
    // A page deleted since its last dev build leaves the record, so no later edit plans it.
    await writeFile(join(root, 'gone.tsx'), 'export function render() { return <view />; }');
    await build(root, ['gone.tsx'], join(root, 'dist'), {}, { dev: true });
    await rm(join(root, 'gone.tsx'));
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    assert.deepEqual(Object.keys(JSON.parse(await readFile(join(root, '.lingxia/gpu-inputs.json'), 'utf8'))), ['page.tsx']);
    // The record is a cache: a torn one (two writers raced) is rebuilt, never fails the build.
    await writeFile(join(root, '.lingxia/gpu-inputs.json'), '{"page.tsx": ["page.tsx"]}\n]}\n');
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    assert.deepEqual(Object.keys(JSON.parse(await readFile(join(root, '.lingxia/gpu-inputs.json'), 'utf8'))), ['page.tsx']);
    // Builds racing on one project leave a whole record and whole modules.
    await Promise.all(Array.from({ length: 6 }, () => build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true })));
    assert.deepEqual(Object.keys(JSON.parse(await readFile(join(root, '.lingxia/gpu-inputs.json'), 'utf8'))), ['page.tsx']);
    assert.deepEqual((await readdir(join(root, '.lingxia'))).filter(name => name.endsWith('.tmp')), []);
  });
});

test('a build reads the messages and records its inputs where it is told', async () => {
  await project({ 'page.tsx': `import { t } from '@lingxia/view';
export function render() { return <text>{t('hello')}</text>; }` }, async root => {
    const session = join(root, '.lingxia/dev/sessions/a');
    await mkdir(join(session, 'i18n'), { recursive: true });
    await writeFile(join(session, 'i18n/index.js'), "export const source = 'en-US'; export const languages = { 'en-US': { hello: () => 'Hello from the session' } };\n");
    const inputsRecord = join(session, 'gpu-inputs.json');
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true, messages: join(session, 'i18n/index.js'), inputsRecord });
    assert.deepEqual(Object.keys(JSON.parse(await readFile(inputsRecord, 'utf8'))), ['page.tsx']);
    assert.equal(existsSync(join(root, '.lingxia/gpu-inputs.json')), false, 'the project-wide record is untouched');
    assert.match(await readFile(join(root, 'dist/page.js'), 'utf8'), /Hello from the session/);
  });
});

test('a build names its messages and inputs record; a missing one is refused', async () => {
  await project({ 'page.tsx': 'export function render() { return <text>Hi</text>; }' }, async root => {
    const out = join(root, 'dist'), inputsRecord = join(root, 'record.json');
    await assert.rejects(buildPages(root, ['page.tsx'], out, {}, { inputsRecord }), /`messages` is required/);
    await assert.rejects(buildPages(root, ['page.tsx'], out, {}, { messages: null }), /`inputsRecord` is required/);
    await assert.rejects(buildPages(root, ['page.tsx'], out, {}, { messages: 'gone/index.js', inputsRecord }), /no compiled messages/);
    await buildPages(root, ['page.tsx'], out, {}, { messages: null, inputsRecord });
    assert.ok(existsSync(join(out, 'page.js')));
  });
});

test('VIEW_PERF warnings name literal row sets, per-row layers and oversized bundled images without stopping the build', async () => {
  const png = (width, height) => { const bytes = Buffer.alloc(33); bytes.writeUInt32BE(0x89504e47, 0); bytes.writeUInt32BE(width, 16); bytes.writeUInt32BE(height, 20); return bytes; };
  await project({
    'page.tsx': `import { List } from '@lingxia/view';
const tags = Array.from({ length: 60 }, (_, i) => 'tag' + i);
const chips = ['a', 'b', 'c', 'd', 'e'];
function Row({ label }) {
  return <view className="flex-row backdrop-blur-md hover:opacity-50"><text>{label}</text></view>;
}
export function render() {
  return <view>
    {tags.map(tag => <text key={tag}>{tag}</text>)}
    {Array.from({ length: 80 }, (_, i) => <text key={String(i)}>{i}</text>)}
    {chips.map(chip => <text key={chip} className="opacity-50">{chip}</text>)}{['a', 'b'].map(key => <text key={key} className="opacity-50">{key}</text>)}
    <List items={tags} getKey={tag => tag} renderItem={tag => <Row label={tag} />} />
    <image src="huge.png" alt="" className="w-10 h-10" />
    <image src="small.png" alt="" className="w-10 h-10" />
    <image src="heavy.png" alt="" className="w-10 h-10" />
  </view>;
}`,
    'huge.png': png(4000, 3000), 'small.png': png(512, 512), 'heavy.png': Buffer.alloc(9 * 1048576),
  }, async (root, build) => {
    const { warnings } = await build();
    await load(root);
    const codes = warnings.map(line => line.match(/^page.tsx:([\d:, ]+): VIEW_PERF: (.*)$/).slice(1, 3));
    assert.deepEqual(codes.map(([place]) => place), ['5:26', '9:6', '10:6', '11:51', '13:16', '15:16']);
    assert.match(codes[0][1], /backdrop-blur-md composites a layer for every row/);
    assert.match(codes[1][1], /^60 rows built at once; above 50 use <List>/);
    assert.match(codes[2][1], /^80 rows/);
    assert.match(codes[3][1], /opacity-50 composites/);
    assert.match(codes[4][1], /huge.png is 4000×3000/);
    assert.match(codes[5][1], /heavy.png is 9.0 MiB; images above 8.0 MiB fail to load/);
  });
});

test('setTimeout or setInterval in a render body warns; in a handler, a helper or module code it does not', async () => {
  await project({
    'page.tsx': `// A module timer, and one a helper starts: neither runs per render.
const started = setTimeout(() => {}, 10);
const poll = () => { setInterval(() => {}, 1000); };
function Clock() {
  setInterval(() => {}, 1000);
  const later = () => setTimeout(() => {}, 5);
  return <button onClick={() => setTimeout(later, 5)}><text>Go</text></button>;
}
function useBlink() { globalThis.setTimeout(() => {}, 5); return 0; }
export function render() {
  useBlink();
  return <Clock />;
}`,
  }, async (root, build) => {
    const { warnings } = await build();
    await load(root);
    const lines = warnings.filter(line => line.includes('render body'));
    assert.deepEqual(lines.map(line => line.split(': ')[0]), ['page.tsx:5:3', 'page.tsx:9:23']);
    assert.match(lines[0], /setInterval in Clock's render body starts another timer on every render; use useTimer\/useEvery/);
  });
});

const ROW_PARTS = `import { List, cx } from '@lingxia/view';
const r = { tone: { bar: 'bg-surface', overlay: 'opacity-50' }, fade: 'opacity-0', chip: 'backdrop-blur-sm' };
function Controls({ variant = 'overlay', on }) {
  const overlay = variant === 'overlay';
  const tone = overlay ? 'overlay' : 'bar';
  if (!overlay) {
    return <view className={r.tone[tone]}><text>bar</text></view>;
  }
  return <view className={cx(r.fade, { 'opacity-25': on })}><text>overlay</text></view>;
}
function Chip({ flat }) {
  return <view className={flat ? 'bg-surface' : r.chip} />;
}
function Player({ variant, wide }) {
  return <view>
    <Controls variant={variant} />
    <dialog open={wide} aria-label="Full"><Controls variant="overlay" /></dialog>
    <popover id="tip"><view className="opacity-75" /></popover>
  </view>;
}
const items = ['a', 'b'];
`;

async function rowLayers(rows) {
  let found;
  await project({ 'page.tsx': `${ROW_PARTS}export function render() {\n  return <view>\n${rows.map(row => `    <List items={items} getKey={i => i} renderItem={i => ${row}} />\n`).join('')}  </view>;\n}` }, async (root, build) => {
    const { warnings } = await build();
    found = warnings.map(line => /VIEW_PERF: (\S+) composites/.exec(line)?.[1]).filter(Boolean).sort();
  });
  return found;
}

test('VIEW_PERF row layers follow the branch a literal prop selects; dialog and popover content is not row content', async () => {
  // variant="bar" passes through Player to Controls: the overlay branch and the map's overlay key never render.
  assert.deepEqual(await rowLayers(['<Player variant="bar" />', '<Chip flat />']), []);
  // An absent prop without a spread is undefined; a default fills it. Fully transparent draws
  // nothing, so `opacity-0` is no layer.
  assert.deepEqual(await rowLayers(['<Controls />']), []);
  assert.deepEqual(await rowLayers(['<Controls on />']), ['opacity-25']);
  // A regular view stays in the row.
  assert.deepEqual(await rowLayers(['<view id="inline"><view className="opacity-80" /></view>']), ['opacity-80']);
});

test('VIEW_PERF row layers stay on for a prop the row computes and for a spread', async () => {
  assert.deepEqual(await rowLayers(['<Controls variant={i} on={i === "b"} />']), ['opacity-25', 'opacity-50']);
  assert.deepEqual(await rowLayers(['<Chip {...{ flat: i === "a" }} />']), ['backdrop-blur-sm']);
  assert.deepEqual(await rowLayers(['<Chip flat {...{ flat: i === "a" }} />']), ['backdrop-blur-sm']);
});

test('VIEW_PERF ignores transparent and state-variant row opacity and warns on partial opacity', async () => {
  assert.deepEqual(await rowLayers([
    '<view className="opacity-0" />',
    '<view className="sr-only" />',
    '<view className="hover:opacity-0 dark:opacity-0 motion-safe:opacity-0" />',
    '<view className="dark:sr-only motion-safe:sr-only" />',
    '<view className="opacity-0 hover:opacity-60" />',
    '<view style={{ opacity: 0 }} />',
    '<view style={{ opacity: 1 }} />',
  ]), []);
  assert.deepEqual(await rowLayers([
    '<view className="opacity-40" />',
    '<view className="opacity-[0.3]" />',
    '<view style={{ opacity: 0.4 }} />',
  ]), ['opacity', 'opacity-40', 'opacity-[0.3]']);
});

test('VIEW_STYLE_STATIC warns on a style object of fixed values only; computed and style-only values stay quiet', async () => {
  await project({
    'page.tsx': `import { useEnv } from '@lingxia/view';
export function render() {
  const env = useEnv();
  const wide = env.viewport.width > 600;
  return <view>
    <text style={{ fontSize: 18, color: 'text-muted' }}>fixed</text>
    <text style={{ fontSize: wide ? 22 : 18, color: 'accent' }}>computed</text>
    <popover style={{ positionArea: 'bottom' }} id="tip"><text>tip</text></popover>
    <view style={{ width: \`\${env.viewport.width / 2}px\` }} />
  </view>;
}`,
  }, async (root, build) => {
    const { warnings } = await build();
    await load(root);
    assert.deepEqual(warnings.map(line => line.replace(/: VIEW_STYLE_STATIC: .*/, '')), ['page.tsx:6:11']);
    assert.match(warnings[0], /write it as Tailwind classes in className and keep style for computed values/);
  });
});

test('VIEW_TEXT_LITERAL fails literal text in an lxapp of several languages; translate="no" exempts a subtree and never reaches the page', async () => {
  const page = `import { t } from '@lingxia/view';
export function render() {
  return <page title="Cart">
    <text>Save</text>
    <text>{t('cart.title')}</text>
    <text>{'Draft'}</text>
    <text>→ 42 · 3/5</text>
    <button aria-label={open ? 'Close' : '×'} onClick={() => {}}><text>{t('ok')}</text></button>
    <input placeholder="Search" aria-label={t('search')} />
    <view translate="no" aria-label="LingXia"><text>LingXia</text><image alt="Logo" src="a.png" /></view>
  </page>;
}
const open = true;`;
  await project({ 'page.tsx': page }, async (root, build) => {
    const options = languages => ({ messages: null, inputsRecord: join(root, '.lingxia', 'gpu-inputs.json'), languages });
    await assert.rejects(buildPages(root, ['page.tsx'], join(root, 'dist'), {}, options(['en', 'zh'])), error => {
      const found = [...error.message.matchAll(/page\.tsx:([\d:, ]+): VIEW_TEXT_LITERAL: (".*?") /g)].map(match => `${match[1]} ${match[2]}`);
      assert.deepEqual(found, ['3:22 "Cart"', '4:11 "Save"', '6:12 "Draft"', '8:32 "Close"', '9:24 "Search"']);
      assert.match(error.message, /lxapp\.json declares en, zh; use t\('…'\) with a catalogue key, or mark it translate="no"/);
      return true;
    });
    // A dev session warns instead, so a draft renders before it is translated.
    const dev = await buildPages(root, ['page.tsx'], join(root, 'dist'), {}, { ...options(['en', 'zh']), dev: true });
    assert.equal(dev.warnings.filter(line => line.includes('VIEW_TEXT_LITERAL')).length, 5);
    // One language: nothing to translate. The erased attribute keeps every column where it was.
    await build();
    const built = await readFile(join(root, 'dist/page.js'), 'utf8');
    assert.doesNotMatch(built, /translate["']?: ?["']no/);
    assert.match(built, /LingXia/);
  });
  flags('const a = <view translate="yes" />;', /VIEW_PROP: translate is written translate="no"/);
});

test('VIEW_CLASS_EDGE fails a border, divide or ring tinted from a non-line role at an opacity; disabled looks, on-media edges, a tone edge on its soft fill and a pressed inset-ring fill pass', async () => {
  await project({
    'page.tsx': `export function render() {
  return <view className="divide-y divide-text/10">
    <view className="border border-text/12" />
    <view className="border-b border-line" />
    <view className="border border-line-strong/60" />
    <view className="border-2 border-accent" />
    <view className="bg-text/8" />
    <button className="border border-line-strong disabled:border-text/12" disabled onClick={() => {}}><text>off</text></button>
    <view className={field.disabled} />
    <view className={field.offDisabled} />
    <view className={field.quiet} />
    <view className={tone.danger} />
    <view className="border border-on-media/20" />
    <view className="bg-info-soft border border-info/20" />
    <view className="bg-accent-soft border-2 border-accent/40" />
    <view className="bg-surface border border-accent/20" />
    <button className="ring-1 ring-text/10 inset-ring inset-ring-muted/20" onClick={() => {}}><text>ring</text></button>
    <button className="ring-1 ring-line-strong active:inset-ring-[999px] inset-ring-text/7 disabled:ring-text/10" onClick={() => {}}><text>card</text></button>
  </view>;
}
const field = { disabled: 'border border-text/8', offDisabled: 'border border-text/12', quiet: 'border border-muted/30' };
const tone = { danger: 'bg-surface border border-danger/25' };`,
  }, async (root, build) => {
    const { message } = await build().catch(error => error);
    const edges = message.split('\n').filter(line => line.includes('VIEW_CLASS_EDGE'));
    const places = edges.flatMap(line => line.match(/^page\.tsx:(.*?): VIEW_CLASS_EDGE/)[1].split(', ')).sort();
    assert.deepEqual(places, ['16:21', '17:23', '17:23', '21:96', '22:24', '2:26', '3:21'], message);
    assert.ok(edges.some(line => /border-text\/12 tints an edge text\/12.*use a line role: border-line or ring-line/.test(line)), message);
    assert.ok(edges.some(line => /ring-text\/10 tints an edge text\/10/.test(line)) && edges.some(line => /inset-ring-muted\/20/.test(line)), message);
  });
});

test('VIEW_CLASS_EDGE fails a 1 px fill tinted from a non-line role; bg-line, thicker fills and on-media pass', async () => {
  await project({
    'page.tsx': `export function render() {
  return <view>
    <view className="self-stretch h-px bg-text/8" />
    <view className="w-px self-stretch bg-muted/20" />
    <view className="h-px bg-line" />
    <view className="h-px bg-on-media/40" />
    <view className="h-1 bg-text/8" />
    <view className="h-px bg-text" />
  </view>;
}`,
  }, async (root, build) => {
    const { message } = await build().catch(error => error);
    const edges = message.split('\n').filter(line => line.includes('VIEW_CLASS_EDGE'));
    const places = edges.map(line => line.match(/^page\.tsx:(\d+):/)[1]).sort();
    assert.deepEqual(places, ['3', '4'], message);
    assert.ok(edges.some(line => /bg-text\/8 fills a 1 px divider text\/8.*use bg-line/.test(line)), message);
  });
});

test('an element its props make a keyboard stop takes focus-visible:', async () => {
  await project({
    'page.tsx': `import { useLocal } from '@lingxia/view';
export function render() {
  const at = useLocal(2);
  return <view>
    <view onAdjust={() => {}} aria-label="Month" aria-valuenow={at.value} aria-valuemax={11} className="h-10 focus-visible:bg-danger" />
    <view drag="x" dragSnapPoints={[0, 40]} aria-label="Card" className="w-10 h-10 focus-visible:bg-danger" />
  </view>;
}`,
  }, async (root, build) => {
    const { warnings } = await build();
    await load(root);
    assert.deepEqual(warnings.filter(line => line.includes('VIEW_INERT')), []);
  });
});

test('VIEW_INERT warns on unhandled controlled values and inert buttons but allows internal and read-only state', async () => {
  await project({
    'page.tsx': `import { useLocal } from '@lingxia/view';
export function render() {
  const on = useLocal(false);
  const more = { onClick() {} };
  return <view>
    <select aria-label="Size" options={[{ value: 's', label: 'S' }]} />
    <button>Idle</button>
    <switch aria-label="Wifi" bind={on} />
    <button disabled>Off</button>
    <button popoverTarget="tip">Open</button>
    <button to={{ page: "home" }}>Home</button>
    <button {...more}>Spread</button>
    <button aria-disabled>Explained</button>
    <checkbox aria-label="Synced" value={true} readOnly />
    <switch aria-label="Locked" value={false} readOnly />
    <checkbox aria-label="Loose" value={true} />
    <input aria-label="Fixed" value="text" />
    <textarea aria-label="Note" value="text" readOnly />
    <slider aria-label="Amount" defaultValue={1} />
    <switch aria-label="Internal" />
    <select aria-label="Locked size" value="s" options={[{ value: 's', label: 'S' }]} />
    <popover id="tip"><text>tip</text></popover>
  </view>;
}`,
  }, async (root, build) => {
    const { warnings } = await build();
    await load(root);
    const inert = warnings.filter(line => line.includes('VIEW_INERT'));
    assert.deepEqual(inert.map(line => line.replace(/: VIEW_INERT: .*/, '')), ['page.tsx:7:5', 'page.tsx:16:5', 'page.tsx:17:5', 'page.tsx:21:5']);
    assert.match(inert[3], /this <select> does nothing: add onChange or bind, or mark it disabled$/);
    assert.match(inert[0], /this <button> does nothing: add onClick, or mark it disabled or aria-disabled/);
    assert.match(inert[2], /this <input>.*disabled or readOnly/);
    assert.match(inert[1], /this <checkbox> does nothing: add onChange or bind, or mark it disabled or readOnly/);
  });
});

test('a component keyed by its own function name fails the build: release builds rename functions', () => {
  flags('function A(){return <text>a</text>} const parts=[A]; export function render(){ return <view>{parts.map(Part => <Part key={Part.name} />)}</view>; }',
    /VIEW_KEY: Part\.name is not a stable key; release builds rename functions, so key by a label or index/);
  clean('function A(){return <text>a</text>} const parts=[A]; export function render(){ return <view>{parts.map((Part, i) => <Part key={String(i)} />)}</view>; }');
});

test('top-level components get a compile-time id from their module path and declaration name', () => {
  const out = identify('export function Card(){} const Row = () => null; function helper(){} let Late = () => null;', 'pages/a/index.tsx', 'pages/a/index.tsx');
  assert.match(out, /Card\.__lxid = "pages\/a\/index#Card";/);
  assert.match(out, /Row\.__lxid = "pages\/a\/index#Row";/);
  assert.doesNotMatch(out, /helper\.__lxid|Late\.__lxid/);
});

test('a component a factory returns, or one set on another as a member, gets a compile-time id too', () => {
  const source = `const Base = () => null;
export const Themed = withTheme(Base);
export const Rows = Array.from([1]);
const Tabs = () => null;
Tabs.Panel = () => null;
Tabs.List = Base;
export const Menu = { Item: () => null, Group() { return null; }, label: () => null };`;
  const out = identify(source, 'pages/a/index.tsx', 'pages/a/index.tsx');
  assert.match(out, /Tabs\.Panel\.__lxid = "pages\/a\/index#Tabs\.Panel";/);
  assert.match(out, /Menu\.Item\.__lxid = "pages\/a\/index#Menu\.Item";/);
  assert.match(out, /Menu\.Group\.__lxid = "pages\/a\/index#Menu\.Group";/);
  assert.doesNotMatch(out, /Tabs\.List\.__lxid|Menu\.label\.__lxid/, 'a member holding a named component keeps its id; a lowercase one is no component');
  // What a factory returns is stamped only when it is a function of its own.
  const Base = () => null, Frozen = Object.freeze(() => null), stamped = () => null;
  Base.__lxid = 'pages/a/index#Base';
  const run = (made) => new Function('withTheme', 'Array', `'use strict';\n${out.replace(/export /g, '')}\nreturn { Themed, Rows };`)(() => made, { from: () => [1] });
  assert.equal(run(stamped).Themed.__lxid, 'pages/a/index#Themed');
  assert.equal(run(Base).Themed.__lxid, 'pages/a/index#Base', 'one with an id keeps it');
  assert.equal(run(Frozen).Themed.__lxid, undefined, 'a frozen one is left alone, without throwing in strict code');
  assert.equal(run(stamped).Rows.__lxid, undefined, 'a value that is no function is left alone');
});

test('a context gets a compile-time id only as a module-level const', () => {
  const out = identify("import { createContext } from '@lingxia/view';\nexport const TabsContext = createContext(null);\nconst size = createContext('md');", 'pkg/tabs.tsx', 'pkg/tabs.tsx');
  assert.match(out, /TabsContext\.__lxid = "pkg\/tabs#TabsContext";/);
  assert.match(out, /size\.__lxid = "pkg\/tabs#size";/);
  clean("import { createContext } from '@lingxia/view';\nexport const A = createContext(0);");
  flags("import { createContext } from '@lingxia/view';\nfunction make() { const B = createContext(0); return B; }", /VIEW_CONTEXT: createContext belongs at module top level/);
  flags("import { createContext } from '@lingxia/view';\nlet C = createContext(0);", /VIEW_CONTEXT/);
  flags("import { createContext } from '@lingxia/view';\nexport const D = { ctx: createContext(0) };", /VIEW_CONTEXT/);
});

test('a pressable control around a single control fails the build; controls beside content are fine', () => {
  flags('export function render(){ return <button onClick={() => {}}><switch value={true} onChange={() => {}} aria-label="x" /></button>; }',
    /VIEW_BUTTON: <button> holds only a <switch>; put the action on that control/);
  clean('export function render(){ return <button onClick={() => {}}><view className="flex-row"><text>Wi-Fi</text><switch value={true} onChange={() => {}} aria-label="Wi-Fi" /></view></button>; }');
});

test('lingxia check reports an overlay, scroll or webview written inside a pressable control, as the runtime words it; a hint and a component\'s own output pass', () => {
  const page = body => `import { List } from '@lingxia/view';\nimport * as V from '@lingxia/view';\nexport function render(){ const mode = 'auto'; const Panel = () => null; return ${body}; }`;
  const refused = [
    ['<button onClick={() => {}}><text>Row</text><dialog open aria-label="Delete?" /></button>', 'VIEW_BUTTON: a <dialog> cannot sit inside a pressable control; put it beside the control'],
    ['<button onClick={() => {}}><view><text>Row</text><view><popover id="m" /></view></view></button>', 'VIEW_BUTTON: a <popover mode="auto"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)'],
    ['<checkbox value={false} onChange={() => {}}><view>{[1].map(n => <popover key={n} id="t" mode="manual" />)}</view></checkbox>', 'VIEW_BUTTON: a <popover mode="manual"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)'],
    ['<switch value={false} onChange={() => {}}><view><text>Sync</text><popover id="m" mode={"auto"} /></view></switch>', 'VIEW_BUTTON: a <popover mode="auto"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)'],
    ['<button onClick={() => {}}><view><text>Row</text><scroll /></view></button>', 'VIEW_BUTTON: a <scroll> cannot sit inside a pressable control; put it beside the control'],
    ['<button onClick={() => {}}><view><text>Row</text><List items={[]} getKey={String} renderItem={() => <text>x</text>} /></view></button>', 'VIEW_BUTTON: a <List> cannot sit inside a pressable control; put it beside the control'],
    ['<button onClick={() => {}}><view><text>Row</text><V.List items={[]} getKey={String} renderItem={() => <text>x</text>} /></view></button>', 'VIEW_BUTTON: a <List> cannot sit inside a pressable control; put it beside the control'],
    ['<button onClick={() => {}}><view><text>Row</text>{true && <webview src="https://example.com" aria-label="Help" />}</view></button>', 'VIEW_BUTTON: a <webview> cannot sit inside a pressable control; put it beside the control'],
  ];
  for (const [body, message] of refused) {
    const found = audit(page(body), 'page.tsx');
    assert.equal(found.length, 1, `${body}: ${found.join('\n')}`);
    assert.ok(found[0].endsWith(`: ${message}`), found[0]);
  }
  for (const body of [
    '<button onClick={() => {}}><text interestFor="full" aria-label="5 December 2026">2h ago</text><popover id="full" mode="hint"><text>5 December 2026</text></popover></button>',
    '<button onClick={() => {}}><text>Row</text><Panel><dialog open aria-label="Delete?" /></Panel></button>',
    '<button onClick={() => {}}><text>Row</text><popover id="m" mode={mode} /></button>',
    '<view><dialog open aria-label="Delete?" /><button onClick={() => {}}>Delete</button></view>',
    '<view><List items={[]} getKey={String} renderItem={() => <button onClick={() => {}}>Row</button>} /></view>',
  ]) assert.deepEqual(audit(page(body), 'page.tsx'), [], body);
});

test('closures a render hands on keep their identity while their captures are unchanged', () => {
  const source = `import { List } from '@lingxia/view';
const label = (i: number) => String(i);
let mutable = 1;
export function render({ data }) {
  const local = data.n;
  let count = 0; count++;
  const run = () => local;
  const self = () => self();
  return <view>
    <List items={a} getKey={String} renderItem={i => <text>{label(i) + Math.max(i, 0)}</text>} />
    <List items={a} getKey={String} renderItem={i => <text>{String(local)}</text>} />
    <List items={a} getKey={String} renderItem={i => <text>{String(mutable)}</text>} />
    <List items={a} getKey={String} renderItem={function (i) { return <text>{String(this)}</text>; }} />
    <button onClick={data.ok ? () => count : run}>Go</button>
  </view>;
}`;
  const out = stabilizeClosures(source, 'pages/a/index.tsx', 'pages/a/index.tsx');
  const wrapped = [...out.matchAll(/__lxFn\("[^"]+", \((.*?)\), \[([^\]]*)\]\)/g)].map(m => [m[1].slice(0, 12), m[2]]);
  assert.deepEqual(wrapped, [['() => local', 'local'], ['i => <text>{', ''], ['i => <text>{', 'local'], ['i => <text>{', 'mutable']]);
  assert.match(out, /renderItem=\{function \(i\)/, 'this: identity cannot stand for it');
  assert.match(out, /const self = \(\) => self\(\)/, 'a capture not yet initialized');
  assert.match(out, /data\.ok \? \(\) => count : run/, 'a reassigned capture');
});

test('closures handed on as a JSX child, inside a literal prop or out of a hook are kept too; call arguments never are', () => {
  const tsx = `export function useMenu(n: number) {
  const step = (by: number) => n + by;
  [1, 2].map(i => () => i);
  return { open: () => n, items: [() => step(1)] };
}
export const useFlag = (on: boolean) => ({ flip: () => !on });
export function Page({ data }) {
  return <Field items={[{ press: () => data.a }]}>{ctrl => <text>{ctrl}</text>}</Field>;
}`;
  const wrapped = out => [...out.matchAll(/__lxFn\("[^"]+", \((.*?)\), \[([^\]]*)\]\)/g)].map(m => m[1].slice(0, 14));
  assert.deepEqual(wrapped(stabilizeClosures(tsx, 'pages/a/index.tsx', 'pages/a/index.tsx')),
    ['(by: number) =', '() => n', '() => step(1)', '() => !on', '() => data.a', 'ctrl => <text>']);
  const ts = `export function useMenu(n: number) {
  const step = (by: number) => n + by;
  const rows = [1, 2].map(i => { const pick = () => i; return pick; });
  const own = { get state() { return n; }, set state(_v: number) {}, scrollTo(id: string) { return id; }, go: () => step(1) };
  return { open: () => n, rows, own };
}
export function sortRows(rows: number[]) {
  const by = (a: number, b: number) => a - b;
  return { order: () => rows.sort(by) };
}`;
  const stabilizedTs = stabilizeClosures(ts, 'kit/menu.ts', 'kit/menu.ts', undefined, true);
  assert.deepEqual(wrapped(stabilizedTs), ['(by: number) =', '() => step(1)', '() => n'],
    'a script module keeps only standalone closures a hook makes itself, leaving object accessors and methods intact');
  assert.match(stabilizedTs, /get state\(\) \{ return n; \}/);
  assert.match(stabilizedTs, /scrollTo\(id: string\) \{ return id; \}/);
});

test('classes in a map checked with `satisfies Record<…>` are traced like any other map', async () => {
  const source = (map) => `type V = 'a' | 'b';\nconst m = { v: ${map} } as const;\nexport function render(view) { const k: V = view.data.on ? 'a' : 'b'; return <page className={m.v[k]} />; }\n`;
  for (const map of ["{ a: 'p-4', b: 'bg-acent' } satisfies Record<V, string>", "{ a: 'p-4', b: 'bg-acent' } satisfies Partial<Record<V, string>>"]) {
    await project({ 'page.tsx': source(map) }, async (root, build) => {
      assert.match((await build().catch(error => error)).message ?? '', /page\.tsx:2:\d+: VIEW_CLASS_UNKNOWN: bg-acent/, map);
    });
  }
});

test('JSX at module scope fails the build with the fix; inside a function or component it builds', async () => {
  await project({ 'rows.tsx': 'export const header = <text>Head</text>;\nexport const row = () => <text>Row</text>;' }, async (root, build) => {
    await writeFile(join(root, 'page.tsx'), "import {header} from './rows'; export function render(){return <view>{header}</view>}");
    await assert.rejects(build(), /rows.tsx:1:23: VIEW_SCOPE: JSX at module scope runs when the page loads, outside render; build it inside the component, or make it a function/);
    await writeFile(join(root, 'rows.tsx'), [
      'declare const cond: boolean;',
      'declare function register(x: unknown): void;',
      'export const icon = <view />;',
      'export const ROWS = [{ label: <text>A</text> }];',
      'export const branch = cond ? <view /> : <text>B</text>;',
      'register(<view />);',
      'export class Box { static badge = <text>S</text>; }',
    ].join('\n'));
    await writeFile(join(root, 'page.tsx'), "import { icon, ROWS, branch, Box } from './rows'; export function render(){return <view>{icon}{ROWS[0].label}{branch}{Box.badge}</view>}");
    const err = await build().catch(error => error);
    const message = err?.message ?? '';
    assert.match(message, /rows\.tsx:3:21, 4:31, 5:30, 5:41, 6:10, 7:35: VIEW_SCOPE:/);
    await writeFile(join(root, 'rows.tsx'), [
      'const memo = <T,>(fn: T) => fn;',
      'export type Alias = { x: number };',
      'export const row = () => <text>Row</text>;',
      'export const Foo = memo(() => <view />);',
      'export const obj = { get label() { return <text>G</text>; }, make() { return <text>M</text>; } };',
      'export class Rows { make() { return <text>Row</text>; } get head() { return <text>H</text>; } }',
    ].join('\n'));
    await writeFile(join(root, 'page.tsx'), "import {row, Foo, obj, Rows} from './rows'; const cached = () => <view/>; export function render(){const r = new Rows(); return <view>{row()}{cached()}<Foo />{obj.label}{obj.make()}{r.make()}{r.head}</view>}");
    await build();
  });
});

test('a written-out path over the segment limit fails the build at its d; a computed one is left to render', async () => {
  const long = n => 'M0 0' + 'h1'.repeat(n - 1);
  await project({ 'page.tsx': `const icon = [{ d: '${long(8193)}' }];\nexport function render(){return <vector paths={icon} />}` }, async (root, build) => {
    await assert.rejects(build(), /page.tsx:1:20: VIEW_VECTOR: a path has 8193 segments; the limit is 8192 per path: split it into several paths/);
    await writeFile(join(root, 'page.tsx'), `const icon = [{ d: '${long(8192)}' }, { d: 'M0 0' + 'h1'.repeat(10000) }];\nexport function render(){return <vector paths={icon} />}`);
    await build();
  });
});

test('GPU View rejects importing @lingxia/native or Logic-only @lingxia/logic subpaths as values, while allowing type imports and shared subpaths', async () => {
  for (const spec of ['@lingxia/logic', '@lingxia/logic/page', '@lingxia/logic/store', '@lingxia/logic/mocks', '@lingxia/logic/automation', '@lingxia/logic/testing', '@lingxia/native', '@lingxia/native/echo']) {
    flags(`import { x } from '${spec}';\nexport function render() { return <text>{String(x)}</text>; }`, /VIEW_LX:/);
    flags(`export { x } from '${spec}';\nexport function render() { return <text>Hi</text>; }`, /VIEW_LX:/);
    flags(`export function render() { return <button onClick={() => import('${spec}')}>Go</button>; }`, /VIEW_LX:/);
    clean(`import type { X } from '${spec}';\nexport type { X } from '${spec}';\nexport function render() { return <text>Hi</text>; }`);
  }
  for (const shared of ['@lingxia/logic/error', '@lingxia/logic/time', '@lingxia/logic/format'])
    clean(`import * as m from '${shared}';\nexport function render() { return <text>{String(Boolean(m))}</text>; }`);
  const dir = await mkdtemp(join(tmpdir(), 'lx-view-native-'));
  try {
    await writeFile(
      join(dir, 'page.tsx'),
      `import { native } from '@lingxia/native';\nexport function render() { return <text>{String(Boolean(native))}</text>; }\n`,
    );
    await assert.rejects(
      () => buildPages(dir, ['page.tsx'], join(dir, 'dist'), {}, { messages: null, inputsRecord: join(dir, 'inputs.json') }),
      /VIEW_LX: @lingxia\/native is Logic-only/,
    );
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('an app stylesheet that sets a package alias to a literal gets a hint; a step does not', () => {
  const pkg = ['@theme {\n  --radius-control: var(--radius-lg);\n  --text-footnote: var(--text-sm);\n  --spacing-control-md: calc(var(--spacing) * 10);\n}'];
  // A step formula (`calc(var(--spacing) * 12)`) follows the theme; only a bare length warns.
  const app = new Map([['theme/index.css', '@theme {\n  --radius-control: 12px;\n  --text-footnote: var(--text-xs);\n  --radius-brand: 3px;\n  --spacing-control-md: 44px;\n  --spacing-control-lg: calc(var(--spacing) * 12);\n}']]);
  assert.deepEqual(literalAliasHints(pkg, app), [
    'theme/index.css:2: VIEW_SCALE: --radius-control is 12px, which does not follow the theme; point it at a step, as the package does: var(--radius-lg)',
    'theme/index.css:5: VIEW_SCALE: --spacing-control-md is 44px, which does not follow the theme; point it at a step, as the package does: calc(var(--spacing) * 10)',
  ]);
});

test('VIEW_GLASS warns where the glass asked for would not show, and glass utilities replace every fixed glass style', async () => {
  await project({
    'node_modules/kit/package.json': '{"name":"kit","type":"module","exports":{".":"./index.tsx"},"peerDependencies":{"@lingxia/view":"*"}}',
    'node_modules/kit/index.tsx': `import { cx } from '@lingxia/view';
const variants = { solid: 'bg-surface', glass: 'glass-regular bg-transparent' };
export function Pill({ variant = 'solid', className }: { variant?: 'solid' | 'glass'; className?: string }) {
  return <view className={cx(variants[variant], className)} />;
}`,
    'page.tsx': `import { Pill } from 'kit';
import { cx, useLocal } from '@lingxia/view'; export function render() { const on = useLocal(false).value;
  return <view>
    <view className="glass-regular bg-surface" />
    <view className="glass-regular bg-transparent" />
    <view className="glass-regular bg-text/5" />
    <Pill className="glass-regular" />
    <Pill className="glass-regular bg-transparent" />
    <Pill variant="glass" className="glass-clear" />
    <view className="scroll-edge-auto"><text>none</text></view>
    <view className="scroll-edge-auto glass-regular"><text>bar</text></view>
    <view className="glass-merge"><view><view className="glass-regular" /></view></view>
    <view className="glass-merge"><view className="glass-regular" /><view className="glass-regular" /></view>
    <view className="glass-tint-info/40 glass-merge-8" />
    <view className={cx('glass-regular', on && 'bg-accent')} />
    <view className={cx('glass-regular', on || 'bg-accent')} />
    <Pill className="glass-tint-info" />
    <view className="glass-regular bg-linear-to-r from-accent to-info" />
    <view className="glass-regular bg-linear-to-r from-text/20 to-transparent" /><view className="glass-regular bg-linear-to-r from-accent via-transparent to-accent" />
    <view className="glass-merge"><view className="p-2" /><view /></view>
    <view className="glass-merge"><view className={on ? 'glass-regular' : ''} /></view>
    <view glassId="a" /><view glassId="b" className="glass-regular glass-tint-info" />
    <view className="glass-regular md:bg-surface" />
    <view className="glass-regular bg-surface/40 md:bg-transparent" /><view className="glass-none md:glass-regular md:bg-transparent bg-surface" />
  </view>;
}`,
  }, async (root, build) => {
    const { warnings } = await build();
    assert.deepEqual(warnings.filter(line => line.includes('VIEW_GLASS')).map(line => line.replace(/^page\.tsx:(\d+):\d+: VIEW_GLASS: (\S+).*/, '$1 $2')),
      ['4 bg-surface', '7 glass-regular', '10 scroll-edge-auto', '12 only', '14 glass-tint-info/40', '17 glass-tint-info', '18 bg-linear-to-r', '20 glass-merge', '22 glassId', '23 surface']);
    assert.ok(warnings.some(line => line.endsWith('glass-tint-info lies under the background Pill draws itself; pass glassTint to a Button or IconButton with a glass variant instead')));
    await load(root);
  });
  await project({ 'page.tsx': `export function render() { return <view className="glass" />; }` }, async (root, build) => {
    await assert.rejects(build(), /VIEW_CLASS_UNKNOWN: glass is not a Tailwind utility; nearest supported: glass-regular/);
  });
  await project({ 'page.tsx': `export function render() { return <view className="glass-regualr glass-prominant" />; }` }, async (root, build) => {
    await assert.rejects(build(), /glass-regualr is not a Tailwind utility; nearest supported: glass-regular[\s\S]*nearest supported: glass-prominent/);
  });
  await project({ 'page.tsx': `export function render() { return <view className="glass-merge-40" />; }` }, async (root, build) => {
    await assert.rejects(build(), /glass-merge-40: the native renderer does not support a merge distance of 160px: it is 32px at most, glass-merge-8/);
  });
  // Glass is a surface for controls: an editor's ground is solid, and a web view draws its own page.
  for (const element of ['<webview aria-label="w" src="https://example.com" className="glass-regular" />', '<input aria-label="i" className="glass-regular" />']) {
    await project({ 'page.tsx': `export function render() { return ${element}; }` }, async (root, build) => {
      await assert.rejects(build(), /glass-regular does not apply to <(webview|input)>/);
    });
  }
  await project({ 'page.tsx': `export function render() { return <image src="a.png" alt="" className="glass-merge" />; }` }, async (root, build) => {
    await assert.rejects(build(), /glass-merge does not apply to <image>/);
  });
  for (const [element, why] of [
    ['<view className="glass-regular glass-merge"><view className="glass-clear" /></view>', /glass-merge joins the glass of an element's children, and this element is glass itself/],
    ['<view className="glass-merge dark:glass-regular"><view className="glass-clear" /></view>', /this element is glass itself/],
    ['<view className="glass-merge has-checked:glass-regular"><view className="glass-clear" /></view>', /this element is glass itself/],
    ['<view className="glass-regular md:glass-merge"><view className="glass-clear" /></view>', /this element is glass itself/],
    ['<view className="glass-merge bg-surface"><view className="glass-clear" /></view>', /a background would cover it/],
    ['<view className="glass-merge backdrop-blur-md"><view className="glass-clear" /></view>', /a backdrop filter would cover it/],
    ['<page className="glass-merge"><view className="glass-clear" /></page>', /glass-merge does not apply to <page>/],
    ['<dialog open aria-label="d" onOpenChange={() => {}} className="backdrop:glass-clear" />', /backdrop:glass-clear: a backdrop covers the whole page/],
    ['<view className="glass-regular starting:glass-clear" />', /starting:glass-clear: glass and its tint do not change as an element enters or leaves/],
    ['<view className="glass-regular exit:glass-tint-info" />', /exit:glass-tint-info: glass and its tint do not change/],
    ['<scroll className="scroll-edge-auto" />', /scroll-edge-auto does not apply to <scroll>/],
    ['<button className="scroll-edge-auto">a</button>', /scroll-edge-auto does not apply to <button>/],
  ]) {
    await project({ 'page.tsx': `export function render() { return ${element}; }` }, async (root, build) => {
      await assert.rejects(build(), error => why.test(error.message) || assert.fail(`${element}: ${error.message}`));
    });
  }
  for (const element of [
    '<view className="glass-regular md:glass-none md:glass-merge"><view className="glass-clear" /></view>',
    '<view className="glass-merge bg-transparent dark:bg-transparent"><view className="glass-clear" /></view>',
    '<view style={{ glass: "none" }} className="glass-regular glass-merge"><view className="glass-clear" /></view>',
  ]) await project({ 'page.tsx': `export function render() { return ${element}; }` }, async (root, build) => { await build(); });
  await project({ 'page.tsx': `import { useLocal } from '@lingxia/view'; export function render() { const on = useLocal(false).value; return <view className={on ? 'glass-regular' : 'glass-merge'}><view className="glass-regular" /></view>; }` }, async (root, build) => { await build(); });
  await project({ 'page.tsx': `export function render() { return <slider aria-label="s" className="thumb:glass-regular" />; }` }, async (root, build) => {
    await assert.rejects(build(), /thumb: takes glass-clear or glass-none/);
  });
});

test('VIEW_PERF glass: a package\'s unused variants are silent, a chosen one names the app\'s element, and branches count once', async () => {
  const kit = {
    'node_modules/kit/package.json': '{"name":"kit","type":"module","exports":{".":"./index.tsx"},"peerDependencies":{"@lingxia/view":"*"}}',
    'node_modules/kit/index.tsx': `import { cx } from '@lingxia/view';
const variants = { solid: 'bg-surface', glass: 'glass-regular' };
export function Pill({ variant, group }: { variant?: 'solid' | 'glass'; group?: 'solid' | 'glass' }) {
  const own = variant ?? group ?? 'solid';
  return <view className={cx('flex-row', variants[own])} />;
}
const Context = { value: undefined as 'solid' | 'glass' | undefined };
export function Late(props: { variant?: 'solid' | 'glass'; glass?: boolean }) {
  const look = Context.value ?? props.variant ?? 'solid';
  return <view className={cx(variants[look])} />;
}
export function Ambient() {
  return <view className={variants[Context.value ?? 'solid']} />;
}`,
  };
  const page = body => `import { Pill, Ambient, Late } from 'kit';
import { List } from '@lingxia/view';
export function render() {
  const items = ['a', 'b'];
  return <view>${body}</view>;
}`;
  const perf = async body => {
    let found;
    await project({ ...kit, 'page.tsx': page(body) }, async (root, build) => {
      found = (await build()).warnings.filter(line => line.includes('VIEW_PERF')).map(line => line.replace(/^page\.tsx:\d+:\d+: VIEW_PERF: /, ''));
    });
    return found;
  };
  const list = row => `<List items={items} getKey={i => i} renderItem={i => ${row}} />`;
  assert.deepEqual(await perf(list('<Pill />')), []);
  assert.deepEqual(await perf(list('<Ambient />')), []);
  assert.deepEqual(await perf(list('<Pill variant="glass" />')), ['<Pill> draws glass-regular for every row; choose a variant without it, or draw it once around the list']);
  assert.equal((await perf(list('<view className="glass-regular" />'))).length, 1);
  assert.deepEqual(await perf(list('<Late variant="glass" />')), ['<Late> draws glass for every row; use a solid variant in rows, or put one glass bar over the list']);
  assert.deepEqual(await perf(list('<Late glass />')), [], 'a picker draws glass only while it is open');
  const cards = '<view className="glass-regular" />'.repeat(3);
  assert.deepEqual(await perf(`{items.length ? <view>${cards}</view> : <view>${cards}</view>}`), [], 'only one branch is drawn');
  assert.match((await perf(cards + cards))[0], /6 separate glass surfaces at once/);
  assert.deepEqual(await perf('<view className="glass-regular"><popover id="p"><view className="glass-regular" /></popover></view>'), [], 'a popover opens above the bar');
  assert.match((await perf('<view className="glass-regular"><view className="glass-clear" /></view>'))[0], /glass inside glass is drawn as a plain fill/);
});

test('a linked package is no more the app\'s own than an installed one', async () => {
  await project({
    'kit/package.json': '{"name":"kit","type":"module","exports":{".":"./index.tsx"},"peerDependencies":{"@lingxia/view":"*"}}',
    'kit/index.tsx': `import { cx } from '@lingxia/view';
const variants = { solid: 'bg-surface', glass: 'glass-regular' };
export function Pill({ variant = 'solid', className }: { variant?: 'solid' | 'glass'; className?: string }) { return <view className={cx(variants[variant], className)} />; }
const Context = { value: undefined as 'solid' | 'glass' | undefined };
export function Ambient() { return <view className={variants[Context.value ?? 'solid']} />; }`,
    'app/page.tsx': `import { Pill, Ambient } from 'kit';
import { List } from '@lingxia/view';
export function render() {
  const items = ['a', 'b'];
  return <view><Pill className="glass-regular" /><List items={items} getKey={i => i} renderItem={i => <view><Ambient /><Pill variant="glass" /></view>} /></view>;
}`,
  }, async root => {
    const app = join(root, 'app');
    await mkdir(join(app, 'node_modules'));
    await symlink('../../kit', join(app, 'node_modules/kit'), 'dir');
    const { warnings } = await build(app, ['page.tsx'], join(root, 'dist'));
    assert.deepEqual(warnings.filter(line => /VIEW_(PERF|GLASS)/.test(line)).map(line => line.replace(/^(.*?):\d+:\d+:/, '$1:')), [
      'page.tsx: VIEW_PERF: <Pill> draws glass-regular for every row; choose a variant without it, or draw it once around the list',
      'page.tsx: VIEW_GLASS: glass-regular lies under the background Pill draws itself; use its glass prop or glass variant if it has one, else keep it solid',
    ]);
  });
});
