import test from 'node:test';
import assert from 'node:assert/strict';
import schema from '../../../contracts/view/schema.json' with { type: 'json' };
import { h, List, reset } from '../src/internal.js';
import { rendered } from './support/wire.mjs';

// Keep this independent of the schema so a new element needs an authoring fixture.
const label = { 'aria-label': 'Control' };
const fixtures = {
  page: {}, view: {}, text: {}, button: {}, scroll: {}, input: {}, textarea: {},
  checkbox: {}, switch: {}, slider: label,
  image: { src: 'photo.png' }, video: { src: 'movie.mp4' },
  canvas: label, webview: { ...label, src: 'https://example.com' },
  vector: { paths: [{ d: 'M0 0L1 1' }] },
  select: { ...label, options: [{ label: 'One', value: 'one' }] },
  list: () => h(List, { items: [1], getKey: String, renderItem: () => h('text', {}, 'row') }),
  link: () => h('text', {}, h('link', { onClick() {} }, 'link')),
  span: () => h('text', {}, h('span', {}, 'span')),
  dialog: () => h('dialog', { ...label, open: true }, h('text', {}, 'dialog')),
  popover: () => h('popover', { id: 'help', mode: 'manual', open: true, anchor: 'anchor' }, h('text', {}, 'popover')),
};

test('every public View element has a wire fixture', () => {
  assert.deepEqual(Object.keys(fixtures).sort(), Object.keys(schema.elements).sort());
});

function flatten(node) {
  return [node, ...node.children.flatMap(flatten)];
}

for (const [tag, props] of Object.entries(fixtures)) {
  test('author and decode ' + tag, () => {
    reset();
    const node = () => typeof props === 'function' ? props() : h(tag, props);
    const tree = rendered(() => tag === 'page' ? node() : h('page', {}, h('button', { id: 'anchor' }), node()));
    const nodes = flatten(tree);
    if (tag === 'popover' || tag === 'dialog') {
      // Overlays lower to top-layer layout nodes.
      assert.ok(nodes.some(n => n.props.topLayer && flatten(n).some(child => child.text === tag)));
    } else {
      assert.equal(nodes.filter(n => n.tag === tag).length, tag === 'button' ? 2 : 1);
    }
  });
}
