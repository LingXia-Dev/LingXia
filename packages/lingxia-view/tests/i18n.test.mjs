import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, createView, configureI18n, registerCatalogues, dispatch, takeHandlerFailure } from '../src/internal.js';
import { rendered, tree } from './support/wire.mjs';
import { isNode, nodeKey } from '../src/runtime/nodes.js';
import { t, errorText, format, packageText } from '../src/index.js';

beforeEach(() => reset());

const all = { root: { start: 0, end: 3, leading: 0, trailing: 0 } };
const f = (a, f) => f.j([f.p(a.n, 0, false, { '=0': () => f.j(['none']), one: h => f.j([f.n(h, ''), ' item']), other: h => f.j([f.n(h, ''), ' items']) })]);
const zh = (a, f) => f.j([f.n(a.n, ''), ' 项']);

// The build's formatter is the crate's; this one shows only which language `t` asked for.
const formatter = tag => ({
  j: parts => parts.every(part => typeof part === 'string' || typeof part === 'number') ? parts.join('') : parts, n: value => String(value),
  tag: (fn, contents) => typeof fn === 'function' ? fn(contents) : contents,
  p: (value, offset, ordinal, cases) => (cases[`=${value}`] ?? cases[tag.startsWith('en') && value === 1 ? 'one' : 'other'] ?? cases.other)(value - offset),
});

function say(env, key, args) {
  let said;
  prepare(() => { said = t(key, args); return h('page', {}); }, createView({}, env), all);
  commit();
  return said;
}

test('t speaks the page language, narrowed to a catalogue, else the source', () => {
  registerCatalogues({ source: 'en-US', formatter, languages: { 'en-US': { 'cart.items': f, 'cart.only': () => 'English only' }, 'zh-CN': { 'cart.items': zh } } });
  assert.equal(say({ language: 'en-US' }, 'cart.items', { n: 1234 }), '1234 items');
  assert.equal(say({ language: 'en-GB' }, 'cart.items', { n: 1 }), '1 item');
  assert.equal(say({ language: 'en-US' }, 'cart.items', { n: 0 }), 'none');
  assert.equal(say({ language: 'zh-Hans-CN' }, 'cart.items', { n: 2 }), '2 项');
  assert.equal(say({ language: 'zh-Hant-TW' }, 'cart.items', { n: 2 }), '2 items', 'zh-Hant never falls back across scripts to zh-CN');
  assert.equal(say({ language: 'ja-JP' }, 'cart.items', { n: 2 }), '2 items');
  assert.equal(say({ language: 'zh-CN' }, 'cart.only'), 'English only');
  assert.throws(() => say({ language: 'en-US' }, 'cart.gone'), /VIEW_I18N: no message 'cart.gone'/);
  // Release builds never throw on a missing key: they log once and return `[key]`.
  configureI18n(false);
  try {
    const warnings = [];
    const origWarn = console.warn;
    console.warn = (msg) => warnings.push(String(msg));
    try {
      assert.equal(say({ language: 'en-US' }, 'cart.gone'), '[cart.gone]');
      assert.equal(say({ language: 'en-US' }, 'cart.gone'), '[cart.gone]');
      assert.equal(warnings.length, 1);
      assert.match(warnings[0], /VIEW_I18N: missing message 'cart\.gone'/);
    } finally {
      console.warn = origWarn;
    }
  } finally {
    configureI18n(true);
  }
});

