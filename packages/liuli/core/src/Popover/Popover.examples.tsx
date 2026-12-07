import { useElement, useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Button } from '../Button/Button';
import { Slider } from '../Slider/Slider';
import { Switch } from '../Switch/Switch';
import { TextInput } from '../TextInput/TextInput';
import { popoverRecipe } from './Popover.recipe';
import { Popover, type PopoverProps } from './Popover';
import { Link } from '../Link/Link';
import { Avatar } from '../Avatar/Avatar';
import { StatusDot } from '../StatusDot/StatusDot';

/** View options for a list: switches that apply at once, in a panel under the trigger. */
export function ViewOptions() {
  const previews = useLocal(true);
  const dates = useLocal(false);
  return (
    <view className="gap-3">
      <Popover
        title="Show in the list"
        content={<>
          <Switch bind={previews} label="Previews" size="sm" data-testid="previews" />
          <Switch bind={dates} label="Dates" size="sm" data-testid="dates" />
        </>}
        data-testid="options"
      >
        <Button label="View options" data-testid="options" />
      </Popover>
      <text className="text-footnote text-muted" data-testid="summary">
        {[previews.value && 'Previews', dates.value && 'Dates'].filter(Boolean).join(' and ') || 'Titles only'}
      </text>
    </view>
  );
}

/** Sharing a note: the link and one action, opening above a trigger that sits low on the page. */
export function Share() {
  const copied = useLocal(false);
  return (
    <view className="items-end">
      <Popover
        title="Anyone with the link can view"
        placement="top"
        alignment="end"
        content={<>
          <text className="text-footnote text-muted select-text">notes.example.com/s/q3-plan</text>
          <Button label={copied.value ? 'Copied' : 'Copy link'} size="sm" width="content" onClick={() => copied.set(true)} data-testid="copy" />
        </>}
        data-testid="share"
      >
        <Button label="Share" variant="primary" data-testid="share" />
      </Popover>
    </view>
  );
}

/** Text size: the panel is for its slider, which takes focus on opening though a reset button comes first, so arrow keys change the size at once. */
export function TextSize() {
  const size = useLocal(100);
  const slider = useElement();
  return (
    <Popover
      title="Text size"
      initialFocus={slider}
      content={<>
        <Button label="Reset" size="sm" variant="ghost" width="content" edge="start" isDisabled={size.value === 100} onClick={() => size.set(100)} data-testid="text-size-reset" />
        <Slider bind={size} label="Size" valueLabel={`${size.value}%`} min={80} max={160} step={10} ref={slider} data-testid="text-size-slider" />
      </>}
      data-testid="text-size"
    >
      <Button label={`Text size ${size.value}%`} data-testid="text-size" />
    </Popover>
  );
}

/** Renaming a list in place: a short form that is finished or left, so focus stays in the panel, with a close button. */
export function Rename() {
  const name = useLocal('Groceries');
  const draft = useLocal('Groceries');
  const isOpen = useLocal(false);
  const save = () => { name.set(draft.value.trim() || name.value); isOpen.set(false); };
  return (
    <view className="flex-row items-center gap-2">
      <text className="text-body font-semibold text-text" data-testid="list-name">{name.value}</text>
      <Popover
        title="Rename the list"
        isOpen={isOpen.value}
        onOpenChange={open => { isOpen.set(open); if (open) draft.set(name.value); }}
        hasCloseButton
        isModal
        content={<>
          <TextInput label="Name" isLabelHidden bind={draft} enterKeyHint="done" onSubmit={save} data-testid="rename-input" />
          <Button label="Save" variant="primary" size="sm" width="content" onClick={save} data-testid="rename-save" />
        </>}
        data-testid="rename"
      >
        <Button label="Rename" size="sm" variant="ghost" />
      </Popover>
    </view>
  );
}

/** The panel drawn at rest under its trigger, for the gallery's parts stage: its own part classes, in the page. */
export function Parts() {
  return (
    <Said>
      {say => (
        <view className="items-start gap-1.5">
          <Button label="View options" onClick={() => say('Opened View options')} />
          <view className="w-72 p-4 gap-3 rounded-container border border-line bg-surface-overlay shadow-raised">
            <text className={popoverRecipe.title.base}>Show in the list</text>
            <text className="text-body text-text">Previews</text>
            <text className="text-body text-text">Dates</text>
          </view>
        </view>
      )}
    </Said>
  );
}

