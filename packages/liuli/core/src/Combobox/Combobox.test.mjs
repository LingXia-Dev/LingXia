import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing';
import { described, renderExample, renderPage, isSpinner } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const fine = { env: { pointer: 'fine' } };
const options = screen => screen.queryAll(node => node.props.role === 'option');
const labels = screen => options(screen).map(option => textOf(option.children[0].children[0]));
const panel = (screen, id) => screen.queryAll(node => node.testId === `${id}-panel`);

test('Country: the field is a button named by its label, with the placeholder until something is chosen', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Country');
  const field = screen.getByTestId('country');
  assert.equal(field.tag, 'button');
  assert.equal(field.props.ariaLabel, 'Country');
  assert.equal(field.props.ariaExpanded, 0);
  assert.equal(textOf(field), 'Choose a country');
  assert.equal(field.children[0].props.color, 'text-muted', 'the placeholder is muted');
  assert.deepEqual(described(screen, field), ['Choose a country']);
  assert.equal(panel(screen, 'country').length, 0, 'closed, nothing of the panel is rendered');
});

// The scrim fades in from nothing and back out to it on the panel's own timing.
const presence = node => { const { durationMs, easing } = wire(node.props.transition); return { durationMs, easing, enters: node.props.stateStyles?.starting !== undefined, leaves: node.props.stateStyles?.exit !== undefined }; };
const timing = node => { const { durationMs, easing } = wire(node.props.transition); return { durationMs, easing, enters: true, leaves: true }; };

test('Country, on touch: the scrim arrives and leaves with the sheet, on its timing', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Country');
  screen.press(screen.getByTestId('country'));
  assert.deepEqual(presence(screen.getByTestId('country-panel-backdrop')), timing(panel(screen, 'country')[0]));
});

test('Country, on touch: a sheet titled by the label; typing narrows the list; an option chooses and closes', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Country');
  screen.press(screen.getByTestId('country'));
  assert.equal(screen.getByTestId('country').props.ariaExpanded, 1);
  const [sheet] = panel(screen, 'country');
  assert.equal(sheet.props.ariaLabel, 'Country');
  assert.equal(screen.queryAll(node => node.props.role === 'heading').map(textOf).includes('Country'), true);
  assert.equal(options(screen).length, 29);
  const list = screen.queryAll(node => node.props.role === 'listbox')[0];
  assert.equal(list.props.ariaLabel, 'Country');
  const search = screen.getByTestId('country-search');
  assert.equal(search.props.ariaLabel, 'Search countries');
  assert.equal(search.props.autoFocus, 0, 'on touch the keyboard waits for a tap on the search field');

  screen.type(search, 'ni');
  assert.deepEqual(labels(screen), ['Nigeria', 'United Kingdom', 'United States'], 'any part of the label, whatever its case');
  screen.type(screen.getByTestId('country-search'), 'in');
  assert.deepEqual(labels(screen), ['India', 'Indonesia', 'Argentina', 'China', 'Spain', 'United Kingdom'], 'a label that starts with it comes first');
  screen.type(screen.getByTestId('country-search'), 'k');
  assert.deepEqual(labels(screen), ['Kenya', 'South Korea', 'United Kingdom', 'Türkiye'], 'then the start of a later word, then inside a word');
  screen.type(screen.getByTestId('country-search'), 'zz');
  assert.equal(options(screen).length, 0);
  const empty = screen.getByText('No country matches');
  assert.equal(empty.props.role, 'status');
  screen.type(screen.getByTestId('country-search'), 'ken');
  screen.press(screen.getByTestId('country-kenya'));
  assert.equal(panel(screen, 'country').length, 0);
  assert.equal(textOf(screen.getByTestId('country')), 'Kenya');
  assert.deepEqual(described(screen, screen.getByTestId('country')), ['Kenya'], 'the choice is read after the name');

  screen.press(screen.getByTestId('country'));
  assert.equal(options(screen).length, 29, 'what was typed is forgotten when it closes');
  const chosen = screen.getByTestId('country-kenya');
  assert.equal(chosen.props.ariaSelected, 1);
  assert.equal(chosen.children.filter(child => child.tag === 'vector').length, 1, 'a tick on the chosen option');
  assert.equal(screen.getByTestId('country-norway').props.ariaSelected, 0);
  screen.press(screen.getByTestId('country-close'));
  assert.equal(panel(screen, 'country').length, 0);
  assert.equal(textOf(screen.getByTestId('country')), 'Kenya', 'closing keeps the choice');
});

