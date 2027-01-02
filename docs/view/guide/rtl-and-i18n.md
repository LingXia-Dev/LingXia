# RTL and i18n

Show your page in more than one language, also in those that are written from right to left. Texts live
in one file for each language:

```json i18n/en-US.json
{
  "settings.title": {
    "defaultMessage": "Settings",
    "description": "Heading of the settings page."
  },
  "settings.account": {
    "defaultMessage": "Account",
    "description": "Settings row."
  },
  "settings.language": {
    "defaultMessage": "Language",
    "description": "Settings row."
  },
  "feedback.email": {
    "defaultMessage": "Email",
    "description": "Label of the feedback form's email field."
  },
  "terms.read": {
    "defaultMessage": "Read the <link>terms</link> before you <b>sign</b>, {name}.",
    "description": "Above the sign button."
  }
}
```

and the page asks for them by key:

```tsx
import { t, type VectorPath } from '@lingxia/view';

const chevron: VectorPath[] = [
  { d: 'M9 6l6 6-6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2 },
];

export function render() {
  return (
    <page className="p-4 gap-2">
      <text role="heading" className="text-xl font-semibold text-start">
        {t('settings.title')}
      </text>
      {[t('settings.account'), t('settings.language')].map(label => (
        <button
          key={label}
          onClick={() => {}}
          className="rounded-xl bg-surface text-text ps-4 pe-2 py-3"
        >
          <view className="flex-row items-center gap-3">
            <text className="grow text-start text-sm">{label}</text>
            <vector
              aria-hidden
              paths={chevron}
              className="w-5 h-5 text-faint rtl:-scale-x-100"
            />
          </view>
        </button>
      ))}
      <view dir="ltr" className="flex-row gap-1">
        <text className="text-sm font-mono">+1 555 0100</text>
      </view>
    </page>
  );
}
```

## Translate your text

List your languages in `lxapp.json` as `languages`, and put the texts of each in `i18n/<tag>.json`, such
as `i18n/en-US.json`. In the View, `t('settings.title')` gives the text in the page's language. When
someone switches the language, the page shows the new one.

Logic uses `lx.app.t` for text that it shows natively. The title of a page is
`<page title={t('settings.title')}>`. For the title that shows before the page runs, name the key in its
`config`:

```ts
import type { PageConfig } from '@lingxia/view';

export const config = { title: { message: 'settings.title' } } satisfies PageConfig;
```

## Style or link words in a sentence

Keep the sentence whole, so that each language can order its words. Mark the words with tags, as in
`terms.read` above, and say with `t.rich` what each tag is:

```tsx
import { t } from '@lingxia/view';

export function render() {
  return (
    <page className="p-4">
      <text className="text-sm">
        {t.rich('terms.read', {
          name: 'Ann',
          b: c => <span className="font-semibold">{c}</span>,
          link: c => <link onClick={() => {}}>{c}</link>,
        })}
      </text>
    </page>
  );
}
```

For an `aria-label` and other props, `t.plain` gives the same sentence without the tags.

## Numbers, dates and lists

`format` writes a value as the page's language does:

```tsx
import { format, useNow } from '@lingxia/view';

export function render() {
  const now = useNow('minute');
  return (
    <page className="p-4 gap-1">
      <text className="tabular-nums">{format.number(1234.5)}</text>
      <text>{format.date(now, 'weekdayTime')}</text>
      <text>{format.list(['Ann', 'Ben', 'Cy'])}</text>
      <text>{format.relativeTime(-2, 'hour')}</text>
      <text>{format.bytes(1_500_000)}</text>
    </page>
  );
}
```

`format.date` takes the name of a shape, such as `short`, `monthDay`, `weekdayTime`, `time` or
`dateTime`. Each language then has its own order.

For a number inside a sentence, put it in the message as `{count, number}`. The translation then decides
where it goes.

## Make the page work from right to left

In Arabic or Hebrew, the whole page is mirrored. This happens by itself if you write *start* and *end*
instead of left and right:

| Write | Instead of |
| --- | --- |
| `ps-*`, `pe-*` | `pl-*`, `pr-*` |
| `ms-*`, `me-*` | `ml-*`, `mr-*` |
| `start-*`, `end-*` | `left-*`, `right-*` |
| `border-s-*`, `border-e-*` | `border-l-*`, `border-r-*` |
| `rounded-s-*`, `rounded-e-*`, `rounded-ss-*`, `rounded-se-*`, `rounded-es-*`, `rounded-ee-*` | the matching corners |
| `text-start`, `text-end` | `text-left`, `text-right` |

Rows then run from right to left, grids fill from the right, and sideways scrolls start at the right.

### Turn an arrow around

An icon that points along the text, such as Back, must point the other way. Use `rtl:`, which applies
only from right to left:

