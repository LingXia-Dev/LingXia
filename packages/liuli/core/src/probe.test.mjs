import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { probe } from './testing/probe.mjs';

// Every example, and every overlay open, drawn with the theme's steps left as references: a pack moves all of it.
const playground = fileURLToPath(new URL('../../gallery/components/playground.generated.tsx', import.meta.url));
const overlays = ['ActionSheet', 'CommandPalette', 'Dialog', 'Menu', 'Popover', 'Tooltip'];
const opened = `import { PlaygroundSubject, playgroundEntries } from ${JSON.stringify(playground)};
export function render() {
  return <page><scroll>{playgroundEntries.filter(entry => ${JSON.stringify(overlays)}.includes(entry.name)).map(entry =>
    <view key={entry.name} data-testid={'probe:' + entry.name + '/open'}><PlaygroundSubject name={entry.name} props={{ ...entry.defaults, open: true }} set={() => {}} /></view>)}</scroll></page>;
}
`;
const found = await probe(fileURLToPath(new URL('..', import.meta.url)), { pages: [opened] });

/** Lengths an example passes in px, which no pack reaches by design. */
const appPoints = new Set([
  'Carousel/Rail: width=160',
  'ListDetail/Orders: width=360',
  'ListDetail/Workspace: width=280',
  'Split/DocumentSheetSplit: width=320',
  'Split/LiveStreamSplit: width=320',
  'Split/Resizable: width=360',
]);

// A theme must not move the 600 pt boundary where 240 and 360 fit.
const paneSizes = [
  'ListDetail/Orders',
  'ListDetail/Workspace',
  'Split/DocumentSheetSplit',
  'Split/LiveStreamSplit',
  'Split/Resizable',
].flatMap(example => [`${example}: flexBasis=360`, `${example}: minWidth=240`]);

/** Lengths measured from content or symbol geometry: sideways table column floors and QRCode logo cutouts derived from module count. */
const measured = line =>
  /^Table\/(Wide|Selectable|Totals|Loading)[A-Za-z]*: (width|insetInlineStart)=/.test(line) ||
  /^QRCode\/[A-Za-z]+: (width|height)=/.test(line);

/** Lengths Liuli cannot state in a step yet: the info button centered on a label's line mixes a space step and a type leading. */
const mixedScales = new Set(['Field/Info: marginBottom=-7', 'Field/Info: marginTop=-7']);

/** The slider element's own least width, which a pair of thumbs states on its group. */
const elementFloor = new Set(['Slider/Range: minWidth=120']);

test('pane bases and minimum widths stay fixed and other component lengths follow theme steps', () => {
  assert.deepEqual(found.lengths.filter(line => !appPoints.has(line) && !mixedScales.has(line) && !elementFloor.has(line) && !measured(line)), paneSizes);
});

test('every color drawn is a theme role', () => {
  assert.deepEqual(found.colors, []);
});

test('in high contrast every edge stands 3:1 off what it lies on', () => {
  assert.deepEqual(found.edges.map(({ example, edge, ratio }) => `${example}: ${edge}: ${ratio}`), []);
});
