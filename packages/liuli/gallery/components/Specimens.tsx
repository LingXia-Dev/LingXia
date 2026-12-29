import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { Button } from '@liulidesign/core/Button';
import { unused } from '../../core/src/example';
import { Stat } from '@liulidesign/charts/Stat';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Progress } from '@liulidesign/core/Progress';
import { Switch } from '@liulidesign/core/Switch';
import { TextInput } from '@liulidesign/core/TextInput';

// Tile specimens for the Foundations and Patterns pages, one per page, named after it. Patterns
// show their own components at small scale; foundations draw the tokens themselves.

export function ColorSpecimen() {
  return (
    <view className="flex-row gap-3">
      <view className="size-5.5 rounded-full bg-accent" />
      <view className="size-5.5 rounded-full bg-success" />
      <view className="size-5.5 rounded-full bg-warning" />
      <view className="size-5.5 rounded-full bg-danger" />
    </view>
  );
}

export function TypographySpecimen() {
  return (
    <view className="flex-row items-baseline gap-2">
      <text className="text-display font-semibold tracking-tight text-text" translate="no">Aa</text>
      <text className="text-title text-muted" translate="no">Aa</text>
      <text className="text-body text-faint" translate="no">Aa</text>
    </view>
  );
}

export function ShapeAndSpacingSpecimen() {
  return (
    <view className="flex-row items-center gap-2">
      <view className="size-5 rounded-checkbox border border-line bg-accent-soft" />
      <view className="size-8 rounded-control border border-line bg-accent-soft" />
      <view className="size-12 rounded-container border border-line bg-accent-soft" />
    </view>
  );
}

/**
 * The two elevations at tile scale: the real shadows are wider than a 96 px stage, so these are the
 * same two-layer shapes scaled down, lifted so the modal's falls inside the stage.
 */
export function ElevationSpecimen() {
  return (
    <view className="mb-5 flex-row items-end gap-3">
      <view className="w-12 h-9 rounded-control border border-line bg-surface-overlay shadow-[0_1px_2px_--alpha(var(--color-shadow)/6%),0_3px_8px_--alpha(var(--color-shadow)/8%)]" />
      <view className="w-14 h-11 rounded-container border border-line bg-surface-overlay shadow-[0_2px_4px_--alpha(var(--color-shadow)/10%),0_10px_22px_--alpha(var(--color-shadow)/22%)]" />
    </view>
  );
}

/** A floating Liquid Glass pill over a vivid backdrop. */
export function LiquidGlassSpecimen() {
  return (
    <view className="w-28 h-14 items-center justify-center rounded-container bg-gradient-to-br from-accent/45 via-info/35 to-hue-6/45">
      <view className="w-16 h-7 rounded-full glass-regular" />
    </view>
  );
}

/** One dot's path as a still: spacing shrinks along the trail, as an ease-out move does. */
export function MotionSpecimen() {
  return (
    <view className="flex-row items-center">
      <view className="size-4 rounded-full bg-accent/30" />
      <view className="ms-6 size-4 rounded-full bg-accent/45" />
      <view className="ms-3 size-4 rounded-full bg-accent/60" />
      <view className="ms-1.5 size-4 rounded-full bg-accent/80" />
      <view className="ms-0.5 size-4 rounded-full bg-accent" />
    </view>
  );
}

/** A touch with its ring, and the way a swipe carries it. */
export function GesturesSpecimen() {
  return (
    <view className="w-24 h-16 flex-row items-center justify-center gap-2 rounded-container bg-accent-soft">
      <view className="size-9 items-center justify-center rounded-full bg-accent/20">
        <view className="size-4 rounded-full bg-accent" />
      </view>
      <view className="flex-row items-center gap-1">
        <view className="size-1.5 rounded-full bg-accent/60" />
        <view className="size-1.5 rounded-full bg-accent/40" />
        <view className="size-1.5 rounded-full bg-accent/20" />
      </view>
    </view>
  );
}

export function PlaygroundSpecimen() {
  return (
    <view className="w-full gap-2">
      <view className="flex-row items-center justify-between">
        <view className="h-1.5 w-10 rounded-full bg-text/20" />
        <view className="h-4 w-7 items-end justify-center rounded-full bg-accent-solid px-0.5">
          <view className="size-3 rounded-full bg-knob" />
        </view>
      </view>
      <Button label="Save" variant="primary" size="sm" width="fill" onClick={unused} />
    </view>
  );
}

export function SignInSpecimen() {
  return (
    <view className="w-full gap-2">
      <TextInput value="ana@example.com" onChange={unused} label="Email" labelHidden size="sm" />
      <Button label="Sign in" variant="primary" size="sm" width="fill" onClick={unused} />
    </view>
  );
}

export function SettingsSpecimen() {
  return (
    <ItemList className="w-full">
      <Switch value onChange={unused} label="Wi-Fi" variant="row" />
    </ItemList>
  );
}

export function ListAndDetailSpecimen() {
  return (
    <ItemList className="w-full">
      <Item label="Two more seats" description="Ana Lima" selected onClick={unused} />
    </ItemList>
  );
}

export function DashboardSpecimen() {
  return (
    <view className="w-full rounded-container border border-line bg-surface p-3">
      <Stat label="Revenue" value="€34,020" delta="8.8%" deltaDirection="up" deltaLabel="Up 8.8%" size="sm" />
    </view>
  );
}

export function ConversationSpecimen() {
  // Two bubbles one above the other are taller than a tile: the reply rises beside the question, as a quick answer does.
  return (
    <view className="w-full rounded-container border border-line bg-surface p-2">
      <MessageBubble text="Lunch?" />
      <view className="-mt-3">
        <MessageBubble side="end" text="Yes!" />
      </view>
    </view>
  );
}

export function UploadsSpecimen() {
  return (
    <view className="w-full gap-2 rounded-container border border-line bg-surface p-3">
      <Progress label="photos.zip" valueLabel="64%" size="sm" value={64} />
    </view>
  );
}
