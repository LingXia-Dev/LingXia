import { useLocal } from '@lingxia/view';
import { Said, unused } from '../example';
import { Button } from '../Button/Button';
import { IconButton } from '../IconButton/IconButton';
import { ButtonGroup, ButtonGroupDivider, ButtonGroupSpacer, type ButtonGroupProps } from './ButtonGroup';

/** Actions on one thing sit together, the main one last. */
export function Actions() {
  const outcome = useLocal('Draft');
  return (
    <view className="gap-3">
      <ButtonGroup label="Draft actions" data-testid="actions">
        <Button label="Discard" variant="ghost" onClick={() => outcome.set('Discarded')} data-testid="discard" />
        <Button label="Save" onClick={() => outcome.set('Saved')} data-testid="save" />
        <Button label="Publish" variant="primary" onClick={() => outcome.set('Published')} data-testid="publish" />
      </ButtonGroup>
      <text role="status" data-testid="outcome" className="text-footnote text-muted">{outcome.value}</text>
    </view>
  );
}

/** Stacked: a column of actions, each as wide as the widest, attached as one shape. */
export function Vertical() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Arrange" orientation="vertical" attached data-testid="arrange">
          <Button label="Bring to front" startIcon="arrow-up" onClick={() => say('Brought to front')} data-testid="front" />
          <Button label="Send back" startIcon="arrow-down" onClick={() => say('Sent back')} data-testid="back" />
          <Button label="Group" onClick={() => say('Grouped')} data-testid="group" />
        </ButtonGroup>
      )}
    </Said>
  );
}

/** Attached, for actions of one kind: the buttons share edges and the group is one shape. */
export function Attached() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="History" attached data-testid="history">
          <Button label="Undo" startIcon="undo" onClick={() => say('Undid the last change')} data-testid="undo" />
          <Button label="Redo" startIcon="redo" onClick={() => say('Redid the last change')} data-testid="redo" />
          <Button label="Reset" onClick={() => say('Reset')} data-testid="reset" />
        </ButtonGroup>
      )}
    </Said>
  );
}

export function IconsAttached() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Zoom" attached variant="secondary" data-testid="zoom">
          <IconButton label="Zoom out" icon="remove" onClick={() => say('Zoomed out')} data-testid="zoom-out" />
          <IconButton label="Zoom in" icon="add" onClick={() => say('Zoomed in')} />
          <IconButton label="Fit to screen" icon="expand" onClick={() => say('Fitted to the screen')} />
        </ButtonGroup>
      )}
    </Said>
  );
}

export function Sizes() {
  return (
    <Said>
      {say => (
        <view className="gap-4">
          <ButtonGroup label="Small" attached size="sm" data-testid="small">
            <Button label="Day" onClick={() => say('Showed the day')} data-testid="small-day" />
            <Button label="Week" onClick={() => say('Showed the week')} />
            <Button label="Month" onClick={() => say('Showed the month')} />
          </ButtonGroup>
          <ButtonGroup label="Large" attached size="lg">
            <Button label="Day" onClick={() => say('Showed the day')} data-testid="large-day" />
            <Button label="Week" onClick={() => say('Showed the week')} />
            <Button label="Month" onClick={() => say('Showed the month')} />
          </ButtonGroup>
        </view>
      )}
    </Said>
  );
}

export function StateDisabled() {
  return (
    <ButtonGroup label="History" attached disabled>
      <Button label="Undo" startIcon="undo" onClick={unused} data-testid="disabled-undo" />
      <Button label="Redo" startIcon="redo" onClick={unused} />
    </ButtonGroup>
  );
}

/** A toolbar over a message: clusters split by a hairline, the labeled action in the end lane, all one stop for the keyboard. */
export function Toolbar() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Message actions" size="sm" data-testid="message">
          <IconButton label="Reply" icon="message" onClick={() => say('Replied')} data-testid="reply" />
          <IconButton label="Forward" icon="send" onClick={() => say('Forwarded')} />
          <ButtonGroupDivider />
          <IconButton label="Delete" icon="delete" onClick={() => say('Deleted the message')} />
          <ButtonGroupSpacer />
          <Button label="Archive" startIcon="folder" onClick={() => say('Archived the message')} data-testid="archive" />
        </ButtonGroup>
      )}
    </Said>
  );
}

/** A formatting bar kept to one line: what does not fit moves, from the end, into a More menu. Narrow the window to see it. */
export function Overflow() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Text style" attached overflow="menu" data-testid="style">
          <Button label="Bold" startIcon="bold" onClick={() => say('Bold')} data-testid="bold" />
          <Button label="Italic" startIcon="italic" onClick={() => say('Italic')} />
          <Button label="Underline" startIcon="underline" onClick={() => say('Underline')} />
          <Button label="Strikethrough" startIcon="strikethrough" onClick={() => say('Strikethrough')} />
          <Button label="Code" startIcon="code" onClick={() => say('Code')} />
          <Button label="Clear formatting" onClick={() => say('Cleared formatting')} data-testid="clear" />
        </ButtonGroup>
      )}
    </Said>
  );
}

/** Floating Liquid Glass toolbar: glass buttons stay apart at rest and run together where a press swells one. */
export function LiquidGlass() {
  return (
    <Said>
      {say => (
        <view className="relative overflow-hidden rounded-container bg-gradient-to-br from-accent/35 via-info/30 to-hue-6/35 p-5">
          <ButtonGroup label="Media actions" variant="glass" data-testid="glass-group">
            <Button label="Play" startIcon="play" onClick={() => say('Playing')} />
            <Button label="Share" startIcon="share" onClick={() => say('Sharing')} />
            <IconButton icon="more" label="More actions" onClick={() => say('More')} />
          </ButtonGroup>
        </view>
      )}
    </Said>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <ButtonGroup label="History" attached size="sm">
      <Button label="Undo" onClick={unused} />
      <Button label="Redo" onClick={unused} />
    </ButtonGroup>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    children: [
      <Button key="discard" label="Discard" variant="ghost" onClick={unused} />,
      <Button key="save" label="Save" onClick={unused} />,
      <Button key="publish" label="Publish" variant="primary" onClick={unused} />,
    ],
  } satisfies Partial<ButtonGroupProps>;
}
