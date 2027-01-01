import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { decode, defaultEnv, describePage, dispatch, installHost, textOf } from '../../../packages/lingxia-view/src/testing/wire.js';

const sample = readFileSync(new URL('../src/theme/sample.js', import.meta.url), 'utf8');

for (const width of [375, 1280]) {
  test(`the packed page follows language, appearance and contrast at ${width}px`, () => {
    const host = installHost(sample);
    for (const [language, title, stock] of [
      ['en-US', 'Spring catalog', 'Matte, 250 gsm'],
      ['zh-CN', '春季图册', '哑光纸，250 克'],
    ]) {
      for (const highContrast of [false, true]) {
        for (const appearance of ['light', 'dark']) {
          const env = defaultEnv({ viewport: { width, height: 800 }, language, highContrast, appearance });
          const nodes = decode(describePage(host, { env }));
          const byId = id => nodes.find(node => node.testId === id);
          assert.ok(byId(`sample-${highContrast ? 'high-contrast-' : ''}${appearance}`));
          const headings = nodes.filter(n => n.props.role === 'heading');
          assert.equal(headings[0].text, title);
          assert.deepEqual(headings.map(n => n.props.headingLevel), [1, 2, 2, 2, 2, 2, 2]);
          assert.equal(nodes.find(n => n.tag === 'input').props.inputValue, stock);
          assert.equal(byId('copies').props.ariaInvalid, 1);
          assert.equal(byId('inside').props.ariaSelected, 1);
          const fills = nodes.flatMap(n => n.props.vectorSource?.paths.map(p => p.fill) ?? []);
          for (const i of [1, 2, 3]) {
            assert.ok(fills.includes(`chart-${i}`));
            assert.ok(nodes.some(n => n.props.background === `hue-${i}`));
          }
          assert.equal(nodes.filter(n => n.tag === 'button' && n.props.glass === 'regular').length, 1);
          assert.equal(nodes.filter(n => n.testId.startsWith('notice-')).length, 5);
          for (const tag of ['link', 'slider', 'switch', 'checkbox']) assert.ok(nodes.some(n => n.tag === tag));
          assert.ok(nodes.some(n => n.tag === 'button' && n.props.enabled === 0));
          assert.equal(byId('confirmation').props.background, 'surface-overlay');
          assert.ok(!nodes.some(n => n.props.topLayer));
        }
      }
    }
  });
}

test('the selected proof changes in the sample', () => {
  const host = installHost(sample);
  const draw = () => decode(describePage(host, { env: defaultEnv() }));
  const cover = draw().find(n => n.testId === 'cover');
  assert.ok(dispatch(host, cover.props.onClick));
  const selection = draw().filter(n => n.props.ariaSelected === 1).map(textOf);
  assert.ok(selection.includes('CoverApproved'));
  assert.ok(!selection.includes('Inside pagesIn review'));
});

test('the inline confirmation closes and reopens without replacing the workspace', () => {
  const host = installHost(sample);
  const draw = () => decode(describePage(host, { env: defaultEnv() }));
  for (const [label, open] of [['Keep', false], ['Discard draft', true], ['Discard', false]]) {
    const button = draw().find(n => n.tag === 'button' && textOf(n) === label);
    assert.ok(dispatch(host, button.props.onClick));
    const nodes = draw();
    assert.equal(nodes.some(n => n.testId === 'confirmation'), open);
    assert.ok(nodes.some(n => n.testId === 'copies'));
    assert.ok(!nodes.some(n => n.props.topLayer));
  }
});

test('printing starts the run and editing any setting clears both confirmations', () => {
  const host = installHost(sample);
  const draw = () => decode(describePage(host, { env: defaultEnv() }));
  const button = label => draw().find(n => n.tag === 'button' && textOf(n) === label);
  const change = (tag, event, value) => assert.ok(dispatch(host, draw().find(n => n.tag === tag).props[event], value));
  const copies = value => assert.ok(dispatch(host, draw().find(n => n.testId === 'copies').props.onInput, value));
  assert.equal(button('Print').props.enabled, 0);
  copies('120');
  for (const edit of [
    () => copies('150'),
    () => change('input', 'onInput', 'Gloss'),
    () => change('slider', 'onSliderChange', 50),
    () => change('switch', 'onCheckedChange', false),
    () => change('checkbox', 'onCheckedChange', false),
    () => dispatch(host, button('Reset').props.onClick),
  ]) {
    assert.ok(dispatch(host, button('Save draft').props.onClick));
    assert.ok(dispatch(host, button('Print').props.onClick));
    assert.ok(button('Saved'));
    assert.equal(button('Run started').props.enabled, 0);
    edit();
    assert.ok(button('Save draft'));
    assert.ok(button('Print'));
  }
  assert.equal(button('Print').props.enabled, 0);
});
