import { useElement, useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { Button } from '../Button/Button';
import { IconButton } from '../IconButton/IconButton';
import { TextInput } from './TextInput';

/** Bound to a View-local cell: no Logic round trip per keystroke. */
export function Bound() {
  const email = useLocal('');
  const invalid = email.value !== '' && !email.value.includes('@');
  return (
    <TextInput
      bind={email}
      label="Email"
      placeholder="you@example.com"
      type="email"
      autoComplete="email"
      autoCapitalize="none"
      enterKeyHint="next"
      description="We send the receipt here."
      status={invalid ? { type: 'error', message: 'Add the part after @, such as example.com.' } : undefined}
      required
      data-testid="email"
    />
  );
}

/** Controlled (`value` + `onChange`), with a start icon and a clear button the app names. For a search, use SearchField. */
export function Search() {
  const query = useLocal('');
  return (
    <TextInput
      value={query.value}
      onChange={next => query.set(next)}
      label="Search notes"
      labelHidden
      placeholder="Search notes"
      startIcon="search"
      enterKeyHint="search"
      hasClear
      clearLabel="Clear search"
      data-testid="search"
    />
  );
}

export function Disabled() {
  const code = useLocal('LX-2041');
  return <TextInput bind={code} label="Invite code" disabled disabledMessage="Codes are fixed once sent." data-testid="code" />;
}

/** The home tile. */
export function Specimen() {
  return <TextInput value="Ana Lima" onChange={unused} label="Name" labelHidden size="sm" className="w-28" />;
}

export function Plain() {
  const name = useLocal('');
  return <TextInput bind={name} label="Full name" placeholder="As it appears on your card" autoComplete="name" />;
}

export function Sizes() {
  const query = useLocal('');
  return (
    <view className="gap-3">
      <TextInput bind={query} label="Small" size="sm" placeholder="Filter" />
      <TextInput bind={query} label="Medium" placeholder="Filter" />
      <TextInput bind={query} label="Large" size="lg" placeholder="Filter" />
    </view>
  );
}

export function StateEmpty() {
  return <Held value="">{(city, set) => <TextInput value={city} onChange={set} label="City" placeholder="Lisbon" />}</Held>;
}

export function StateFilled() {
  return <Held value="Lisbon">{(city, set) => <TextInput value={city} onChange={set} label="City" />}</Held>;
}

export function StateInvalid() {
  return <Held value="ana@">{(email, set) => <TextInput value={email} onChange={set} label="Work email" status={/@./.test(email) ? undefined : { type: 'error', message: 'Add the domain.' }} />}</Held>;
}

export function StateDisabled() {
  return <TextInput value="LX-2041" onChange={unused} label="Code" disabled />;
}

/** Fixed text beside the value says its unit or its start, so the person types only what changes. */
export function Adornments() {
  const price = useLocal('24.00');
  const site = useLocal('');
  const weight = useLocal('');
  return (
    <view className="gap-4">
      <TextInput label="Price" bind={price} prefix="$" suffix="USD" inputMode="decimal" data-testid="price" />
      <TextInput label="Website" bind={site} prefix="https://" placeholder="example.com" autoCapitalize="none" data-testid="site" />
      <TextInput label="Weight" bind={weight} suffix="kg" inputMode="decimal" optionalLabel="optional" data-testid="weight" />
    </view>
  );
}

/** The app is checking what was typed; the field stays editable. */
export function Checking() {
  const handle = useLocal('ana');
  return <TextInput bind={handle} label="Username" prefix="@" description="Checking it is free." loading autoCapitalize="none" data-testid="handle" />;
}

/** A value to read and copy, not to change. */
export function ReadOnly() {
  return <TextInput value="C-204188" onChange={unused} label="Customer ID" description="Set when the account was opened." readOnly data-testid="iban" />;
}

/** Signing in: the password hides what is typed until its button shows it, and a failed sign-in moves focus back to it. */
export function SignIn() {
  const email = useLocal('ana@example.com');
  const password = useLocal('');
  const passwordField = useElement();
  const checked = useLocal('');
  const failed = useLocal(false);
  const signIn = () => {
    const ok = password.value.length >= 8;
    failed.set(!ok);
    if (!ok) passwordField.focus();
  };
  return (
    <view className="gap-4">
      <TextInput
        bind={email}
        label="Email"
        type="email"
        autoComplete="email"
        autoCapitalize="none"
        enterKeyHint="next"
        onBlur={() => checked.set(email.value)}
        status={checked.value !== '' && !checked.value.includes('@') ? { type: 'error', message: 'Add the part after @, such as example.com.' } : undefined}
        data-testid="sign-in-email"
      />
      <TextInput
        bind={password}
        ref={passwordField}
        label="Password"
        type="password"
        autoComplete="current-password"
        enterKeyHint="go"
        onSubmit={signIn}
        status={failed.value ? { type: 'error', message: 'Passwords here are at least 8 characters.' } : undefined}
        data-testid="password"
      />
      <Button label="Sign in" variant="primary" width="content" onClick={signIn} data-testid="sign-in" />
    </view>
  );
}

/** A link to share: read-only, with a copy button inside the box. */
export function ShareLink() {
  const copied = useLocal(false);
  return (
    <TextInput
      value="https://notes.example.com/s/q8Hk2"
      onChange={unused}
      label="Link"
      description={copied.value ? 'Copied.' : 'Anyone with the link can read the note.'}
      readOnly
      endContent={<IconButton icon="copy" label="Copy link" size="sm" variant="ghost" onClick={() => copied.set(true)} data-testid="copy-link" />}
      data-testid="share-link"
    />
  );
}

/** Renaming in place: Return or leaving the field keeps the new name, Escape keeps the old one. */
export function Rename() {
  const name = useLocal('Spring launch');
  const draft = useLocal<string | null>(null);
  const keep = () => { if (draft.value !== null && draft.value.trim() !== '') name.set(draft.value.trim()); draft.set(null); };
  if (draft.value === null) {
    return (
      <view className="flex-row items-center gap-2">
        <text className="text-body text-text" data-testid="rename-name">{name.value}</text>
        <Button label="Rename" size="sm" width="content" onClick={() => draft.set(name.value)} data-testid="rename-start" />
      </view>
    );
  }
  return (
    <TextInput
      value={draft.value}
      onChange={value => draft.set(value)}
      label="Project name"
      labelHidden
      autoFocus
      enterKeyHint="done"
      onSubmit={keep}
      onBlur={keep}
      onCancel={() => draft.set(null)}
      data-testid="rename-field"
    />
  );
}
