import { useLocal, useView, type View } from '@lingxia/view';
import { Held, unused } from '../example';
import { Checkbox } from './Checkbox';

export function Basic() {
  const digest = useLocal(true);
  return <Checkbox bind={digest} label="Weekly digest" description="A summary of your notes every Monday." data-testid="digest" />;
}

/** Owned by the app: the checkbox reports, the app decides. */
export function Controlled() {
  const accepted = useLocal(false);
  return (
    <Checkbox
      value={accepted.value}
      onChange={next => accepted.set(next)}
      label="I accept the terms of service"
      required
      status={accepted.value ? undefined : { type: 'error', message: 'Accept the terms to create the account.' }}
      data-testid="terms"
    />
  );
}

export function Sizes() {
  const small = useLocal(false);
  const medium = useLocal(true);
  const large = useLocal(false);
  return (
    <view className="gap-2">
      <Checkbox bind={small} label="Small" size="sm" />
      <Checkbox bind={medium} label="Medium" />
      <Checkbox bind={large} label="Large" size="lg" />
    </view>
  );
}

/** The home tile. */
/** With an info button beside it, for what the label and help text cannot hold. */
export function WithInfo() {
  const sync = useLocal(true);
  const backup = useLocal(false);
  return (
    <view className="gap-4">
      <Checkbox bind={sync} label="Sync over mobile data" info={{ label: 'About mobile data', content: 'Notes and settings sync at once; photos wait for Wi-Fi.' }} data-testid="sync" />
      <Checkbox bind={backup} label="Back up originals" description="Full-size photos and videos, not the smaller copies." info={{ label: 'About originals', content: 'Originals take about four times the space.' }} data-testid="backup" />
    </view>
  );
}

export function Specimen() {
  return <Checkbox value onChange={unused} label="Remember me" size="sm" />;
}

export function StateOff() {
  return <Held value={false}>{(on, set) => <Checkbox value={on} onChange={set} label="Updates" />}</Held>;
}

export function StateOn() {
  return <Held value={true}>{(on, set) => <Checkbox value={on} onChange={set} label="Updates" />}</Held>;
}

export function StateInvalid() {
  return <Held value={false}>{(on, set) => <Checkbox value={on} onChange={set} label="Terms" status={on ? undefined : { type: 'error', message: 'Required.' }} />}</Held>;
}

export function StateReadOnly() {
  return <Checkbox value onChange={unused} label="Two-step sign-in" description="Set by your organization" readOnly data-testid="read-only-checked" />;
}

export function StateDisabled() {
  return <Checkbox value onChange={unused} label="Backups" disabled />;
}

/** Partly chosen: one box that stands for a set of which some are on. */
export function StateMixed() {
  return (
    // A press on a mixed box chooses the whole set; after that it is an ordinary checkbox.
    <Held value="mixed">
      {(state, set) => (
        <Checkbox
          value={state === 'on'}
          onChange={next => set(next ? 'on' : 'off')}
          indeterminate={state === 'mixed'}
          label="All folders"
          description={state === 'mixed' ? '3 of 8 chosen' : state === 'on' ? '8 of 8 chosen' : '0 of 8 chosen'}
          data-testid="mixed"
        />
      )}
    </Held>
  );
}

type Actions = { publish(): Promise<void> };

/** `changeAction` saves the change elsewhere: the box changes at once and is busy meanwhile; a failure changes it back and says so. */
export function Saved() {
  const { actions } = useView() as View<Actions>;
  const reminders = useLocal(false);
  const fail = useLocal(true);
  return (
    <view className="gap-4">
      <Checkbox label="Fail the request" bind={fail} data-testid="saved-fail" />
      <Checkbox
        label="Email me reminders"
        description="Saved to your account."
        bind={reminders}
        changeAction={async () => {
          await actions.publish();
          if (fail.value) throw Error('offline');
        }}
        data-testid="saved"
      />
    </view>
  );
}