const active = (screen, id) => {
  const field = screen.getByTestId(id);
  const option = screen.queryAll(node => node.props.elementId !== undefined && node.props.elementId === field.props.ariaActiveDescendant)[0];
  return option ? textOf(option.children[0].children[0]) : null;
};

test('Country, with a mouse: the field is the editor; focus opens every option under it, anchored to the box and as wide', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Country', fine);
  const field = () => screen.getByTestId('country');
  assert.equal(field().tag, 'input');
  assert.deepEqual([field().props.role, field().props.ariaLabel, field().props.ariaExpanded, field().props.placeholder], ['combobox', 'Country', 0, 'Choose a country']);
  assert.equal(panel(screen, 'country').length, 0, 'closed, nothing of the list is rendered');
  screen.focus(field());
  const [popover] = panel(screen, 'country');
  assert.equal(popover.props.anchorTo, field().parent.props.anchorName, 'it hangs from the box, not from a button');
  assert.equal(field().props.ariaExpanded, 1);
  assert.equal(options(screen).length, 29);
  assert.equal(screen.queryAll(node => node.props.role === 'heading').length, 0, 'no sheet, no search field of its own');
  screen.layout(field().parent, { width: 318, height: 38 });
  assert.equal(panel(screen, 'country')[0].props.width, 344, 'the box with its padding and borders');
});

test('Country, with a keyboard: typing narrows, the arrows move an active option the text points at, Return chooses it', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Country', fine);
  const field = () => screen.getByTestId('country');
  const key = name => screen.key(field(), name);
  screen.focus(field());
  screen.type(field(), 'ni');
  assert.deepEqual(labels(screen), ['Nigeria', 'United Kingdom', 'United States']);
  assert.equal(active(screen, 'country'), null, 'nothing is active until an arrow moves');
  key('ArrowDown');
  assert.equal(active(screen, 'country'), 'Nigeria');
  key('ArrowDown');
  key('ArrowDown');
  key('ArrowDown');
  assert.equal(active(screen, 'country'), 'United States', 'it stops at the last');
  key('Home');
  assert.equal(active(screen, 'country'), 'Nigeria');
  key('End');
  key('ArrowUp');
  assert.equal(active(screen, 'country'), 'United Kingdom');
  const lit = screen.getByTestId('country-united-kingdom');
  assert.equal(lit.props.background, 'text/8', 'the active option is washed');
  key('Enter');
  assert.equal(field().props.inputValue, 'United Kingdom');
  assert.equal(panel(screen, 'country').length, 0);

  screen.type(field(), 'por');
  key('Enter');
  assert.equal(field().props.inputValue, 'Portugal', 'with nothing active, Return takes the first match of what was typed');
  key('ArrowDown');
  assert.equal(options(screen).length, 29, 'Down opens the whole list again');
  assert.equal(active(screen, 'country'), 'Portugal', 'on the chosen option');
  key('Escape');
  assert.equal(panel(screen, 'country').length, 0);
  assert.equal(field().props.inputValue, 'Portugal', 'Escape keeps the choice');
  assert.equal(field().props.keyMap.includes('Escape'), false, 'closed, Escape and Home and End are the page\'s and the text\'s again');
});

test('Country, with a mouse: a click chooses; leaving drops what was typed, and leaving it empty clears the choice', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Country', fine);
  const field = () => screen.getByTestId('country');
  screen.focus(field());
  screen.press(screen.getByTestId('country-kenya'));
  assert.equal(field().props.inputValue, 'Kenya');
  assert.equal(panel(screen, 'country').length, 0);
  screen.type(field(), 'zz');
  assert.equal(screen.getByText('No country matches').props.role, 'status');
  screen.blur(field());
  assert.equal(field().props.inputValue, 'Kenya', 'what was typed and not chosen is dropped');
  assert.equal(panel(screen, 'country').length, 0);
  screen.focus(field());
  screen.type(field(), '');
  screen.blur(field());
  assert.equal(field().props.inputValue, '', 'the choice is cleared');
});

test('Assignee: the help text follows the choice in the description; a second line per option; a disabled option cannot be chosen', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Assignee');
  assert.deepEqual(described(screen, screen.getByTestId('assignee')), ['Ben Okafor', 'They are notified when the task changes.']);
  screen.press(screen.getByTestId('assignee'));
  const dev = screen.getByTestId('assignee-dev');
  assert.equal(textOf(dev), 'Dev PatelOn leave until June');
  assert.equal(dev.props.onClick, undefined);
  screen.type(screen.getByTestId('assignee-search'), 'dev');
  screen.submit(screen.getByTestId('assignee-search'));
  assert.equal(textOf(screen.getByTestId('assignee')), 'Ben Okafor', 'Return skips an option that cannot be chosen');
});

