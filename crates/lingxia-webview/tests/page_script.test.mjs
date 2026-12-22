// The page script's snapshot over a small stand-in document: names, urls, values, states and
// descriptions, as the text and JSON forms print them.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const SOURCE = readFileSync(new URL('../src/page_script.js', import.meta.url), 'utf8')
  .replace('__LX_PAGE_VERSION__', 'test');

const text = value => ({ nodeType: 3, nodeValue: value });

/** A document built from `(tag, attrs, children)` trees; `shadow` children sit in a shadow root. */
function page(build) {
  const doc = { title: 'Test', baseURI: 'https://example.test/app/', activeElement: null, hasFocus: () => false };
  const ids = new Map();
  const make = (root, tag, attrs = {}, children = [], shadow) => {
    const el = {
      nodeType: 1, tagName: tag.toUpperCase(), localName: tag, isConnected: true, hidden: false,
      ownerDocument: doc, parentElement: null, shadowRoot: null, labels: [], childNodes: children,
      getAttribute: name => attrs[name] ?? null,
      hasAttribute: name => name in attrs,
      getRootNode: () => root,
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 20, right: 100, bottom: 20, x: 0, y: 0 }),
      matches: () => false, closest: () => null, querySelectorAll: () => [], querySelector: () => null,
      get textContent() { return children.map(child => child.nodeType === 3 ? child.nodeValue : child.textContent).join(''); },
      get innerText() { return this.textContent; },
    };
    if (tag === 'input') Object.assign(el, { type: attrs.type ?? 'text', value: attrs.value ?? '', checked: 'checked' in attrs });
    for (const child of children) if (child.nodeType === 1) child.parentElement = el;
    if (attrs.id) root.ids.set(attrs.id, el);
    if (shadow) {
      const shadowRoot = { ids: new Map(), getElementById: id => shadowRoot.ids.get(id) ?? null };
      shadowRoot.childNodes = shadow((...args) => make(shadowRoot, ...args));
      el.shadowRoot = shadowRoot;
    }
    return el;
  };
  doc.ids = ids;
  doc.getElementById = id => ids.get(id) ?? null;
  doc.querySelectorAll = () => [];
  doc.querySelector = () => null;
  doc.defaultView = globalThis;
  doc.body = make(doc, 'body', {}, build((...args) => make(doc, ...args)));
  doc.documentElement = doc.body;
  return doc;
}

/** The snapshot `args` of the page `build` makes, through the installed script. */
function snapshot(build, args = {}) {
  const doc = page(build);
  Object.assign(globalThis, {
    window: globalThis, document: doc, location: { href: 'https://example.test/app/' },
    innerWidth: 400, innerHeight: 800, scrollX: 0, scrollY: 0, devicePixelRatio: 1,
    getComputedStyle: () => ({ display: 'block', visibility: 'visible', opacity: '1', pointerEvents: 'auto', getPropertyValue: () => '' }),
    addEventListener() {},
  });
  delete globalThis.__LingXiaPage;
  (0, eval)(SOURCE);
  const result = globalThis.__LingXiaPage.call('snapshot', { format: 'both', ...args });
  assert.equal(result.ok, true, JSON.stringify(result));
  return result;
}

test('a description is what aria-describedby names, in order, skipping missing ids', () => {
  const out = snapshot(el => [
    el('button', { 'aria-describedby': 'help gone more' }, [text('Sync')]),
    el('p', { id: 'help' }, [text('  Uses\n  mobile   data ')]),
    el('p', { id: 'more' }, [text('Off by default')]),
    el('input', { 'aria-label': 'Email', 'aria-describedby': 'gone', value: 'a@b.c' }),
  ]);
  const lines = out.text.split('\n');
  assert.equal(lines[0], '- button "Sync" [ref=e1] [description="Uses mobile data Off by default"]');
  assert.equal(lines[3], '- textbox "Email" [ref=e2]: "a@b.c"', 'only a missing id: no description');
  assert.equal(out.nodes[0].description, 'Uses mobile data Off by default');
  assert.equal(out.nodes[3].description, undefined);
});

test('inside a shadow root, the ids are looked up in that root', () => {
  const out = snapshot(el => [
    el('div', {}, [], shadowEl => [
      shadowEl('button', { 'aria-describedby': 'tip' }, [text('Save')]),
      shadowEl('p', { id: 'tip' }, [text('Saves a draft')]),
    ]),
    el('p', { id: 'tip' }, [text('The outer document’s tip')]),
  ]);
  assert.equal(out.text.split('\n')[0], '- button "Save" [ref=e1] [description="Saves a draft"]');
});

test('a description is clipped as a name is', () => {
  const out = snapshot(el => [
    el('button', { 'aria-describedby': 'help' }, [text('Sync now please')]),
    el('p', { id: 'help' }, [text('Uses mobile data')]),
  ], { max_text: 10 });
  assert.equal(out.text.split('\n')[0], '- button "Sync now …" [ref=e1] [description="Uses mobi…"]');
});

test('a line carries the name, the url, the states and the value, the description before the value', () => {
  const out = snapshot(el => [
    el('a', { href: 'terms', 'aria-describedby': 'note' }, [text('Terms')]),
    el('p', { id: 'note' }, [text('Opens in this tab')]),
    el('input', { type: 'checkbox', 'aria-label': 'Remember me', checked: '' }),
    el('input', { 'aria-label': 'City', 'aria-describedby': 'hint', value: 'Oslo' }),
    el('p', { id: 'hint' }, [text('Where we deliver')]),
  ]);
  assert.deepEqual(out.text.split('\n'), [
    '- link "Terms" [ref=e1] [url=https://example.test/app/terms] [description="Opens in this tab"]',
    '- paragraph "Opens in this tab"',
    '- checkbox "Remember me" [ref=e2] [checked]',
    '- textbox "City" [ref=e3] [description="Where we deliver"]: "Oslo"',
    '- paragraph "Where we deliver"',
  ]);
  assert.deepEqual(out.nodes[0], { role: 'link', name: 'Terms', description: 'Opens in this tab', ref: 'e1', url: 'https://example.test/app/terms' });
  assert.equal(out.nodes[3].value, 'Oslo');
});
