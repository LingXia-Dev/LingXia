// Type test, checked by `tsc`: a choice part takes its value type from `bind`, or from an `onChange`
// that names it, so its options and `onChange` carry the caller's union; else it is any string.
import type { Local } from '@lingxia/view';
import { commitChoice } from '../internal/commitChoice';
import { CheckboxList } from '../CheckboxList/CheckboxList';
import { RadioGroup } from '../RadioGroup/RadioGroup';
import { NumberInput } from '../NumberInput/NumberInput';
import { Select } from '../Select/Select';

type Plan = 'free' | 'pro';
declare const plan: Local<Plan | null>;
declare const required: Local<Plan>;
declare const amount: Local<number>;
declare const empty: Local<null>;
declare const plans: Local<readonly Plan[]>;
const items = [{ value: 'free', label: 'Free' }, { value: 'pro', label: 'Pro' }] as const;

export const inferred = [
  <Select label="Required" bind={required} items={items} />,
  <Select label="Optional" bind={plan} items={items} hasClear />,
  <Select label="Inferred" value={null} items={items} onChange={next => { const picked: Plan | null = next; void picked; }} />,
  <Select label="Plan" bind={plan} items={items} />,
  <RadioGroup label="Plan" bind={plan} items={items} />,
  <CheckboxList label="Plans" bind={plans} items={items} />,
  <Select label="Plan" value={plan.value} items={items} onChange={(next: Plan | null) => void next} />,
  <RadioGroup label="Plan" value={plan.value} items={items} onChange={(next: Plan) => void next} />,
  // A literal value does not narrow the type to itself.
  <RadioGroup label="Billing" value="monthly" items={[{ value: 'monthly', label: 'Monthly' }, { value: 'yearly', label: 'Yearly' }]} onChange={() => {}} />,
  // A plain string still works for options built at run time.
  <Select label="City" value={null as string | null} items={[{ value: 'x', label: 'X' }]} onChange={() => {}} />,
];

export const refused = [
  // @ts-expect-error clearing writes null
  <Select label="Plan" bind={required} items={items} hasClear />,
  // @ts-expect-error a number field can be cleared
  <NumberInput label="Amount" bind={amount} />,
  // @ts-expect-error a cell inferred from null cannot accept numbers
  <NumberInput label="Amount" bind={empty} />,
  // @ts-expect-error an option the bound union does not have
  <Select label="Plan" bind={plan} items={[{ value: 'team', label: 'Team' }]} />,
  // @ts-expect-error
  <RadioGroup label="Plan" bind={plan} items={[{ value: 'team', label: 'Team' }]} />,
  // @ts-expect-error
  <CheckboxList label="Plans" bind={plans} items={[{ value: 'team', label: 'Team' }]} />,
  // @ts-expect-error an onChange that names the union checks the options too
  <Select label="Plan" value={plan.value} items={[{ value: 'team', label: 'Team' }]} onChange={(next: Plan | null) => void next} />,
];

export function writeSelection(cell: Local<string> | Local<string | null>) {
  commitChoice(cell, 'free');
  // @ts-expect-error a string-only selection cannot clear the cell
  commitChoice(cell, null);
  // @ts-expect-error an arbitrary string cannot be written to an enum cell
  commitChoice(required, 'team');
}