test('OwnMatching: with onQueryChange the list shows the options the app passes', async () => {
  const screen = await renderExample('Combobox/Combobox', 'OwnMatching');
  screen.press(screen.getByTestId('airport'));
  screen.type(screen.getByTestId('airport-search'), 'lgw');
  assert.deepEqual(options(screen).map(textOf), ['LondonLGW · Gatwick'], 'a code finds its airport, which the label alone would not');
  screen.press(screen.getByTestId('airport-LGW'));
  assert.equal(textOf(screen.getByTestId('airport')), 'London');
});

test('a long list shows fifty options and says there are more; loading shows a spinner in place of the list', async () => {
  const page = props => `
    import { Combobox } from '@liulidesign/core/Combobox';
    const options = Array.from({ length: 120 }, (_, index) => ({ value: String(index), label: 'Item ' + index }));
    export function render() { return <page><Combobox label="Item" value={null} onChange={() => {}} items={options} searchLabel="Search" noMatchesLabel="None" data-testid="item" ${props} /></page>; }
  `;
  const screen = await renderPage(page('moreLabel="Keep typing to see more"'));
  screen.press(screen.getByTestId('item'));
  assert.equal(options(screen).length, 50);
  screen.getByText('Keep typing to see more');
  screen.type(screen.getByTestId('item-search'), 'item 11');
  assert.equal(options(screen).length, 11);
  assert.equal(screen.queryAll(node => node.text === 'Keep typing to see more').length, 0);
  const loading = await renderPage(page('isLoading'));
  loading.press(loading.getByTestId('item'));
  assert.equal(options(loading).length, 0);
  assert.equal(loading.queryAll(node => node.text === 'None').length, 0);
  assert.equal(loading.queryAll(isSpinner).length, 1);
});

test('states: the sizes; an error is read after the choice and marks the edge; disabled takes no press', async () => {
  const sizes = await renderExample('Combobox/Combobox', 'Sizes');
  assert.deepEqual([sizes.getByTestId('small').props.minHeight, sizes.getByTestId('large').props.minHeight], [32, 48]);
  const invalid = await renderExample('Combobox/Combobox', 'StateInvalid');
  const field = invalid.getByTestId('invalid');
  assert.equal(field.props.borderColor, 'danger');
  assert.deepEqual(described(invalid, field), ['Choose a country', 'Choose where to ship to.']);
  const disabled = (await renderExample('Combobox/Combobox', 'StateDisabled')).getByTestId('disabled');
  assert.equal(disabled.props.onClick, undefined);
  assert.equal(textOf(disabled), 'Kenya');
});

test('Shipping: the chosen value is what the form saves', async () => {
  const screen = await renderExample('Combobox/Combobox', 'Shipping');
  screen.press(screen.getByTestId('ship-to'));
  screen.type(screen.getByTestId('ship-to-search'), 'swe');
  screen.press(screen.getByTestId('ship-to-sweden'));
  screen.press(screen.getByTestId('save-address'));
  assert.equal(textOf(screen.getByTestId('saved')), 'Saved: sweden');
});

test('Clearable: a clear button named "Clear Country" empties the field, and is gone once it is empty', async () => {
  for (const env of [{}, { env: { pointer: 'fine' } }]) {
    const screen = await renderExample('Combobox/Combobox', 'Clearable', env);
    const clear = screen.getByTestId('clearable-clear');
    assert.equal(clear.props.ariaLabel, 'Clear Country');
    screen.press(clear);
    assert.equal(screen.queryAll(node => node.testId === 'clearable-clear').length, 0, 'gone once empty');
  }
});

test('with a keyboard, no option that can be chosen leaves nothing active; Down never lands on a disabled choice', async () => {
  const page = items => `
    import { Combobox } from '@liulidesign/core/Combobox';
    export function render() { return <page><Combobox label="Plan" value="a" onChange={() => {}} items={${items}} searchLabel="Search" noMatchesLabel="None" data-testid="plan" /></page>; }
  `;
  const none = await renderPage(page(`[{ value: 'a', label: 'Alpha', isDisabled: true }, { value: 'b', label: 'Beta', isDisabled: true }]`), fine);
  const field = () => none.getByTestId('plan');
  none.focus(field());
  for (const name of ['ArrowDown', 'End', 'ArrowUp', 'Home']) {
    none.key(field(), name);
    assert.equal(field().props.ariaActiveDescendant, undefined, `${name} points at no option`);
  }
  const some = await renderPage(page(`[{ value: 'a', label: 'Alpha', isDisabled: true }, { value: 'b', label: 'Beta' }]`), fine);
  some.focus(some.getByTestId('plan'));
  some.key(some.getByTestId('plan'), 'Escape');
  some.key(some.getByTestId('plan'), 'ArrowDown');
  assert.equal(active(some, 'plan'), 'Beta', 'the disabled choice is passed over');
});