/** The home tile: a still drawing, since a real panel opens over the page. */
export function Specimen() {
  return (
    <view className="items-start gap-1">
      <view className="min-h-6 justify-center rounded-md border border-line bg-surface px-2"><text className="text-caption font-medium text-text">Options</text></view>
      <view className="w-28 p-2 gap-1 rounded-control border border-line bg-surface-overlay shadow-[0_1px_2px_--alpha(var(--color-shadow)/6%),0_4px_12px_--alpha(var(--color-shadow)/10%)]">
        <text className="text-caption font-semibold text-text">Show</text>
        <view className="h-1.5 w-3/4 rounded-full bg-text/10" />
        <view className="h-1.5 w-1/2 rounded-full bg-text/10" />
      </view>
    </view>
  );
}

/** Beside its trigger: a tool at the edge of a canvas opens its options at its side. */
export function Beside() {
  return (
    <view className="items-start gap-2">
      <Popover title="Line" placement="end" content={<text className="text-footnote text-muted">Weight and style for the shapes you draw next.</text>} data-testid="beside">
        <Button label="Line" data-testid="beside" />
      </Popover>
    </view>
  );
}

/** Against something that is not its trigger: a row's count opens its detail from a button at the foot of the list. */
export function Anchored() {
  const isOpen = useLocal(false);
  return (
    <view className="gap-3">
      <view className="flex-row items-center justify-between gap-3">
        <text className="text-body text-text">Shared albums</text>
        <view id="album-conflicts" className="rounded-full bg-warning-soft px-2 py-0.5"><text className="text-footnote font-medium text-text">3 conflicts</text></view>
      </view>
      <Button label="Explain conflicts" width="content" onClick={() => isOpen.set(true)} data-testid="explain" />
      <Popover
        anchor="album-conflicts"
        isOpen={isOpen.value}
        onOpenChange={isOpen.set}
        title="3 photos changed in two places"
        content={<text className="text-footnote text-muted">Pick which copy to keep from each photo's page.</text>}
        data-testid="conflicts"
      />
    </view>
  );
}

/** On a link in a sentence: the panel opens from the linked words, which stay in their line. */
export function InSentence() {
  return (
    <text className="text-body text-text">
      Your parcel arrives{' '}
      <Popover label="Delivery window" content={<text className="text-footnote text-text">Sunday between 18:00 and 20:00. Someone needs to be in to sign.</text>} data-testid="window">
        <Link label="on Sunday" data-testid="window-link" />
      </Popover>
      , at the front door.
    </text>
  );
}

/** Shown on interest: resting on a name in a line of activity shows who that is. The dotted underline sets it apart from a link. */
export function Person() {
  return (
    <view className="flex-row flex-wrap items-baseline gap-1">
      <Popover
        openOn="interest"
        label="About Ana Lima"
        content={<>
          <view className="flex-row items-center gap-3">
            <Avatar name="Ana Lima" isDecorative />
            <view className="gap-0.5">
              <text className="text-body font-medium text-text">Ana Lima</text>
              <text className="text-footnote text-muted">Design lead · Lisbon</text>
            </view>
          </view>
          <StatusDot label="Online" tone="success" size="sm" />
        </>}
        data-testid="ana"
      >
        <text className="text-body font-medium text-text">Ana Lima</text>
      </Popover>
      <text className="text-body text-text">commented on Trip to the coast</text>
    </view>
  );
}

/** A term explained where it is used, shown on interest beside it. */
export function Term() {
  return (
    <view className="flex-row flex-wrap items-baseline gap-1">
      <text className="text-footnote text-muted">Billed per</text>
      <Popover openOn="interest" label="Seat" placement="end" content={<text className="text-footnote text-text">A seat is one person who can edit. People who only read are free.</text>} data-testid="seat">
        <text className="text-footnote text-text">seat</text>
      </Popover>
    </view>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    content: <text className="text-footnote text-muted">Previews and dates show under each title.</text>,
    children: <Button label="View options" />,
  } satisfies Partial<PopoverProps>;
}
