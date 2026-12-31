# Pages and components

A page is a folder with a View in it. This one shows a list and lets people tick things off:

```tsx data={"items":[{"id":"a","title":"Milk","done":false},{"id":"b","title":"Bread","done":true}]}
import { useLocal, type Child } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  return (
    <page className="p-4 gap-3">
      <Card title="Groceries">
        {data.items.map(item => (
          <Row
            key={item.id}
            title={item.title}
            done={item.done}
            onToggle={() => actions.toggle({ id: item.id })}
          />
        ))}
      </Card>
    </page>
  );
}

function Card({ title, children }: { title: string; children?: Child }) {
  return (
    <view className="rounded-xl border border-line p-4 gap-2">
      <text className="text-base font-semibold">{title}</text>
      {children}
    </view>
  );
}

function Row({
  title,
  done,
  onToggle,
}: {
  title: string;
  done: boolean;
  onToggle: () => void;
}) {
  const expanded = useLocal(false);
  return (
    <view className="gap-1">
      <view className="flex-row items-center gap-2">
        <checkbox value={done} onChange={onToggle} aria-label={title} />
        <button
          onClick={() => expanded.set(!expanded.value)}
          className="grow p-0 bg-transparent"
        >
          <text className={done ? 'text-sm line-through text-faint' : 'text-sm'}>
            {title}
          </text>
        </button>
      </view>
      {expanded.value && (
        <text className="text-xs text-muted">Tap the box to mark it done.</text>
      )}
    </view>
  );
}
```

```ts
import { definePage } from '@lingxia/logic';

type Item = { id: string; title: string; done: boolean };

export default definePage({
  data: { items: [] as Item[] },
  actions: page => ({
    toggle({ id }: { id: string }) {
      page.update(d => {
        const item = d.items.find(item => item.id === id);
        if (item) item.done = !item.done;
      });
    },
  }),
});
```

## Make a page

Create a folder under `pages/` and put an `index.tsx` in it. The folder's name is the page's name, and
there is nothing to register. Add an `index.ts` when the page needs Logic.

`index.tsx` exports `render`, which returns what to show. It runs again whenever `data`, the
environment (`useEnv()`) or a local value changes.

- `data` is what Logic knows. You can read it, not change it.
- `actions` are what Logic can do. Each call returns a promise; see [State and data](state-and-data.md).

To set the title or the bars before Logic runs, export a `config`:

```ts
import type { PageConfig } from '@lingxia/view';

export const config = { title: 'Groceries' } satisfies PageConfig;
```

The build reads it without running your code, so write the values out.

## Begin with `<page>`

`render` returns one `<page>`. It keeps your content clear of the status bar and the keyboard. A
`<scroll>` or `<List>` placed directly in it fills the height that is left.

Inside, `<view>` is the box you use for everything. It puts its children in a column; `flex-row` makes
it a row.

The root must be a single element (`VIEW_ROOT`), so a fragment does not work there:

```tsx error VIEW_FRAGMENT
export function render() {
  return <><text>One</text><text>Two</text></>;
}
```

## Split a page into components

A component is a function that takes props and returns an element, or nothing. Write it at the top
level of a file and use it like a tag.

```tsx
import { useEnv, type Child } from '@lingxia/view';

function Section({ title, children }: { title: string; children?: Child }) {
  const env = useEnv();
  return (
    <view
      className={
        env.sizeClass === 'regular' ? 'flex-row gap-4 p-4' : 'gap-2 p-4'
      }
    >
      <text className="text-sm font-semibold">{title}</text>
      {children}
    </view>
  );
}

export function render() {
  return (
    <page>
      <Section title="Account">
        <text>Signed in</text>
      </Section>
    </page>
  );
}
```

`children` is what the caller put inside: nothing, one child or an array.

A component can get what it needs in three ways:

| It needs | Use |
| --- | --- |
| A few values | Props. This keeps a shared component independent of any page. |
| The page's data and actions | `useView<typeof page>()`, after `import type page from './index'`, or `'../index'` from a subfolder |
| Dark mode, language, size | `useEnv()`. It runs again only when a value it read changes. |

Give `useView` its type. Without it there are no actions, and a misspelled one is not caught.

## Show something only sometimes

- `{flag && <x/>}` shows nothing when `flag` is false, null, undefined or an empty string.
- Take care with numbers: `{count && <x/>}` shows a `0`. Write `{count > 0 && <x/>}`.
- A string or a number among elements becomes a `<text>`.

## Lists need keys

When you `map` over a list that can change order, give each item a `key`. The item then keeps its own
state, such as being expanded, when it moves. Two of the same key fail:

```tsx error VIEW_KEY
export function render() {
  return (
    <page>
      {['a', 'a'].map(id => <text key={id}>{id}</text>)}
    </page>
  );
}
```

`1` and `'1'` are the same key. Without a key, a child is known by its position.

## Group without a box

A fragment, `<>…</>`, groups children without adding a box around them. Use `<Fragment key>` when the
group is in a list, so that it moves as one:

```tsx
import { Fragment, useLocal } from '@lingxia/view';

function Term({ word, meaning }: { word: string; meaning: string }) {
  return (
    <>
      <text className="font-semibold">{word}</text>
      <text className="text-muted">{meaning}</text>
    </>
  );
}

export function render() {
  const words = useLocal([
    ['GPU', 'draws the page'],
    ['View', 'describes it'],
  ]);
  return (
    <page className="p-4 gap-1">
      {words.value.map(([word, meaning]) => (
        <Fragment key={word}>
          <Term word={word} meaning={meaning} />
        </Fragment>
      ))}
    </page>
  );
}
```

A `<List>` row, and a component inside `<text>`, still return a single element.

## Share a value with everything inside

When parts belong together, such as the choices of one control, passing props through every level is
tedious. A context hands a value to a whole subtree:

```tsx
import {
  createContext,
  useContext,
  useLocal,
  type Child,
  type Local,
} from '@lingxia/view';

const Selected = createContext<Local<string> | null>(null);

function Choice({ value }: { value: string }) {
  const selected = useContext(Selected);
  const on = selected?.value === value;
  return (
    <button onClick={() => selected?.set(value)} className={on ? 'bg-accent' : ''}>
      {value}
    </button>
  );
}

function Choices({ children }: { children?: Child }) {
  const selected = useLocal('a');
  return (
    <Selected.Provider value={selected}>
      <view className="flex-row gap-2">{children}</view>
    </Selected.Provider>
  );
}

export function render() {
  return (
    <page>
      <Choices>
        <Choice value="a" />
        <Choice value="b" />
      </Choices>
    </page>
  );
}
```

Create it at the top level of a file (`VIEW_CONTEXT` otherwise). To let the parts change the value,
provide a `Local` and `set` it in a handler. `useContext` gives the value of the nearest `Provider`, or the
one you passed to `createContext`. Only the components that read it run again, `List` rows
included. A `Provider` wraps exactly one element, and a value can be plain data, a function or a
handle.

## data-testid

Give an element a `data-testid` when a test must find it and it has no name of its own. It changes
nothing on screen and nothing for a screen reader. Where there is a name, prefer that: see
[Accessibility](accessibility.md).

## Details

### Native pages in an lxapp

Every page of an lxapp must export `render`, or none: one lxapp does not mix native and WebView pages.
`lxapp.json` does not say which it is. The lxapp depends on `@lingxia/view`.

```json
{ "appId": "groceries", "version": "1.0.0" }
```

### Where local state lives

A `useLocal` value belongs to one component in one place. It stays while the component stays, and
`{cond && <Banner />}` coming and going does not disturb its neighbors. A value that a render does
not declare is dropped, so one declared under a condition starts again when the condition returns. See
[how hooks keep their state](state-and-data.md#how-hooks-keep-their-state).

A component is known by its file and its name, also in a release build. That is why it must be declared
at the top level; keying by `Component.name` fails the build (`VIEW_KEY`).

### Working with the child you were given

For a component that takes a button and adds behavior to it:

```tsx
import {
  useLocal,
  childrenToArray,
  cloneElement,
  elementType,
  type Child,
} from '@lingxia/view';

function Disclosure({ children }: { children?: Child }) {
  const open = useLocal(false);
  const [trigger, ...body] = childrenToArray(children);
  if (elementType(trigger) !== 'button')
    throw Error('Disclosure takes a <button> first');
  return (
    <view className="gap-2">
      {cloneElement(trigger, {
        'aria-expanded': open.value,
        onClick: () => open.set(!open.value),
      })}
      {open.value && body}
    </view>
  );
}

export function render() {
  return (
    <page>
      <Disclosure>
        <button className="p-2">
          <text>Shipping</text>
        </button>
        <text>Ships in two days.</text>
      </Disclosure>
    </page>
  );
}
```

- `childrenToArray(children)` gives a flat array without empty values.
- `elementType(child)` is the tag name, the component itself, or `undefined` for text.
- `elementKey(child)` is the `key` it was written with. A wrapper around each child uses
  `key={elementKey(child) ?? index}` to keep the child's identity.
- `cloneElement(child, props)` returns the child with your props added. `className` is joined; `key`
  and `children` cannot change. The child keeps its state.
- If the child already has the handler you add, it throws `VIEW_PROP`, unless you name it in
  `{ override: [...] }`. You cannot read the child's own handler, so wrap the child when both must run.

### Ids

Every element takes an `id`, unique on the page (`VIEW_ID`). In a component, make it with `useId()`,
which is different for each use and each list row and stays the same between renders. A control can then
name its parts, as in `` `${id}-panel` ``.

### What a test can read

- An element's text is what it shows, or its descendants' text in order. An editor's text is its value.
- `[placeholder="…"]` finds an editor without a label.
- `data-*` props are attributes: `[data-mode="dark"]` and `[data-selected]` find by them, and
  `getAttribute` reads them (`true` reads as `""`). At most 16 per element, 64 KiB per page.
- `aria-pressed`, `-selected`, `-expanded`, `-busy`, `-invalid`, `-required` and `-checked` read as
  `"true"` or `"false"`, and `aria-activedescendant` as the id.
- `page.action(name, args)` calls an action as the View would, and resolves once its result is on
  screen. `page.data()` reads `data`.
- A page someone has left can still be read, but not clicked, filled or scrolled: that fails with
  `E_PAGE_NOT_READY` until it is shown again.
