<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Slider

A value picked along a track, with its label and the value in words. Status: preview.

```ts
import { Slider } from '@liulidesign/core/Slider';
```

Slider picks one number from a range: a volume, a size, a position in a recording. A label row names it and can show the value in words the app writes, which is also what a screen reader says. A second, quieter range can show how much of a recording has loaded.

## Examples

### With the value in words

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** The value in words at the end of the label row; the app writes it. */
export function Volume() {
  const volume = useLocal(40);
  return <Slider bind={volume} label="Volume" valueLabel={`${volume.value}%`} data-testid="volume" />;
}
```

### A range, with two thumbs

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** Two thumbs for a range: each is named, they stop at each other, and the words show both ends. */
export function Range() {
  const price = useLocal<readonly [number, number]>([20, 60]);
  return (
    <Slider
      bind={price}
      label="Price"
      thumbLabels={['Minimum price', 'Maximum price']}
      valueLabel={`€${price.value[0]} to €${price.value[1]}`}
      step={5}
      minStepsBetweenThumbs={2}
      data-testid="price"
    />
  );
}
```

### Disabled, with the reason

```tsx
import { unused } from '../example';
import { Slider } from '@liulidesign/core/Slider';

/** Disabled with a reason: it takes the description's place while disabled. */
export function DisabledWithReason() {
  return <Slider value={30} onChange={unused} label="Download quality" description="Higher uses more storage." isDisabled disabledMessage="Connect to Wi-Fi to change the quality." data-testid="quality" />;
}
```

### Whole steps, with help text

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** Whole steps: the value snaps to each one. */
export function Stepped() {
  const size = useLocal(3);
  return (
    <Slider
      bind={size}
      label="Text size"
      valueLabel={['Smallest', 'Small', 'Default', 'Large', 'Largest'][size.value - 1]}
      min={1}
      max={5}
      description="Applies to notes and the reader."
      data-testid="text-size"
    />
  );
}
```

### As a list row

```tsx
import { useLocal } from '@lingxia/view';
import { Item } from '@liulidesign/core/Item';
import { Slider } from '@liulidesign/core/Slider';

/** Among list rows: the row's label style, the value at the end. The stage's own padding is undone so the rows meet its edges. */
export function InList() {
  const speed = useLocal(2);
  return (
    <view className="-m-5 divide-y divide-line">
      <Item label="Read aloud" description="Notes are read in the system voice" />
      <Slider bind={speed} label="Speed" valueLabel={['Slow', 'Normal', 'Fast'][speed.value - 1]} min={1} max={3} variant="row" data-testid="speed" />
    </view>
  );
}
```

### With marks

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** A short scale with its points named: ticks under the track, labels at the ends and the middle. */
export function Marks() {
  const size = useLocal(2);
  const names = ['Small', 'Default', 'Large', 'Larger', 'Largest'];
  return (
    <Slider
      bind={size}
      label="Text size"
      valueLabel={names[size.value]}
      min={0}
      max={4}
      marks={[{ value: 0, label: 'Small' }, { value: 1 }, { value: 2 }, { value: 3 }, { value: 4, label: 'Largest' }]}
      data-testid="marked"
    />
  );
}
```

### Vertical, as faders

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** Up the page, as faders: each runs from its minimum at the bottom. */
export function Vertical() {
  const [bass, voice, treble] = [useLocal(40), useLocal(65), useLocal(55)];
  return (
    <view className="flex-row gap-6">
      {([['Bass', bass], ['Voice', voice], ['Treble', treble]] as const).map(([name, level]) => (
        <Slider key={name} bind={level} label={name} valueLabel={`${level.value}`} orientation="vertical" data-testid={name.toLowerCase()} />
      ))}
    </view>
  );
}
```

### Vertical, with two thumbs

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** A range up the page: the bottom thumb is the lower end, and the words show both. */
export function VerticalRange() {
  const comfort = useLocal<readonly [number, number]>([19, 23]);
  return (
    <Slider
      bind={comfort}
      label="Comfort"
      thumbLabels={['Lowest', 'Highest']}
      valueLabel={`${comfort.value[0]} to ${comfort.value[1]} °C`}
      min={14}
      max={28}
      orientation="vertical"
      data-testid="comfort"
    />
  );
}
```

