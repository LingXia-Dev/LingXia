import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from './harness.mjs';

// Each control, held by the caller (value and onChange, no bind), takes a ref on what a Tab reaches first.
const controls = {
  TextInput: ['<TextInput label="Name" value="" onChange={() => {}} ref={field} />', 'input'],
  TextArea: ['<TextArea label="Note" value="" onChange={() => {}} ref={field} />', 'textarea'],
  NumberInput: ['<NumberInput label="Guests" value={2} onChange={() => {}} decrementLabel="Less" incrementLabel="More" ref={field} />', 'input'],
  SearchField: ['<SearchField label="Search" value="" onChange={() => {}} ref={field} />', 'input'],
  Select: ['<Select label="Size" items={[{ value: "s", label: "Small" }]} value={null} onChange={() => {}} ref={field} />', 'select'],
  DateInput: ['<DateInput label="Day" value={null} onChange={() => {}} ref={field} />', 'input'],
  TimeInput: ['<TimeInput label="Time" value={null} onChange={() => {}} ref={field} />', 'input'],
  Checkbox: ['<Checkbox label="Agree" value={false} onChange={() => {}} ref={field} />', 'checkbox'],
  CheckboxList: ['<CheckboxList label="Days" items={[{ value: "mon", label: "Mon" }]} value={[]} onChange={() => {}} ref={field} />', 'checkbox'],
  RadioGroup: ['<RadioGroup label="Plan" items={[{ value: "a", label: "A" }, { value: "b", label: "B" }]} value="b" onChange={() => {}} ref={field} />', 'radiogroup'],
  SegmentedControl: ['<SegmentedControl label="View" items={[{ value: "a", label: "A" }]} value="a" onChange={() => {}} ref={field} />', 'radiogroup'],
  ToggleButton: ['<ToggleButton label="Bold" value={false} onChange={() => {}} ref={field} />', 'button'],
  CopyButton: ['<CopyButton text="x" ref={field} />', 'button'],
  DateRangeInput: ['<DateRangeInput label="Stay" value={{ start: null, end: null }} onChange={() => {}} ref={field} />', 'button'],
  FileInput: ['<FileInput label="Files" files={[]} onPick={() => {}} onRemove={() => {}} ref={field} />', 'button'],
  Composer: ['<Composer label="Message" value="" onChange={() => {}} onSubmit={() => {}} ref={field} />', 'textarea'],
};

for (const [name, [jsx, expected]] of Object.entries(controls)) {
  test(`${name}: ref.focus() asks focus for its ${expected}`, async () => {
    const screen = await renderPage(`
      import { useElement } from '@lingxia/view';
      import { ${name} } from '@liulidesign/core/${name}';
      export function render() {
        const field = useElement();
        return <page><button data-testid="go" onClick={() => field.focus()}>Go</button>${jsx}</page>;
      }`);
    screen.press(screen.getByTestId('go'));
    const asked = screen.queryAll(node => (node.props.focusRequest ?? 0) > 0);
    assert.equal(asked.length, 1);
    assert.equal(asked[0].props.role === 'radiogroup' ? 'radiogroup' : asked[0].tag, expected);
  });
}
