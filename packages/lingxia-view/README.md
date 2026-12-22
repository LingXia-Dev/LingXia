# `@lingxia/view`

Authoring runtime, JSX types, compiler, and Node test harness for LingXia GPU Views.

## Entrypoints

- `@lingxia/view` — JSX elements (`<page>`, `<view>`, `<text>`, `<button>`, `<List>`, `<canvas>`, `<video>`, `<webview>`, …), state and resource hooks (`useLocal`, `useRead`, `useAction`, `useChannel`, `useEnv`, `useView`), localization (`t`, `packageText`, `errorText`), and utilities (`cx`, `haptics`, `copy`).
- `@lingxia/view/theme` — the default palette (`defaultPalette`) and the slot a role takes on a surface (`roleUnder`).
- `@lingxia/view/testing` — accessible role/text/test-id Node test harness (`render`, `defaultEnv`).
- `@lingxia/view/compiler` — GPU View page compiler and static auditor (`buildPages`, `audit`).

## Minimal Page

```tsx
import { useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const open = useLocal(false);
  return (
    <page className="p-4 gap-3">
      <text role="heading" aria-level={1}>{String(data.title ?? '')}</text>
      <button onClick={() => open.set(v => !v)}>Toggle</button>
    </page>
  );
}
```

## Testing Views in Node

```ts
import { render } from '@lingxia/view/testing';

const screen = await render('./pages/home/index.tsx', {
  data: { title: 'Hello' },
});
screen.click(screen.getByRole('button', { name: 'Toggle' }));
```

Offline API documentation is bundled in `api.json` and searchable via `lingxia api <query>`.
