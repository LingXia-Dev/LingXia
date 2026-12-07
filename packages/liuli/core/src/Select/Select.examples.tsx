import { useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { Select, type SelectProps } from './Select';

const countries = [
  { value: 'de', label: 'Germany' },
  { value: 'fr', label: 'France' },
  { value: 'it', label: 'Italy' },
  { value: 'nl', label: 'Netherlands' },
  { value: 'es', label: 'Spain' },
];

/** A label, a placeholder until chosen, and help text. */
export function Country() {
  const country = useLocal<string | null>(null);
  return (
    <Select
      bind={country}
      label="Country"
      placeholder="Choose a country"
      description="Sets the currency and the tax on your invoices."
      items={countries}
      data-testid="country"
    />
  );
}

export function Sizes() {
  const zone = useLocal<string | null>('cet');
  const options = [{ value: 'cet', label: 'Central European Time' }, { value: 'utc', label: 'Coordinated Universal Time' }];
  return (
    <view className="gap-4">
      <Select bind={zone} label="Small" size="sm" items={options} />
      <Select bind={zone} label="Medium" items={options} />
      <Select bind={zone} label="Large" size="lg" items={options} />
    </view>
  );
}

/** Time zones under their regions; UTC stands before the groups. */
export function Grouped() {
  const zone = useLocal<string | null>('Europe/Berlin');
  return (
    <Select
      bind={zone}
      label="Time zone"
      items={[
        { value: 'UTC', label: 'Coordinated Universal Time' },
        { value: 'Europe/Berlin', label: 'Berlin', group: 'Europe' },
        { value: 'Europe/London', label: 'London', group: 'Europe' },
        { value: 'Europe/Paris', label: 'Paris', group: 'Europe' },
        { value: 'Asia/Shanghai', label: 'Shanghai', group: 'Asia' },
        { value: 'Asia/Tokyo', label: 'Tokyo', group: 'Asia' },
        { value: 'America/New_York', label: 'New York', group: 'Americas' },
      ]}
      data-testid="zone"
    />
  );
}

/** Required: an error after a send with nothing chosen, cleared by a choice. */
export function Required() {
  const role = useLocal<string | null>(null);
  const tried = useLocal(true);
  return (
    <Select
      bind={role}
      label="Role"
      isRequired
      placeholder="Choose a role"
      items={[{ value: 'viewer', label: 'Can view' }, { value: 'editor', label: 'Can edit' }, { value: 'owner', label: 'Owner', isDisabled: true }]}
      status={tried.value && role.value === null ? { type: 'error', message: 'Choose a role for the invite.' } : undefined}
      description="Only an owner can add another owner."
      data-testid="role"
    />
  );
}

const sorts = [{ value: 'edited', label: 'Last edited' }, { value: 'created', label: 'Date created' }, { value: 'title', label: 'Title' }];

export function StateEmpty() {
  return <Held value={null as string | null}>{(sort, set) => <Select value={sort} onChange={set} label="Sort by" placeholder="Choose" items={sorts} />}</Held>;
}

export function StateChosen() {
  return <Held value={'edited' as string | null}>{(sort, set) => <Select value={sort} onChange={set} label="Sort by" items={sorts} />}</Held>;
}

export function StateInvalid() {
  return <Held value={null as string | null}>{(sort, set) => <Select value={sort} onChange={set} label="Sort by" placeholder="Choose" items={sorts} status={sort === null ? { type: 'error', message: 'Choose one.' } : undefined} />}</Held>;
}

export function StateDisabled() {
  return <Select value="edited" onChange={unused} label="Sort by" items={sorts} isDisabled disabledMessage="Set by the folder." />;
}

/** The home tile. */
export function Specimen() {
  return <Select value="title" onChange={unused} label="Sort by" isLabelHidden size="sm" items={sorts} className="w-32 max-w-full" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { items: countries } satisfies Partial<SelectProps>;
}
