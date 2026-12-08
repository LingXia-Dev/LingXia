import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { MultiSelect, type MultiSelectProps } from './MultiSelect';

const labels = [
  { value: 'travel', label: 'Travel' },
  { value: 'work', label: 'Work' },
  { value: 'recipes', label: 'Recipes' },
  { value: 'garden', label: 'Garden' },
  { value: 'money', label: 'Money' },
  { value: 'archive', label: 'Archive', isDisabled: true },
];

/** Labels for a note: the chosen ones are tokens in the field, the list opens from its end. */
export function Labels() {
  const chosen = useLocal<readonly string[]>(['travel', 'recipes']);
  return (
    <MultiSelect
      bind={chosen}
      label="Labels"
      items={labels}
      addLabel="Add a label"
      description="A note can carry several."
      data-testid="labels"
    />
  );
}

/** Nothing chosen yet, on a required field after a failed send. */
export function Empty() {
  const chosen = useLocal<readonly string[]>([]);
  return (
    <MultiSelect
      bind={chosen}
      label="Share with teams"
      items={[{ value: 'design', label: 'Design' }, { value: 'eng', label: 'Engineering' }, { value: 'support', label: 'Support' }]}
      placeholder="No teams yet"
      addLabel="Add a team"
      isRequired
      status={chosen.value.length === 0 ? { type: 'error', message: 'Choose at least one team.' } : undefined}
      data-testid="teams"
    />
  );
}

export function StateDisabled() {
  return <MultiSelect value={['travel']} onChange={unused} label="Labels" items={labels} addLabel="Add a label" isDisabled disabledMessage="Labels are set by the owner." />;
}

/** The home tile. */
export function Specimen() {
  return <MultiSelect value={['travel']} onChange={unused} label="Labels" isLabelHidden items={labels} addLabel="Add a label" className="w-36" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    value: ['travel', 'recipes'],
    items: labels,
    removeLabel: (name: string) => `Remove ${name}`,
  } satisfies Partial<MultiSelectProps>;
}

/** Channels with an icon and a second line each in the list; the tokens keep only the name. */
export function WithIconsAndDescriptions() {
  const chosen = useLocal<readonly string[]>(['mail']);
  return (
    <MultiSelect
      bind={chosen}
      label="Notify by"
      items={[
        { value: 'mail', label: 'Email', description: 'A summary each morning', icon: 'mail' },
        { value: 'push', label: 'Push', description: 'As it happens', icon: 'notifications' },
        { value: 'sms', label: 'Text message', description: 'Urgent only', icon: 'phone' },
      ]}
      addLabel="Add a channel"
      data-testid="channels"
    />
  );
}

/** A long list: searched by name, chosen all at once, and past three tokens the rest counted. */
export function Team() {
  const people = [
    { value: 'ana', label: 'Ana Lima' }, { value: 'ben', label: 'Ben Ortiz' }, { value: 'chen', label: 'Chen Wei' },
    { value: 'dara', label: 'Dara Singh' }, { value: 'eli', label: 'Eli Novak' }, { value: 'fay', label: 'Fay Adams' },
    { value: 'gus', label: 'Gus Moreau' }, { value: 'hana', label: 'Hana Ito' },
  ];
  const chosen = useLocal<readonly string[]>(['ana', 'chen', 'eli', 'gus', 'hana']);
  return (
    <MultiSelect
      bind={chosen}
      label="Reviewers"
      items={people}
      addLabel="Add a reviewer"
      hasSearch
      hasSelectAll
      maxTokens={3}
      data-testid="team"
    />
  );
}