### Acting when the drag ends

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** Saving waits for the finger to lift: the label follows the drag, the saved value follows its end. */
export function SaveOnRelease() {
  const level = useLocal(60);
  const saved = useLocal(60);
  return (
    <view className="gap-2">
      <Slider bind={level} label="Brightness" valueLabel={`${level.value}%`} onChangeEnd={value => saved.set(value)} data-testid="brightness" />
      <text role="status" className="text-footnote text-muted">{`Saved at ${saved.value}%`}</text>
    </view>
  );
}
```

### A position in a recording, with what has loaded

```tsx
import { useLocal } from '@lingxia/view';
import { Slider } from '@liulidesign/core/Slider';

/** A position in a recording: the label is hidden, the times stay visible, the loaded part is quieter. */
export function Position() {
  const at = useLocal(84);
  const time = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
  return (
    <view className="gap-1">
      <text className="text-body font-medium text-text">Interview with the architect</text>
      <Slider bind={at} label="Position" isLabelHidden valueLabel={`${time(at.value)} of 3:10`} hasValueBubble max={190} bufferedValue={132} size="sm" data-testid="position" />
    </view>
  );
}
```

### Small and medium

```tsx
import { Held } from '../example';
import { Slider } from '@liulidesign/core/Slider';

export function Sizes() {
  return (
    <view className="gap-4">
      <Held value={30}>{(level, set) => <Slider value={level} onChange={set} label="Small" size="sm" />}</Held>
      <Held value={60}>{(level, set) => <Slider value={level} onChange={set} label="Medium" />}</Held>
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The visible label and the control's accessible name. |
| `isDisabled` | `boolean` | `false` |  |
| `info` | `FieldInfo` |  | An info button after the label that opens a note. For what most people need, use `description`: it is always in view. |
| `isLabelHidden` | `boolean` | `false` | Hides the visible label; the control keeps it as its name. |
| `description` | `string` |  | Help text under the control, read as the control's description. |
| `status` | `FieldStatus` |  | An `error` status marks the control invalid; its message is read as the control's description. |
| `isRequired` | `boolean` | `false` | Marks the label with an asterisk and the control as required. Validation is the app's. |
| `hasRequiredMark` | `boolean` | `true` | Draws the asterisk on a required label. In a FormLayout, its `marks` decides. |
| `optionalLabel` | `string` |  | A word after the label for a field that may be left empty, read before the help text. In a FormLayout with `marks="optional"`, "optional" in the page's language unless set. |
| `disabledMessage` | `string` |  | Shown in place of `description` while disabled. |
| `bind` | `Local<number> \| Local<SliderRange>` |  | A View-local cell the slider reads and writes; use it or `value` with `onChange`. Two thumbs that cannot cross, for a range such as a price from and to; a cell holding `[lower, upper]`. |
| `value` | `number \| SliderRange` |  | The app's value; pass `onChange` with it. Two thumbs that cannot cross: `[lower, upper]`. |
| `onChange` | `((value: number) => void) \| ((value: SliderRange) => void)` |  | Runs with each new value while dragging, snapped to `step`. |
| `onChangeEnd` | `((value: number) => void) \| ((value: number) => void) \| ((value: SliderRange) => void) \| ((value: SliderRange) => void)` |  | Runs once when a drag ends, with the value it ended on: for work too heavy to do at every step, such as saving. |
| `thumbLabels` | `readonly [string, string]` |  | Each thumb's name, read after the slider's label: `['Minimum', 'Maximum']`. |
| `minStepsBetweenThumbs` | `number` | `0` | The fewest steps the thumbs keep apart: the one being moved stops there. |
| `valueLabel` | `string` |  | The value in words, drawn at the end of the label row and read as the value: "40%", "1:24 of 3:10". Liuli formats no numbers. |
| `hasValueBubble` | `boolean` | `false` | While the thumb is held, `valueLabel` shows in a bubble over it, where the finger does not cover it. |
| `bufferedValue` | `number` |  | A second, quieter range from `min`, such as how much of a recording has loaded. |
| `min` | `number` | `0` |  |
| `max` | `number` | `100` |  |
| `step` | `number` | `1` | The value snaps to it. |
| `marks` | `readonly SliderMark[]` |  | Ticks under the track, with optional labels, in ascending order: the ends of the scale, or each step of a short one. |
| `size` | `SliderSize` | `'md'` | `sm` for dense rows and media controls. |
| `orientation` | `"horizontal" \| "vertical"` | `'horizontal'` | `vertical` runs up from `min` at the bottom, as a level or a fader: 160 tall (128 at `sm`), with no marks or bubble; a range's bottom thumb comes first. |
| `variant` | `SliderVariant` | `'standalone'` | `row` sits in a list group among `Item` rows: the row's padding, the Item label style, the value at the end in muted. |
| `ref` | `ElementHandle` |  | A `useElement()` handle attached to the slider: to focus it, as a Popover's `initialFocus`. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the slider. |

- `bind` | `value` + `onChange`: props from one side only.
- `thumbLabels` + `minStepsBetweenThumbs` | `hasValueBubble` + `bufferedValue`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| label | `<text>` | yes | The visible label; visually hidden with `isLabelHidden`, still the name. |
| value | `<text>` | no | The value in words, from `valueLabel`; read as the slider's value. |
| control | `<slider>` | yes | The slider primitive: track, range, the optional secondary range, the thumb, and the accessible node. |
| description | `<text>` | no | Help text, read as the description. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `sliderRecipe` from `@liulidesign/core/Slider/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--text-caption`, `--text-footnote`, `--text-body`, `--shadow-contact`, `--shadow-raised`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-solid`, `focus`, `knob`, `line`, `line-strong`, `surface`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: slider.
- Name: label.
- Description: description, then disabledMessage, in its place while disabled.
- States: disabled (from isDisabled).
- Left / Down, Right / Up: One step down or up..
- Home, End: The minimum or the maximum..
- Press target: sm 32 px, md 40 px.
- `valueLabel` is the spoken value: "Large" in place of 4, "1:24 of 3:10" in place of 84.
- A range is two sliders in a group named by `label`, each named by its `thumbLabels` entry and its own Tab stop; each reads its number, so `valueLabel` there is drawn only.
- Vertical, Up raises and Down lowers; a range's bottom thumb is its first Tab stop and is read first.
- The press area is the whole control, 40 px tall (32 at `sm`), whatever the thumb's drawn size.
- The empty track and the secondary range are decorative and have no contrast minimum: the value is carried by the range and the thumb.
- The thumb is a `knob` disc, white in both appearances, with an accent rim, so it reads on the range, the track and a dark page alike; the range uses `accent-solid`.
- Disabled, the range keeps its accent at reduced strength, so the value still shows as the filled part; the thumb takes the surface, so it does not look pressable in dark either.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| filled range against the surface | `surface` on `accent-solid` | 3:1 | 5.62:1 | 3.50:1 |
| thumb rim against the track | `accent` on `line` | 3:1 | 4.29:1 | 4.45:1 |
| thumb against the range | `knob` on `accent-solid` | 3:1 | 5.62:1 | 4.80:1 |
| keyboard focus ring | `focus` on `surface` | 3:1 | 5.62:1 | 6.19:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Show the value in words when the number alone means little: "Large", "1:24 of 3:10".
- Do: Pick a step the person can hit with a finger: at most a hundred stops along the track.
- Don't: Use a slider for an exact number the person knows; use a text input.
- Don't: Act on every change when the work is slow; apply when the value settles.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| A tone for use over a picture, sizing of the control box, and a forced left-to-right direction. | a media tone and part-level layout props on Slider | VideoPlayer builds its scrubber on `<slider>` directly. |

Related: Progress.
