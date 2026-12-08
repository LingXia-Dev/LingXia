import { useLocal } from '@lingxia/view';
import { Said, unused } from '../example';
import { Button } from '../Button/Button';
import { Select } from '../Select/Select';
import { TextArea } from '../TextArea/TextArea';
import { TextInput } from '../TextInput/TextInput';
import { FormLayout, FormSpan, type FormLayoutProps } from './FormLayout';

const countries = [{ value: 'pt', label: 'Portugal' }, { value: 'es', label: 'Spain' }, { value: 'fr', label: 'France' }];

/** A delivery address: one column on a phone, two where there is room; the street and the notes take a whole line. Every field is needed but the notes, so the form marks the optional one instead of six asterisks. */
export function Address() {
  const first = useLocal('Ana');
  const last = useLocal('Lima');
  const street = useLocal('');
  const city = useLocal('');
  const post = useLocal('');
  const country = useLocal<string | null>('pt');
  const notes = useLocal('');
  return (
    <Said>
      {say => (
        <FormLayout
          columns={2}
          marks="optional"
          actions={<><Button label="Cancel" onClick={() => say('Cancelled')} /><Button label="Save address" variant="primary" onClick={() => say('Saved the address')} /></>}
          data-testid="address"
        >
          <TextInput label="First name" bind={first} autoComplete="given-name" isRequired />
          <TextInput label="Last name" bind={last} autoComplete="family-name" isRequired />
          <FormSpan><TextInput label="Street and number" bind={street} isRequired data-testid="street" /></FormSpan>
          <TextInput label="City" bind={city} isRequired />
          <TextInput label="Postcode" bind={post} isRequired />
          <Select label="Country" bind={country} items={countries} isRequired />
          <FormSpan><TextArea label="Notes for the courier" bind={notes} /></FormSpan>
        </FormLayout>
      )}
    </Said>
  );
}

/** A profile where little is needed: the one required field carries the mark, and nothing says optional. */
export function Profile() {
  const name = useLocal('');
  const site = useLocal('');
  const about = useLocal('');
  return (
    <Said>
      {say => (
        <FormLayout actions={<Button label="Save profile" variant="primary" onClick={() => say('Saved the profile')} />} data-testid="profile">
          <TextInput label="Display name" bind={name} isRequired data-testid="display-name" />
          <TextInput label="Website" bind={site} placeholder="example.com" />
          <TextArea label="About you" bind={about} />
        </FormLayout>
      )}
    </Said>
  );
}

/** Settings on a wide screen: each label beside its control, so the controls line up; on a phone, labels go above. */
export function Settings() {
  const name = useLocal('Ana Lima');
  const email = useLocal('ana@example.com');
  const language = useLocal<string | null>('pt');
  const signature = useLocal('');
  return (
    <FormLayout labels="beside" actions={<Button label="Save settings" variant="primary" onClick={unused} />} data-testid="settings">
      <TextInput label="Name" bind={name} />
      <TextInput label="Email" bind={email} description="Where receipts and sign-in codes go." data-testid="settings-email" />
      <Select label="Language" bind={language} items={[{ value: 'pt', label: 'Português' }, { value: 'es', label: 'Español' }, { value: 'fr', label: 'Français' }]} />
      <TextArea label="Signature" bind={signature} optionalLabel="optional" />
    </FormLayout>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <FormLayout className="w-32">
      <view className="h-6 rounded-control border border-line-strong" />
      <view className="h-6 rounded-control border border-line-strong" />
    </FormLayout>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    columns: 2,
    children: [
      <TextInput key="first" label="First name" autoComplete="given-name" value="" onChange={unused} />,
      <TextInput key="last" label="Last name" autoComplete="family-name" value="" onChange={unused} />,
      <FormSpan key="street"><TextInput label="Street and number" value="" onChange={unused} /></FormSpan>,
    ],
    actions: (
      <>
        <Button label="Cancel" onClick={unused} />
        <Button label="Save address" variant="primary" onClick={unused} />
      </>
    ),
  } satisfies Partial<FormLayoutProps>;
}
