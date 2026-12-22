import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample } from './harness.mjs';

// Hebrew: the parts that have a side mirror. The renderer mirrors flow-relative props from
// `env.direction`; a physical one-sided prop (`left`, `marginRight`, …) would stay put, so none may
// reach the wire, and a directional glyph turns over.

const he = (env = {}) => ({ env: { language: 'he', direction: 'rtl', ...env } });
const en = (env = {}) => ({ env: { language: 'en', direction: 'ltr', ...env } });
const wide = { sizeClass: 'regular', viewport: { width: 1024, height: 768 }, pointer: 'fine' };

const sides = /^(inset|margin|padding|border)(Left|Right)(Width|Color)?$|^(left|right)$/;
const twinOf = key => key.includes('Left') ? key.replace('Left', 'Right') : key.includes('Right') ? key.replace('Right', 'Left') : key === 'left' ? 'right' : 'left';

/** Each node with a left or right prop its twin does not match: a side that would not mirror. */
function oneSided(screen) {
  const found = [];
  for (const node of screen.queryAll(() => true)) {
    for (const [key, value] of Object.entries(node.props)) {
      if (!sides.test(key) || value === undefined || value === 0) continue;
      if (JSON.stringify(node.props[twinOf(key)]) !== JSON.stringify(value)) found.push(`${node.tag}${node.testId ? `#${node.testId}` : ''} ${key}=${JSON.stringify(value)}`);
    }
  }
  return found;
}

const isTurned = node => JSON.stringify(node.props.transform ?? null) === JSON.stringify({ scale: [-1, 1] });
/** The first glyph inside `node`. */
const glyphOf = node => node.tag === 'vector' ? node : node.children.map(glyphOf).find(Boolean) ?? null;

const cases = [
  ['Carousel', 'Looping', screen => screen],
  ['Carousel', 'Photos', screen => screen],
  ['Lightbox', 'FromGrid', screen => { screen.press(screen.getByTestId('open-1')); return screen; }],
  ['Slider', 'Range', screen => screen],
  ['Slider', 'Marks', screen => screen],
  ['Pagination', 'Pages', screen => screen],
  ['Pagination', 'Jump', screen => screen],
  ['Stepper', 'Across', screen => screen],
  ['Stepper', 'Narrow', screen => screen],
  ['Tour', 'Welcome', screen => { screen.press(screen.getByTestId('tour-start')); return screen; }],
  ['Dialog', 'Navigation', screen => { screen.press(screen.getByTestId('nav-open')); return screen; }],
  ['Toast', 'Tones', screen => { screen.press(screen.getByTestId('show-info')); return screen; }],
];

for (const [component, example, open] of cases) {
  test(`${component} ${example} in Hebrew: every side is start or end, none left or right`, async () => {
    const screen = open(await renderExample(`${component}/${component}`, example, he(wide)));
    assert.deepEqual(oneSided(screen), []);
  });
}

test('Carousel and Pagination in Hebrew: previous points right and next left; in English the other way', async () => {
  for (const [component, example, id] of [['Carousel', 'Looping', 'looping'], ['Pagination', 'Pages', 'pages']]) {
    for (const [view, turned] of [[he(), true], [en(), false]]) {
      const screen = await renderExample(`${component}/${component}`, example, view);
      for (const end of ['previous', 'next']) assert.equal(isTurned(glyphOf(screen.getByTestId(`${id}-${end}`))), turned, `${component} ${end} in ${view.env.language}`);
    }
  }
});

test('Dialog placement start in Hebrew: on the right edge, sliding in from the right; its corners and border face the page', async () => {
  for (const [view, from] of [[he(wide), '100%'], [en(wide), '-100%']]) {
    const screen = await renderExample('Dialog/Dialog', 'Navigation', view);
    screen.press(screen.getByTestId('nav-open'));
    const panel = screen.getByTestId('nav');
    // Wire props are built in the page's realm; compared as JSON.
    assert.equal(JSON.stringify(panel.props.stateStyles.starting.transform.translate), JSON.stringify([from, 0]), view.env.language);
    assert.deepEqual([panel.props.marginInlineStart, panel.props.marginInlineEnd, panel.props.borderInlineEndWidth], [0, 'auto', 1]);
  }
});

test('Toast in Hebrew: the bottom end corner is the bottom left, by inset-inline-end', async () => {
  const screen = await renderExample('Toast/Toast', 'Tones', he({ pointer: 'fine' }));
  screen.press(screen.getByTestId('show-info'));
  const region = screen.getByTestId('toast').parent.parent;
  assert.deepEqual([region.props.insetInlineEnd, region.props.insetBottom, region.props.insetLeft, region.props.insetRight], [0, 0, undefined, undefined]);
});

test('Tour in Hebrew: the carets beside the target hang off the callout\'s inline edges, so the end one is on the left', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome', he());
  screen.press(screen.getByTestId('tour-start'));
  const caret = side => screen.getByTestId(`tour-caret-${side}`).props;
  assert.deepEqual([caret('end').insetInlineStart, caret('end').insetLeft], [-8, undefined]);
  assert.deepEqual([caret('start').insetInlineEnd, caret('start').insetRight], [-8, undefined]);
});
