// The WebView locator query script (`build_query_script_within`) over a small stand-in document.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// The script is a Rust `format!` template: take it out and fill its holes as the builder does.
const rust = readFileSync(new URL('../src/automation.rs', import.meta.url), 'utf8');
const start = rust.indexOf('r#"', rust.indexOf('pub fn build_query_script_within')) + 3;
const template = rust.slice(start, rust.indexOf('"#', start));

function script(selector, maxText = null) {
  const holes = { selector_json: JSON.stringify(selector), within_json: 'null', index_json: 'null', all: 'false', max_text_json: JSON.stringify(maxText) };
  return template
    .replace(/\{(\w+)\}(?!\})/g, (whole, name) => (name in holes ? holes[name] : whole))
    .replaceAll('{{', '{').replaceAll('}}', '}');
}

/** A document of `(tag, attrs, text, shadow)` elements; `hidden` ones are display:none. */
function page(items) {
  const ids = new Map();
  const doc = { getElementById: id => ids.get(id) ?? null, activeElement: null };
  const make = (root, [tag, attrs = {}, text = '', shadow]) => {
    const el = {
      nodeType: 1, tagName: tag.toUpperCase(), attrs, text, parentElement: null,
      getAttribute: name => attrs[name] ?? null,
      getRootNode: () => root,
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 20, right: 100, bottom: 20 }),
      textContent: text, innerText: text,
    };
    if (tag === 'input') Object.assign(el, { type: attrs.type ?? 'text', value: attrs.value ?? '', checked: 'checked' in attrs });
    if (attrs.id) (root === doc ? ids : root.ids).set(attrs.id, el);
    if (shadow) {
      const shadowRoot = { ids: new Map(), getElementById: id => shadowRoot.ids.get(id) ?? null };
      shadowRoot.elements = shadow.map(item => make(shadowRoot, item));
      el.shadowRoot = shadowRoot;
    }
    return el;
  };
  doc.elements = items.map(item => make(doc, item));
  const all = doc.elements.flatMap(el => [el, ...(el.shadowRoot?.elements ?? [])]);
  doc.querySelectorAll = selector => {
    const id = /^\[data-testid="([^"]+)"\]$/.exec(selector)?.[1];
    return all.filter(el => el.attrs['data-testid'] === id);
  };
  return doc;
}

function query(items, testId, maxText) {
  globalThis.document = page(items);
  globalThis.window = {
    innerWidth: 400, innerHeight: 800,
    getComputedStyle: el => ({ display: el.attrs.hidden !== undefined ? 'none' : 'block', visibility: 'visible', opacity: '1' }),
  };
  return (0, eval)(script(`[data-testid="${testId}"]`, maxText));
}

const ITEMS = [
  ['button', { 'data-testid': 'sync', 'aria-label': 'Sync', 'aria-describedby': 'help gone off' }, 'Sync'],
  ['p', { id: 'help' }, '  Uses\n  mobile   data '],
  ['p', { id: 'off', hidden: '' }, 'Off by default'],
  ['input', { 'data-testid': 'email', 'aria-label': 'Email', 'aria-describedby': 'gone', value: 'a@b.c' }],
  ['input', { 'data-testid': 'keep', type: 'checkbox', 'aria-label': 'Remember me', checked: '' }],
  ['div', {}, '', [
    ['button', { 'data-testid': 'save', 'aria-describedby': 'tip' }, 'Save'],
    ['p', { id: 'tip' }, 'Saves a draft'],
  ]],
  ['p', { id: 'tip' }, 'The outer document’s tip'],
];

test('a description reads the named ids in order, skipping a missing one and keeping a hidden one', () => {
  assert.equal(query(ITEMS, 'sync').description, 'Uses mobile data Off by default');
  assert.equal(query(ITEMS, 'email').description, null, 'only a missing id');
  assert.equal(query(ITEMS, 'keep').description, null, 'no aria-describedby');
});

test("inside a shadow root, the ids are that root's own", () => {
  assert.equal(query(ITEMS, 'save').description, 'Saves a draft');
});

test('a description is cut at the text limit, as text and value are', () => {
  const sync = query(ITEMS, 'sync', 4);
  assert.equal(sync.description, 'Uses');
  assert.equal(sync.text, 'Sync');
  assert.equal(query(ITEMS, 'email', 2).value, 'a@');
});

test('a match carries its label, text, value and checked state', () => {
  const email = query(ITEMS, 'email');
  assert.deepEqual(
    { exists: email.exists, count: email.count, tag: email.tag, ariaLabel: email.ariaLabel, value: email.value, editable: email.editable },
    { exists: true, count: 1, tag: 'input', ariaLabel: 'Email', value: 'a@b.c', editable: true },
  );
  assert.equal(query(ITEMS, 'keep').checked, true);
  assert.equal(query(ITEMS, 'sync').text, 'Sync');
  assert.equal(query(ITEMS, 'missing').exists, false);
});
