import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample } from '../testing/harness.mjs';
import { textOf } from '@lingxia/view/testing/wire';

test('InSentence: links are runs of their sentence, underlined in the accent colour, and call the app', async () => {
  const screen = await renderExample('Link/Link', 'InSentence');
  const terms = screen.getByTestId('terms');
  assert.deepEqual([terms.tag, textOf(terms), terms.props.color, terms.props.textDecorationLine], ['link', 'terms of service', 'accent', 'underline']);
  screen.press(terms);
  screen.getByText('Opened: terms');
});

test('Disabled: unavailable, in the faint colour, and takes no press', async () => {
  const link = (await renderExample('Link/Link', 'Disabled')).getByTestId('resend');
  assert.deepEqual([link.props.enabled, link.props.color], [0, 'text-faint']);
});

test('ToPage: with to the link goes to the page itself, a run of its sentence', async () => {
  const link = (await renderExample('Link/Link', 'ToPage')).getByTestId('to-settings');
  assert.deepEqual([link.tag, textOf(link), link.props.color], ['link', 'privacy settings', 'accent']);
  assert.equal(typeof link.props.onClick, 'number', 'the View presses it to the page');
});

test('ToWebsite: a web address is marked by an arrow outside the underline, not read, and named as opening a website', async () => {
  const link = (await renderExample('Link/Link', 'ToWebsite')).getByTestId('to-terms');
  assert.deepEqual([textOf(link), link.props.textDecorationLine, link.props.ariaLabel], ['terms of service', 'underline', 'terms of service, opens a website']);
  // The arrow is a second run of the same link, drawn without the underline.
  const runs = link.parent.children;
  const arrow = runs[runs.indexOf(link) + 1];
  assert.deepEqual([textOf(arrow), arrow.props.textDecorationLine], [' ↗', 'none'], 'the underline stops at the words');
});

test('ToPage: a page of the app keeps its words as its name, with no arrow', async () => {
  const link = (await renderExample('Link/Link', 'ToPage')).getByTestId('to-settings');
  assert.deepEqual([textOf(link), link.props.ariaLabel], ['privacy settings', undefined]);
});