test('a handler calls t after an await, in the shown language', async () => {
  registerCatalogues({ source: 'en-US', formatter, languages: { 'en-US': { 'cart.items': f }, 'zh-CN': { 'cart.items': zh } } });
  assert.throws(() => t('cart.items', { n: 1 }), /VIEW_SCOPE: t\('cart.items'\) before the page's first frame; call it in render or an event handler/);
  let said;
  const records = prepare(() => h('button', { onClick: async () => { await Promise.resolve(); said = t('cart.items', { n: 2 }); } }, 'go'), createView({}, { language: 'zh-CN' }), all);
  commit();
  assert.equal(dispatch(tree(records).props.onClick), true);
  for (let i = 0; i < 4; i++) await Promise.resolve();
  assert.equal(takeHandlerFailure(), '');
  assert.equal(said, '2 项');
});

test('format and packageText answer in a handler, in the shown language', () => {
  const words = { source: 'en-US', formatter, languages: { 'en-US': { '@kit.close': () => 'Close' }, 'de-DE': { '@kit.close': () => 'Schließen' } } };
  assert.throws(() => format.number(1), /VIEW_SCOPE: format before the page's first frame/);
  assert.throws(() => packageText(words, '@kit.close'), /VIEW_SCOPE: packageText\('@kit.close'\) before the page's first frame/);
  let said;
  const records = prepare(() => h('button', { onClick: () => { said = [format.number(1234.5), packageText(words, '@kit.close')]; } }, 'go'), createView({}, { language: 'de-DE' }), all);
  commit();
  assert.equal(dispatch(tree(records).props.onClick), true);
  assert.equal(takeHandlerFailure(), '');
  assert.deepEqual(said, ['1.234,5', 'Schließen']);
});

test("the View's words follow the language; an lxapp's @view key overrides one", async () => {
  const { word } = await import('../src/runtime/words.js');
  registerCatalogues({ source: 'en-US', formatter, languages: { 'en-US': { '@view.cancel': () => 'Never mind' }, 'zh-CN': { '@view.done': () => '好了' } } });
  assert.equal(word('@view.cancel', 'en-US'), 'Never mind');
  assert.equal(word('@view.cancel', 'zh-CN'), '取消', 'an override in one language leaves the others');
  assert.equal(word('@view.done', 'zh-CN'), '好了');
  assert.equal(word('@view.done', 'de-AT'), 'Fertig');
  assert.equal(word('@view.done', 'sw'), 'Done', 'a language LingXia does not translate reads English');
  assert.equal(word('@view.done', 'en-XA'), '[Ðóñé~~]', 'en-XA pseudo-localizes @view.* words, two in five longer as an lxapp catalogue is');
});

test('errorText says a failure by its code, in the page language; a cancel says nothing', () => {
  const said = (env, error) => { let text; prepare(() => { text = errorText(error); return h('page', {}); }, createView({}, env), all); commit(); return text; };
  const en = { language: 'en-US' };
  const saidOr = (error, fallback) => { let text; prepare(() => { text = errorText(error, fallback); return h('page', {}); }, createView({}, en), all); commit(); return text; };
  assert.equal(said(en, { code: 'E_NETWORK', message: 'dns' }), "Can't connect. Check your connection and try again.");
  assert.equal(said(en, { code: 'E_NOT_SUPPORTED' }), "This isn't available on this device.");
  // Not found says nothing of why: the thing may never have existed.
  assert.equal(said(en, { code: 'E_NOT_FOUND' }), "Couldn't find this.");
  assert.equal(said({ language: 'zh-CN' }, { code: 'E_NOT_FOUND' }), '找不到此内容。');
  // A reason with its own word says it; any other reason reads as its code.
  assert.equal(said(en, { code: 'E_NOT_FOUND', reason: 'appNotInstalled' }), "This app isn't installed.");
  assert.equal(said({ language: 'zh-CN' }, { code: 'E_NOT_FOUND', reason: 'appNotInstalled' }), '未安装此应用。');
  assert.equal(said(en, { code: 'E_NOT_FOUND', reason: 'pageNotFound' }), "Couldn't find this.");
  assert.equal(said(en, { code: 'E_NOT_FOUND', reason: 'toString' }), "Couldn't find this.", 'a reason named like an Object member is still only a reason');
  assert.equal(saidOr({ code: 'E_NOT_FOUND', reason: 'appNotInstalled' }, 'Could not open'), "This app isn't installed.", 'a reason\'s word wins over the fallback');
  assert.equal(said(en, { code: 'E_INTERNAL', message: 'boom' }), "That didn't work. Try again.", 'no code-specific word: the plain failure');
  assert.equal(said(en, new Error('thrown')), "That didn't work. Try again.", 'a codeless error: the plain failure, never its message');
  assert.equal(said({ language: 'zh-CN' }, { code: 'E_PERMISSION_DENIED' }), '需要你的授权，可以在“设置”中开启。');
  assert.equal(said(en, { code: 'E_ABORT' }), null);
  assert.equal(saidOr(null, 'Could not load'), null, 'no error: nothing to say, even with a fallback');
  assert.equal(saidOr(undefined), null);
  assert.equal(saidOr({ code: 'E_INVALID_DATA', reason: 'videoDecodeFailed' }, 'This video cannot play'), 'This video cannot play', 'no specific word: the caller\'s fallback');
  // A refused address is no permission a person could give in Settings.
  assert.equal(said(en, { code: 'E_PERMISSION_DENIED', reason: 'sourceNotGranted' }), "That didn't work. Try again.");
  assert.equal(saidOr({ code: 'E_PERMISSION_DENIED', reason: 'sourceNotGranted' }, 'This video cannot play'), 'This video cannot play');
  registerCatalogues({ source: 'en-US', formatter, languages: { 'en-US': { '@view.error.timeout': () => 'Still waiting on the server.' } } });
  assert.equal(said(en, { code: 'E_TIMEOUT' }), 'Still waiting on the server.', "an lxapp's catalogue overrides the word");
  assert.throws(() => { reset(); errorText({ code: 'E_IO' }); }, /VIEW_SCOPE: errorText before the page's first frame/);
});

// As the build compiles `Read the <link>terms</link> before you <b>sign</b>.` and its translations.
const terms = (a, f) => f.j(['Read the ', f.tag(a['link'], f.j(['terms']), 'link'), ' before you ', f.tag(a['b'], f.j(['sign']), 'b'), '.']);
const termsAr = (a, f) => f.j([f.tag(a['b'], f.j(['وقّع']), 'b'), ' بعد ', f.tag(a['link'], f.j(['terms']), 'link'), '.']);
const twice = (a, f) => f.j([f.p(a.n, 0, false, { one: h => f.j([f.tag(a['b'], f.j([f.n(h, '')]), 'b'), ' file']), other: h => f.j([f.tag(a['b'], f.j([f.n(h, '')]), 'b'), ' of ', f.tag(a['b'], f.j(['all']), 'b')]) })]);
const richFormatter = tag => ({ ...formatter(tag), i: value => [tag.startsWith('ar') ? `\u2068${value}\u2069` : String(value)] });
const catalogue = { source: 'en-US', formatter: richFormatter, languages: { 'en-US': { terms, twice }, ar: { terms: termsAr } } };

test('t.rich hands each tag its contents and keys each run by tag and occurrence', () => {
  registerCatalogues(catalogue);
  let pressed = 0;
  const tags = { link: c => h('link', { onClick: () => pressed++ }, c), b: c => h('span', { style: { fontWeight: 700 } }, c) };
  const tree = rendered(() => h('text', {}, t.rich('terms', tags)), createView({}, { language: 'en-US' }));
  assert.deepEqual(tree.children.map(run => [run.tag, run.text, run.props.fontWeight]),
    [['span', 'Read the ', undefined], ['link', 'terms', undefined], ['span', ' before you ', undefined], ['span', 'sign', 700], ['span', '.', undefined]]);
  // A translation reorders the tags; each run keeps its key, and an RTL sentence isolates them.
  const ar = rendered(() => h('text', {}, t.rich('terms', tags)), createView({}, { language: 'ar' }));
  assert.deepEqual(ar.children.map(run => [run.tag, run.text]),
    [['span', '\u2068'], ['span', 'وقّع'], ['span', '\u2069'], ['span', ' بعد '], ['span', '\u2068'], ['link', 'terms'], ['span', '\u2069'], ['span', '.']]);
  const keys = (language, key, args) => {
    let found;
    rendered(() => { const runs = t.rich(key, args); found = [runs].flat(Infinity).filter(isNode).map(nodeKey); return h('text', {}, runs); }, createView({}, { language }));
    return found;
  };
  assert.deepEqual(keys('en-US', 'terms', tags), ['link#1', 'b#1']);
  assert.deepEqual(keys('ar', 'terms', tags), ['b#1', 'link#1']);
  // A tag used twice, and in a plural case, takes a key each time.
  assert.deepEqual(keys('en-US', 'twice', { n: 2, b: tags.b }), ['b#1', 'b#2']);
  const both = rendered(() => h('text', {}, t.rich('twice', { n: 2, b: tags.b })), createView({}, { language: 'en-US' }));
  assert.deepEqual(both.children.map(run => run.text), ['2', ' of ', 'all']);
  // A message's runs sit in a <span> too.
  assert.equal(rendered(() => h('text', {}, h('span', { style: { fontStyle: 'italic' } }, t.rich('terms', tags))), createView({}, { language: 'en-US' })).children[3].props.fontStyle, 'italic');
});

test('t refuses a message with tags, t.plain drops them and t.rich refuses a missing tag function', () => {
  registerCatalogues(catalogue);
  assert.throws(() => say({ language: 'en-US' }, 'terms'), /VIEW_I18N: t\('terms'\) has tags; use t\.rich or t\.plain/);
  let plain;
  prepare(() => { plain = t.plain('terms'); return h('page', {}); }, createView({}, { language: 'en-US' }), all);
  commit();
  assert.equal(plain, 'Read the terms before you sign.');
  const link = c => h('link', { onClick() {} }, c);
  assert.throws(() => rendered(() => h('text', {}, t.rich('terms', { link })), createView({}, { language: 'en-US' })),
    /VIEW_I18N: t\.rich\('terms'\) needs a function for <b>/);
  assert.throws(() => rendered(() => h('text', {}, t.rich('terms', { link, b: c => h('text', {}, c) })), createView({}, { language: 'en-US' })),
    /VIEW_I18N: t\.rich\('terms'\) <b> returns <text>; return a <span> or <link>/);
  // Release builds read the tag's text and a missing key as `[key]`.
  configureI18n(false);
  const warn = console.warn;
  console.warn = () => {};
  try {
    const tree = rendered(() => h('text', {}, t.rich('terms', { link }), ' ', t.rich('gone', {})), createView({}, { language: 'en-US' }));
    assert.deepEqual(tree.children.map(run => run.text), ['Read the ', 'terms', ' before you ', 'sign', '.', ' ', '[gone]']);
    assert.equal(say({ language: 'en-US' }, 'gone'), '[gone]');
    // A tagged message through `t` keeps the tags' text and warns once.
    const warnings = [];
    console.warn = message => warnings.push(String(message));
    assert.equal(say({ language: 'en-US' }, 'terms'), 'Read the terms before you sign.');
    assert.equal(say({ language: 'en-US' }, 'terms'), 'Read the terms before you sign.');
    assert.deepEqual(warnings, ["VIEW_I18N: t('terms') has tags; use t.rich or t.plain"]);
  } finally {
    console.warn = warn;
    configureI18n(true);
  }
});