test('with a keyboard, the editor carries the field\'s data-* props', async () => {
  const screen = await renderPage(`
    import { Combobox } from '@liulidesign/core/Combobox';
    export function render() { return <page><Combobox label="City" value={null} onChange={() => {}} items={[{ value: 'a', label: 'Arles' }]} data-testid="city" data-field="city" /></page>; }`, fine);
  assert.equal(screen.getByTestId('city').tag, 'input');
  assert.deepEqual(wire(screen.getByTestId('city').props.dataAttributes), { field: 'city' });
});

test('onBlur: the app hears the person leave, from the editor with a keyboard and from the sheet with a finger', async () => {
  const page = `
    import { useLocal } from '@lingxia/view';
    import { Combobox } from '@liulidesign/core/Combobox';
    const items = [{ value: 'ke', label: 'Kenya' }, { value: 'pt', label: 'Portugal' }];
    export function render() {
      const choice = useLocal<string | null>(null);
      const left = useLocal(0);
      return <page>
        <Combobox label="Country" items={items} bind={choice} onBlur={() => left.set(left.value + 1)} data-testid="country" />
        <text data-testid="left">{String(left.value)}</text>
      </page>;
    }
  `;
  const left = screen => textOf(screen.getByTestId('left'));
  const keyboard = await renderPage(page, fine);
  keyboard.focus(keyboard.getByTestId('country'));
  assert.equal(left(keyboard), '0');
  keyboard.blur(keyboard.getByTestId('country'));
  assert.equal(left(keyboard), '1');
  const finger = await renderPage(page);
  finger.press(finger.getByTestId('country'));
  finger.press(finger.getByTestId('country-pt'));
  assert.equal(left(finger), '1', 'choosing closes the sheet');
  finger.press(finger.getByTestId('country'));
  finger.escape();
  assert.equal(left(finger), '2', 'and so does leaving it');
});

test('OwnMatching: the query the sheet forgets on closing is reported as empty, so the next opening lists every option', async () => {
  const screen = await renderExample('Combobox/Combobox', 'OwnMatching');
  screen.press(screen.getByTestId('airport'));
  const all = options(screen).length;
  screen.type(screen.getByTestId('airport-search'), 'lgw');
  assert.equal(options(screen).length, 1);
  screen.press(screen.getByTestId('airport-LGW'));
  screen.press(screen.getByTestId('airport'));
  assert.equal(options(screen).length, all);
});

test('OwnMatching with a keyboard: closing the list with Escape reports the query as empty', async () => {
  const screen = await renderExample('Combobox/Combobox', 'OwnMatching', fine);
  screen.focus(screen.getByTestId('airport'));
  const all = options(screen).length;
  screen.type(screen.getByTestId('airport'), 'lgw');
  assert.equal(options(screen).length, 1);
  screen.key(screen.getByTestId('airport'), 'Escape');
  screen.blur(screen.getByTestId('airport'));
  screen.focus(screen.getByTestId('airport'));
  assert.equal(options(screen).length, all);
});

test('onBlur with a keyboard: a pick keeps focus and says nothing; leaving with the text emptied clears the choice and says it once', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Combobox } from '@liulidesign/core/Combobox';
    const items = [{ value: 'ke', label: 'Kenya' }, { value: 'pt', label: 'Portugal' }];
    export function render() {
      const choice = useLocal<string | null>(null);
      const left = useLocal(0);
      return <page>
        <Combobox label="Country" items={items} bind={choice} onBlur={() => left.set(left.value + 1)} data-testid="country" />
        <text data-testid="left">{String(left.value)}</text><text data-testid="choice">{String(choice.value)}</text>
      </page>;
    }
  `, fine);
  const field = () => screen.getByTestId('country');
  screen.focus(field());
  screen.press(screen.getByTestId('country-pt'));
  assert.deepEqual([textOf(screen.getByTestId('choice')), textOf(screen.getByTestId('left'))], ['pt', '0']);
  screen.type(field(), '');
  screen.blur(field());
  assert.deepEqual([textOf(screen.getByTestId('choice')), textOf(screen.getByTestId('left'))], ['null', '1']);
});