```tsx
import { type VectorPath } from '@lingxia/view';

const back: VectorPath[] = [
  { d: 'M15 6l-6 6 6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2 },
];

export function render() {
  return (
    <page dir="rtl" className="p-4">
      <button
        onClick={() => {}}
        aria-label="Back"
        className="self-start p-3 text-text"
      >
        <vector aria-hidden paths={back} className="w-6 h-6 rtl:-scale-x-100" />
      </button>
    </page>
  );
}
```

Leave icons of real things as they are: a clock, a play button, a check mark.

### Text with its own direction

A phone number or code is written from left to right in every language. Put `dir="ltr"` on it, as in the
first example. For what people wrote, such as a chat message, use `dir="auto"`: it goes by the first
letter that has a direction.

`dir` also moves *start* and *end* of that text: a name in Latin letters that fills its row on an Arabic
page lies at the left. To keep it on the page's side, add `[text-align:match-parent]`. The letters keep
their own order:

```tsx
export function render() {
  return (
    <page dir="rtl" className="p-4 gap-1">
      <text dir="ltr" className="text-text [text-align:match-parent]">Version 2.4 (beta)</text>
      <text className="text-muted">محدّث</text>
    </page>
  );
}
```

## Mark text that stays the same

With more than one language, the build refuses text that you wrote directly into the page. A product name
or a code is the same everywhere, so mark it with `translate="no"`:

```tsx
import { t } from '@lingxia/view';

export function render() {
  return (
    <page className="gap-3 p-4">
      <text translate="no">LingXia</text>
      <input translate="no" aria-label={t('feedback.email')}
        placeholder="you@example.com" className="border border-line-strong" />
    </page>
  );
}
```

## Details

### Which language a page has

`env.language` is the language of the page's text, as a BCP 47 tag. It is the language of the UI,
narrowed to your `languages`. With `["en", "ar"]`, `ar-EG` gives `ar`, and `ja-JP` gives `en`. It also
decides the direction, and which regional form of Chinese characters is drawn.

### Direction

- `env.direction` is `'rtl'` for languages such as Arabic, Hebrew, Persian and Urdu, else `'ltr'`. Every
  element inherits it, and `dir` changes it for an element and all in it.
- `dir="auto"` works as in HTML. On a text field, it follows what is typed.
- `rtl:` and `ltr:` follow the inherited direction, `dir` included.
- *Start* and *end* are settled when the page is laid out, for each element by its own direction. `pl-*`,
  `left-*` and `text-left` stay where they are. When both are set for the same side, *start* or *end*
  wins.
- `space-x-*` and `divide-x` follow the direction already.
- `pbs-*`, `mbe-*` and the like are top and bottom. `inset-bs-*` and `inset-be-*` are not supported.

### Tags in a message

- `t` refuses a key with tags, and `t.rich` a key without. Every tag needs its function, which returns a
  `<span>` or a `<link>`. The result fits only in a `<text>` or `<span>`.
- A translation may reorder and nest the tags, but not add, drop or rename one.
- A tag must hold words. `<br/>`, an empty tag and a tag around the whole message fail the build.
- The words of a tag keep their own direction, as an argument does.

### More of `format`

- It uses the device's time zone and clock (`env.timeZone`, `env.hourCycle`). A component that calls it
  in render runs again when these change.
- There are also `duration`, `bitRate`, and `in(language)` for a sample in another language.
- `Intl` exists, but on some platforms it follows the operating system's language, not the page's.
- `dateParts` and `fromDateParts` convert between a moment and a date on the calendar in a time zone:
  `env.timeZone`, or another that `isTimeZone` accepts.

### Which text is refused

The rule covers text in JSX, and `aria-label`, `aria-valuetext`, `placeholder`, `alt` and a page's
`title` when they are written out with letters (`VIEW_TEXT_LITERAL`). `lingxia dev` only warns, once.
Symbols and numbers pass. `translate="no"` covers the element, all in it and its own labels. It works on
components too, and never reaches the page.

### Words of a component library

A library brings its own words, in `messages/<language>.json` files in the same format. `en` is the
source, and every key begins with the library's `@namespace.`. Its `package.json` names the source:
`"lingxia": { "messages": "./messages/en.json" }`. `lingxia gen i18n --package <dir>` compiles them to
`src/i18n/words.ts`, and the library reads a word with `packageText`, in render or in a handler:

```ts
import { packageText } from '@lingxia/view';
import words from './words';

export const acmeText = (
  key: `@acme.${string}`,
  args?: Readonly<Record<string, unknown>>,
) => packageText(words, key, args);
```

`packageText(words, '@acme.close')` gives the word in the page's language. If the lxapp's own catalog has
the key, that one wins. Then comes the library's word, and last the library's source language.
