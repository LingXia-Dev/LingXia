# RTL and i18n

```json i18n/en-US.json
{
  "settings.title": { "defaultMessage": "Settings", "description": "Heading of the settings page." },
  "settings.account": { "defaultMessage": "Account", "description": "Settings row." },
  "settings.language": { "defaultMessage": "Language", "description": "Settings row." },
  "feedback.email": { "defaultMessage": "Email", "description": "Label of the feedback form's email field." },
  "terms.read": { "defaultMessage": "Read the <link>terms</link> before you <b>sign</b>, {name}.", "description": "Above the sign button." }
}
```

```tsx
import { t, type VectorPath } from '@lingxia/view';

const chevron: VectorPath[] = [{ d: 'M9 6l6 6-6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2 }];

export function render() {
  return (
    <page className="p-4 gap-2">
      <text role="heading" className="text-xl font-semibold text-start">{t('settings.title')}</text>
      {[t('settings.account'), t('settings.language')].map(label => (
        <button key={label} onClick={() => {}} className="rounded-xl bg-surface text-text ps-4 pe-2 py-3">
          <view className="flex-row items-center gap-3">
            <text className="grow text-start text-sm">{label}</text>
            <vector aria-hidden paths={chevron} className="w-5 h-5 text-faint rtl:-scale-x-100" />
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

## Direction

`env.direction` is `'rtl'` when the display language is written right to left (Arabic, Hebrew,
Persian, Urdu, …), otherwise `'ltr'`. Every element inherits it. `dir="rtl"` or `dir="ltr"` on an element
sets the direction of its subtree, for content whose direction does not follow the UI language (phone
numbers, code, a quoted message). `dir="auto"` takes the direction of the first strong character of the
element's content, as in HTML, for user text such as a chat message; an editor follows the text typed.

In a right-to-left subtree, rows run from right to left, grid columns are placed from the right, and
`text-start` aligns right. Horizontal scrolls start at their right edge.

## Logical properties

Use flow-relative utilities for anything that depends on reading direction:

| Logical | Physical equivalent in LTR |
| --- | --- |
| `ps-*`, `pe-*` | `pl-*`, `pr-*` |
| `ms-*`, `me-*` | `ml-*`, `mr-*` |
| `start-*`, `end-*` | `left-*`, `right-*` |
| `border-s-*`, `border-e-*` | `border-l-*`, `border-r-*` |
| `rounded-s-*`, `rounded-e-*`, `rounded-ss-*`, `rounded-se-*`, `rounded-es-*`, `rounded-ee-*` | the matching corners |
| `text-start`, `text-end` | `text-left`, `text-right` |

They stay logical until the host lays out the frame and resolve against each node's own direction, so a
language change mirrors the page without your code doing anything. Physical utilities (`pl-*`, `left-*`,
`text-left`) stay physical. When an element sets both for the same side, the logical one wins.
`space-x-*` and `divide-x` are logical already.

`*-block` utilities (`pbs-*`, `mbe-*`) map to top and bottom; `inset-bs-*`/`inset-be-*` are not supported.

## `rtl:` and `ltr:`

`rtl:` and `ltr:` match an element's inherited direction, including a `dir` override, the way `dark:`
matches the theme. Use them for what logical properties cannot express, chiefly mirroring icons that
point along the reading direction:

```tsx
import { type VectorPath } from '@lingxia/view';

const back: VectorPath[] = [{ d: 'M15 6l-6 6 6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2 }];

export function render() {
  return (
    <page dir="rtl" className="p-4">
      <button onClick={() => {}} aria-label="Back" className="self-start p-3 text-text">
        <vector aria-hidden paths={back} className="w-6 h-6 rtl:-scale-x-100" />
      </button>
    </page>
  );
}
```

Do not mirror icons that show real-world things (a clock, a play button, a check mark).

## Display language

`env.language` is the BCP 47 tag the page's text is in: the UI language narrowed to the `languages`
your lxapp.json lists (`["en", "ar"]`: `ar-EG` gives `ar`, `ja-JP` gives `en`). The page re-renders
when it changes.
It is also the shaping locale and sets `env.direction`, so Han characters use the regional face the
text's language expects.

Put your text in `i18n/<tag>.json` catalogs, one per language in `languages`, and render it with
`t('settings.title')` from `@lingxia/view`: `t` picks the catalog for `env.language` and
re-renders on a switch. Logic shows text natively with `lx.app.t`. The navigation bar title names a
key the same way:

```json
{ "navigationBar": { "title": { "message": "title.settings" } } }
```

A sentence with styled or pressable words stays one message, so each language can order it. Its
tags (`terms.read` above) name the runs, and `t.rich` turns each tag into a `<span>` or `<link>`
beside the message's arguments:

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

`t.plain` gives the same sentence without its tags, for `aria-label` and other props. `t` refuses a
key with tags and `t.rich` a key without; every tag needs its function, and the runs fit only in a
`<text>` or `<span>`. A translation may reorder and nest the tags but not add, drop or rename one.
A tag always wraps words: `<br/>`, an empty tag, or a tag around the whole message fails the build.
Each tag's runs keep their own direction, as an argument does.

### Words of a component library

A component library ships its own words: `messages/<language>.json` catalogs in the lxapp's format,
`en` the source, every key under the library's `@namespace.`, with the source named in its
`package.json` as `"lingxia": { "messages": "./messages/en.json" }`. `lingxia gen i18n --package <dir>`
compiles them to `src/i18n/words.ts`, and the library reads a word with `packageText`:

```ts
import { packageText } from '@lingxia/view';
import words from './words';

export const acmeText = (key: `@acme.${string}`, args?: Readonly<Record<string, unknown>>) => packageText(words, key, args);
```

`packageText(words, '@acme.close')` gives the word in the page's language: the lxapp's own catalog
entry for the key when it has one, else the library's, else the library's source language. In render
or a handler, as `t`.

## Numbers, dates and lists

`format` from `@lingxia/view` writes values the way the page's language does, in the device's time
zone and hour cycle (`env.timeZone`, `env.hourCycle`), and a component that calls it in render
re-renders when they change:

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

`date` takes a named shape (`short`, `monthDay`, `time`, `dateTime`, …), not `Intl` options, so
every language gets its own order; `duration`, `bitRate` and `in(language)` (a sample in another
language) complete it. A number inside a sentence belongs in the message (`{count, number}`), so the
translation places it. `Intl` exists too, but a bare `Intl` formatter follows the operating system's
locale on some platforms, not the page's language. `dateParts` and `fromDateParts` convert between an
instant and a wall-clock date in a time zone (`env.timeZone`, or one `isTimeZone` accepts).

## Text that is not translated

When lxapp.json lists more than one language, the build refuses text written in one of them:
JSX text, and `aria-label`, `aria-valuetext`, `placeholder`, `alt` or a page `title` given as a
literal with letters (`VIEW_TEXT_LITERAL`; `lingxia dev` warns once instead). Symbols and numbers
pass. Text that reads the same in every language, such as a product name, a code or a sample of
one script, is marked `translate="no"`; the mark covers the element's subtree and its own labels,
works on components too, and never reaches the page:

```tsx
import { t } from '@lingxia/view';

export function render() {
  return (
    <page className="gap-3 p-4">
      <text translate="no">LingXia</text>
      <input translate="no" aria-label={t('feedback.email')} placeholder="you@example.com" className="border border-line-strong" />
    </page>
  );
}
```
