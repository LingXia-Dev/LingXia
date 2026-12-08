<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Tour

A few callouts, one at a time, each pointing at something. Status: preview.

```ts
import { Tour } from '@liulidesign/core/Tour';
```

Tour shows one callout at a time beside an element of the page: a title, a sentence or two, where the tour is, and buttons to go on, go back or skip. Each step names its target by `id`; the callout sits under, over or beside it and flips for room. The app holds which step is in view, so it can start, end and remember the tour. The page is not dimmed and stays usable: the callout points, it does not block. With `hasSpotlight` the page dims but a hole around the target, which follows it as it scrolls; the target still takes a press there, the dimmed rest takes none.

## Examples

### Three steps

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { SearchField } from '@liulidesign/core/SearchField';
import { Tour, type TourStep } from '@liulidesign/core/Tour';

const steps: TourStep[] = [
  { target: 'tour-new', targetLabel: 'The New note button', title: 'Start a note', description: 'A note opens ready to type, and saves as you go.' },
  { target: 'tour-search', targetLabel: 'The search field', title: 'Find anything', description: 'Search reads every note, list and photo.' },
  { target: 'tour-share', targetLabel: 'The Share button', title: 'Share what you choose', description: 'A note is private until you invite someone.' },
];

/** Three things on a small screen, shown one at a time; the tour can be skipped or stepped back. */
export function Welcome() {
  const step = useLocal<number | null>(null);
  const query = useLocal('');
  return (
    <Said>
      {say => (
        <view className="gap-4">
          {/* At large text the field takes its own line rather than shrinking to its magnifier. */}
          <view className="flex-row flex-wrap items-center gap-2">
            <view id="tour-new"><Button label="New note" variant="primary" startIcon="add" onClick={() => say('Created a note')} /></view>
            <view id="tour-search" className="grow basis-40 min-w-0">
              <SearchField label="Search notes" labelHidden bind={query} placeholder="Search" clearLabel="Clear" />
            </view>
          </view>
          <view className="flex-row items-center justify-between gap-3">
            <text className="text-body text-text">Trip to the coast</text>
            <view id="tour-share"><IconButton label="Share" icon="share" onClick={() => say('Shared Trip to the coast')} /></view>
          </view>
          <Button label="Show me around" width="content" onClick={() => step.set(0)} data-testid="tour-start" />
          {step.value !== null && <text role="status" className="text-footnote text-muted">{`On step ${step.value + 1}`}</text>}
          <Tour
            steps={steps}
            bind={step}
            stepLabel={(at, count) => `${at + 1} of ${count}`}
            data-testid="tour"
          />
        </view>
      )}
    </Said>
  );
}
```

### Dimmed around the target

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { Tour, type TourStep } from '@liulidesign/core/Tour';

const steps: TourStep[] = [
  { target: 'tour-new', targetLabel: 'The New note button', title: 'Start a note', description: 'A note opens ready to type, and saves as you go.' },
  { target: 'tour-search', targetLabel: 'The search field', title: 'Find anything', description: 'Search reads every note, list and photo.' },
  { target: 'tour-share', targetLabel: 'The Share button', title: 'Share what you choose', description: 'A note is private until you invite someone.' },
];

/** One step that must be seen first: the page dims but a hole around its target, which still takes a press. */
export function Spotlight() {
  const step = useLocal<number | null>(null);
  return (
    <Said>
      {say => (
        <view className="gap-4">
          <view id="tour-spot-new" className="self-start"><Button label="New note" variant="primary" startIcon="add" onClick={() => say('Created a note')} /></view>
          <Button label="Show me around" width="content" onClick={() => step.set(0)} data-testid="tour-start" />
          <Tour
            steps={[{ target: 'tour-spot-new', targetLabel: 'The New note button', title: 'Start a note', description: 'A note opens ready to type, and saves as you go.' }]}
            bind={step}
            hasSpotlight
            data-testid="tour"
          />
        </view>
      )}
    </Said>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<number \| null>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `number \| null` |  | The step in view, from 0, or null while the tour is not running. The app holds it. |
| `onChange` | `((step: number \| null) => void)` |  | Runs with the next step to show, and with null when the tour ends: finished, or skipped. |
| `steps` (required) | `readonly TourStep[]` |  |  |
| `onFinish` | `(() => void)` |  | Runs when the last step\'s button is pressed, before the tour ends. |
| `nextLabel` | `string` |  | "Next". Defaults to "Next" in the page's language. |
| `backLabel` | `string` |  | "Back". Defaults to "Back" in the page's language. |
| `skipLabel` | `string` |  | "Skip": ends the tour from any step but the last. Defaults to "Skip" in the page's language. |
| `doneLabel` | `string` |  | "Done": on the last step. Defaults to "Done" in the page's language. |
| `stepLabel` | `((index: number, count: number) => string)` |  | Where the tour is, written by the app: `(index, count) => \`${index + 1} of ${count}\``, `index` counting from 0. Defaults to "2 of 5" in the page's language. |
| `hasSpotlight` | `boolean` | `false` | Dims the page but a hole around the target, which follows it as it moves or scrolls; presses inside the hole still reach the target, presses on the dimmed rest do nothing. For a step that must be seen before anything else is touched. |
| `data-testid` | `string` |  | On the callout. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| callout | `<view>` | yes | A popover anchored to the target, on the inverted surface, clear of the target by its margin. |
| caret | `<view>` | yes | A small point on the edge facing the target, on the target's centre line even when the callout is shifted to fit; it follows a flip. |
| title | `<text>` | yes | The step's title, a heading. |
| description | `<text>` | yes | One or two sentences under the title. |
| count | `<text>` | yes | Where the tour is, from `stepLabel`. |
| actions | `<view>` | yes | Skip, Back and Next; Done on the last step. |

## What an app may override

- No class props: it takes its look from its props, the tokens and the roles below.
- The recipe, `tourRecipe` from `@liulidesign/core/Tour/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-body`, `--shadow-raised`, `--radius-container`.
- Colour roles it paints with, set by the theme pack: `surface`, `text`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- Tab: Through the callout's buttons.
- Enter or Space: Presses the button.
- Escape: Ends the tour, as Skip does.
- Press target: sm 32 px.
- The callout is a non-modal dialog named for what it points at and its title: "The New note button: Start a note". Keyboard focus moves into it as it opens, so Tab reaches Next.
- Without `hasSpotlight` it has no backdrop, so the page under it keeps its taps and its focus. With it, the dimmed page takes no taps but keeps its focus and stays readable to assistive tech; the target keeps both.
- When the tour ends the callout closes and focus stays where the user left it; if it was on a callout button, move it to the control the tour started from.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| callout text | `surface` on `text` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Keep a tour to three or four steps, about things already in view.
- Do: Let people skip it, and offer it again from Help.
- Do: At large text, let the rows around a target wrap so the target keeps its size; the callout follows it to its new line.
- Don't: Use a tour to explain a screen that needs explaining; fix the screen.
- Don't: Start it over something the user is in the middle of.

## Limits

- A step does not wait for the user to do something; it moves on from its buttons.
- Focus is not moved into the callout or back by the component.

Related: Popover, Tooltip, Banner.
