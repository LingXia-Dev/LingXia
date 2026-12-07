import { useLocal } from '@lingxia/view';
import { Button } from '../Button/Button';
import { Stepper, type StepperProps } from './Stepper';

const checkout = [
  { id: 'cart', label: 'Cart', description: 'Three items' },
  { id: 'address', label: 'Address', description: 'Where to deliver' },
  { id: 'payment', label: 'Payment', description: 'Card or transfer' },
  { id: 'review', label: 'Review', description: 'Check and place the order' },
];

/** A task in four steps: finished steps go back, the button moves on. */
export function Checkout() {
  const at = useLocal(1);
  return (
    <view className="gap-4">
      <Stepper label="Checkout steps" steps={checkout} bind={at} data-testid="checkout" />
      <Button label={at.value >= checkout.length - 1 ? 'Place order' : 'Continue'} variant="primary" onClick={() => at.set(Math.min(checkout.length, at.value + 1))} data-testid="continue" />
    </view>
  );
}

/** Across the top of a wide form: up to four short labels. */
export function Across() {
  return <Stepper label="Sign-up steps" orientation="horizontal" steps={[{ id: 'account', label: 'Account' }, { id: 'profile', label: 'Profile' }, { id: 'done', label: 'Done' }]} value={1} data-testid="across" />;
}

/** A payment the bank refused: that step is marked to fix, and the address, once sent to the courier, cannot be changed. */
export function NeedsAttention() {
  const at = useLocal(3);
  const steps = [
    { id: 'cart', label: 'Cart', description: 'Three items' },
    { id: 'address', label: 'Address', description: 'Sent to the courier', isDisabled: true },
    { id: 'payment', label: 'Payment', description: 'The bank declined the card', isInvalid: true },
    { id: 'review', label: 'Review', description: 'Check and place the order' },
  ];
  return <Stepper label="Checkout steps" steps={steps} bind={at} data-testid="attention" />;
}

/** A setup in a side panel: the team step may be skipped, and each step tells how long it takes. */
export function Setup() {
  const at = useLocal(1);
  const minutes = (count: number) => <text className="text-caption text-muted tabular-nums">{`${count} min`}</text>;
  const steps = [
    { id: 'account', label: 'Create the account', endContent: minutes(1) },
    { id: 'bank', label: 'Connect a bank', description: 'Read-only, to match payments', endContent: minutes(3) },
    { id: 'team', label: 'Invite the team', isOptional: true, endContent: minutes(2) },
    { id: 'invoice', label: 'Send a first invoice', endContent: minutes(2) },
  ];
  return <Stepper label="Setup steps" steps={steps} bind={at} data-testid="setup" />;
}

/** Four steps across a phone-width card: too narrow for four labels, so it reads as the step in progress and how far along. */
export function Narrow() {
  const at = useLocal(1);
  const steps = [
    { id: 'cart', label: 'Cart' },
    { id: 'address', label: 'Delivery address' },
    { id: 'gift', label: 'Gift wrap', isOptional: true },
    { id: 'payment', label: 'Payment' },
  ];
  return (
    <view className="max-w-80 gap-4">
      <Stepper label="Checkout steps" orientation="horizontal" steps={steps} bind={at} data-testid="narrow" />
      <Button label="Continue" onClick={() => at.set(Math.min(steps.length, at.value + 1))} data-testid="narrow-continue" />
    </view>
  );
}

/** The home tile. */
export function Specimen() {
  return <Stepper label="Steps" orientation="horizontal" steps={[{ id: 'a', label: 'One' }, { id: 'b', label: 'Two' }, { id: 'c', label: 'Three' }]} value={1} className="w-32" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { steps: checkout } satisfies Partial<StepperProps>;
}
