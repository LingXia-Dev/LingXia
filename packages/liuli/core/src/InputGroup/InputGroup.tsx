import { cx, type Child, type JSX } from '@lingxia/view';
import { ButtonGroupContext } from '../internal/buttonGroup';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps, type FieldSize } from '../Field/Field';
import { dataOf } from '../internal/data';
import { dataDirection } from '../internal/direction';
import { JoinedContext, joinedCorners, joinedPlace, useJoined, type JoinedEdge } from '../internal/joined';
import { inputGroupRecipe as r } from './InputGroup.recipe';

/** The label, help and status of a field, for the group as a whole: "Website", "Price". Each control keeps its own name. */
export interface InputGroupProps extends Pick<FieldOwnProps, 'label' | 'labelHidden' | 'description' | 'status' | 'required' | 'hasRequiredMark' | 'optionalLabel' | 'info' | 'disabled' | 'disabledMessage'> {
  /** TextInput, Select, Button, IconButton and InputGroupText elements, in reading order. */
  children: Child;
  /** The size of every control that sets none. By default `md`, or `sm` where the screen is compact. */
  size?: FieldSize;
  className?: string;
  'data-testid'?: string;
}

/** Flattens `children` into its elements, through arrays, leaving out empty slots. */
function elements(children: unknown): unknown[] {
  if (Array.isArray(children)) return children.flatMap(elements);
  return children === null || children === undefined || typeof children === 'boolean' ? [] : [children];
}

const edgeAt = (index: number, count: number): JoinedEdge => (count === 1 ? 'only' : index === 0 ? 'start' : index === count - 1 ? 'end' : 'middle');

/** Controls that enter one value together, joined edge to edge: a field with a unit, a scheme, a currency or an action. */
export function InputGroup({ label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled = false, disabledMessage, children, size: ownSize, className, 'data-testid': testId, ...attributes }: InputGroupProps) {
  const size = useControlSize(ownSize);
  const items = elements(children);
  return (
    <Field label={label} labelHidden={labelHidden} description={description} status={status} required={required} hasRequiredMark={hasRequiredMark} optionalLabel={optionalLabel} info={info} disabled={disabled} disabledMessage={disabledMessage} size={size} className={className}>
      {control => (
        <ButtonGroupContext.Provider value={{ attached: true, size, variant: 'secondary', disabled, fieldEdge: true }}>
          {/* Named by the label and described by the help and status, once, as a group; the controls keep their own names. */}
          <view role="group" aria-label={control['aria-label']} aria-describedby={control['aria-describedby']} data-testid={testId} {...dataOf(attributes)} className={r.root.base}>
            {items.map((item, index) => <JoinedContext.Provider key={String(index)} value={{ edge: edgeAt(index, items.length), size, status: status?.type, disabled }}>{item as JSX.Element}</JoinedContext.Provider>)}
          </view>
        </ButtonGroupContext.Provider>
      )}
    </Field>
  );
}

export interface InputGroupTextProps {
  /** The fixed text: "https://", "@example.com", "kg". It is read with the field beside it. */
  children: string;
  size?: FieldSize;
  className?: string;
  'data-testid'?: string;
}

/** Fixed text joined to a field in an InputGroup. */
export function InputGroupText({ children, size: ownSize, className, 'data-testid': testId }: InputGroupTextProps) {
  const group = useJoined();
  const size = useControlSize(ownSize ?? group?.size);
  const edge = group?.edge ?? 'only';
  const disabled = group?.disabled === true;
  return (
    <view data-testid={testId} className={cx(r.text.base, r.text.size[size], edge === 'only' ? r.text.alone : joinedCorners[edge], joinedPlace[edge], className)}>
      <text dir={dataDirection(children)} className={cx(r.textLabel.base, r.textLabel.size[size], disabled && r.textLabel.disabled)}>{children}</text>
    </view>
  );
}
