import { useLocal } from '@lingxia/view';
import { Held, Said, unused } from '../example';
import { ButtonGroup } from '../ButtonGroup/ButtonGroup';
import { IconButton } from '../IconButton/IconButton';
import { ToggleButton } from './ToggleButton';

const notes = [
  { title: 'Q3 plan', unread: true, starred: true },
  { title: 'Reading list', unread: false, starred: true },
  { title: 'Interview notes', unread: true, starred: false },
  { title: 'Groceries', unread: false, starred: false },
];

/** Filters over a list: each one narrows it on its own. */
export function Filters() {
  const unread = useLocal(false);
  const starred = useLocal(false);
  const shown = notes.filter(note => (!unread.value || note.unread) && (!starred.value || note.starred));
  return (
    <view className="gap-3">
      <view role="group" aria-label="Filters" className="flex-row flex-wrap gap-2">
        <ToggleButton label="Unread" size="sm" bind={unread} data-testid="unread" />
        <ToggleButton label="Starred" size="sm" bind={starred} data-testid="starred" />
      </view>
      <text className="text-footnote text-muted" data-testid="count">{shown.length === 1 ? '1 note' : `${shown.length} notes`}</text>
    </view>
  );
}

/** An icon beside the label; an icon that changes with the state; icon-only toggles in a toolbar, named by their labels. */
export function Icons() {
  const starred = useLocal(true);
  const muted = useLocal(false);
  const hidden = useLocal(false);
  return (
    <view className="flex-row flex-wrap items-center gap-2">
      <ToggleButton label="Starred" icon="star" bind={starred} data-testid="icons-starred" />
      <ToggleButton label="Mute" icon="volume" pressedIcon="mute" isLabelHidden bind={muted} data-testid="icons-mute" />
      <ToggleButton label="Show hidden files" icon="visible" pressedIcon="hidden" isLabelHidden bind={hidden} data-testid="icons-hidden" />
    </view>
  );
}

/** Ghost toggles in a toolbar beside icon buttons: no edge, only the fill shows which are on. */
export function Toolbar() {
  const bold = useLocal(true);
  const italic = useLocal(false);
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-1">
          <ToggleButton label="Bold" icon="bold" isLabelHidden variant="ghost" size="sm" bind={bold} data-testid="toolbar-bold" />
          <ToggleButton label="Italic" icon="italic" isLabelHidden variant="ghost" size="sm" bind={italic} data-testid="toolbar-italic" />
          <IconButton label="Link" icon="link" size="sm" onClick={() => say('Added a link')} data-testid="toolbar-link" />
        </view>
      )}
    </Said>
  );
}

/** One view option, beside the thing it changes. */
/** Several toggles that belong together, attached in a ButtonGroup: one keyboard stop, the group's size and disabled state. */
export function Group() {
  const bold = useLocal(true);
  const italic = useLocal(false);
  const underline = useLocal(false);
  return (
    <ButtonGroup label="Text style" isAttached size="sm" data-testid="style">
      <ToggleButton label="Bold" icon="bold" isLabelHidden bind={bold} data-testid="style-bold" />
      <ToggleButton label="Italic" icon="italic" isLabelHidden bind={italic} data-testid="style-italic" />
      <ToggleButton label="Underline" icon="underline" isLabelHidden bind={underline} data-testid="style-underline" />
    </ButtonGroup>
  );
}

export function WordWrap() {
  const wrap = useLocal(true);
  return (
    <view className="gap-3">
      <ToggleButton label="Wrap lines" bind={wrap} className="self-start" data-testid="wrap" />
      <text className={wrap.value ? 'text-body text-text' : 'text-body text-text truncate'} data-testid="sample">
        Every line of this note is long enough to reach past the edge of a phone held upright.
      </text>
    </view>
  );
}

export function Sizes() {
  return (
    <view className="flex-row flex-wrap items-center gap-2">
      <Held value={true}>{(isPressed, set) => <ToggleButton label="Small" size="sm" value={isPressed} onChange={set} />}</Held>
      <Held value={true}>{(isPressed, set) => <ToggleButton label="Medium" value={isPressed} onChange={set} />}</Held>
      <Held value={true}>{(isPressed, set) => <ToggleButton label="Large" size="lg" value={isPressed} onChange={set} />}</Held>
    </view>
  );
}

export function StateOff() {
  return <Held value={false}>{(isPressed, set) => <ToggleButton label="Starred" value={isPressed} onChange={set} className="self-start" />}</Held>;
}

export function StateOn() {
  return <Held value={true}>{(isPressed, set) => <ToggleButton label="Starred" value={isPressed} onChange={set} className="self-start" />}</Held>;
}

export function StateDisabled() {
  return <ToggleButton label="Starred" value={false} isDisabled onChange={unused} className="self-start" />;
}

export function StateDisabledOn() {
  return <ToggleButton label="Starred" value isDisabled onChange={unused} className="self-start" />;
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="flex-row gap-2">
      <ToggleButton label="Bold" size="sm" value onChange={unused} />
      <ToggleButton label="Italic" size="sm" value={false} onChange={unused} />
    </view>
  );
}
