import { useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { NumberInput } from './NumberInput';

/** A count people nudge more often than they type. */
export function Guests() {
  const guests = useLocal<number | null>(2);
  return (
    <NumberInput
      label="Guests"
      description="Up to 12 at one table."
      bind={guests}
      min={1}
      max={12}
      decimals={0}
      decrementLabel="Fewer guests"
      incrementLabel="More guests"
      data-testid="guests"
    />
  );
}

/** A unit after the number, and steps of a tenth. */
export function Weight() {
  const weight = useLocal<number | null>(71.5);
  return (
    <NumberInput label="Weight" bind={weight} min={0} step={0.1} suffix="kg" decrementLabel="Lighter" incrementLabel="Heavier" data-testid="weight" />
  );
}

/** A number people type: a price, with its currency, and no steppers. */
export function Price() {
  const price = useLocal<number | null>(null);
  return (
    <NumberInput
      label="Price"
      bind={price}
      min={0}
      step={0.01}
      decimals={2}
      prefix="$"
      placeholder="0.00"
      hasSteppers={false}
      optionalLabel="optional"
      decrementLabel="Lower"
      incrementLabel="Higher"
      data-testid="price"
    />
  );
}

/** Money shown with its cents and grouping once the field is left, and checked then, not while it is typed. */
export function Budget() {
  const amount = useLocal<number | null>(1250);
  const checked = useLocal<number | null>(1250);
  const isOver = checked.value !== null && checked.value > 2000;
  return (
    <NumberInput
      label="Monthly budget"
      bind={amount}
      min={0}
      step={0.01}
      decimals={2}
      prefix="$"
      format={{ minimumFractionDigits: 2, maximumFractionDigits: 2 }}
      hasSteppers={false}
      onBlur={() => checked.set(amount.value)}
      status={isOver ? { type: 'warning', message: 'More than last month\'s spending, $2,000.00.' } : undefined}
      data-testid="budget"
    />
  );
}

export function Sizes() {
  const value = useLocal<number | null>(4);
  return (
    <view className="gap-3">
      <NumberInput label="Small" size="sm" bind={value} decrementLabel="Less" incrementLabel="More" data-testid="small" />
      <NumberInput label="Medium" bind={value} decrementLabel="Less" incrementLabel="More" />
      <NumberInput label="Large" size="lg" bind={value} decrementLabel="Less" incrementLabel="More" data-testid="large" />
    </view>
  );
}

export function StateEmpty() {
  return <Held value={null as number | null}>{(quantity, set) => <NumberInput label="Quantity" value={quantity} onChange={set} min={0} placeholder="0" decrementLabel="Less" incrementLabel="More" />}</Held>;
}

export function StateAtMinimum() {
  return <Held value={1 as number | null}>{(quantity, set) => <NumberInput label="Quantity" value={quantity} onChange={set} min={1} max={9} decrementLabel="Less" incrementLabel="More" data-testid="at-minimum" />}</Held>;
}

export function StateInvalid() {
  return (
    <Held value={14 as number | null}>
      {(quantity, set) => (
        <NumberInput
          label="Quantity"
          value={quantity}
          onChange={set}
          status={quantity !== null && quantity > 9 ? { type: 'error', message: 'Only 9 left in stock.' } : undefined}
          decrementLabel="Less"
          incrementLabel="More"
          data-testid="invalid"
        />
      )}
    </Held>
  );
}

export function StateDisabled() {
  return <NumberInput label="Quantity" value={3} onChange={unused} isDisabled decrementLabel="Less" incrementLabel="More" data-testid="disabled" />;
}

/** The home tile. */
export function Specimen() {
  return <NumberInput label="Guests" isLabelHidden value={2} onChange={unused} size="sm" decrementLabel="Fewer" incrementLabel="More" className="w-32" />;
}
