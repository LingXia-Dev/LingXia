# __APP_DISPLAY_NAME__

A LingXia lxapp: each page is Logic (`pages/*/index.ts`) and a GPU View (`pages/*/index.tsx`).
Views use `@liulidesign/core` components and text from `i18n/en.json`.
Pages follow the app's theme. Run `lingxia theme new` to give this lxapp its own colors.

```bash
lingxia ui search date range        # find a part by what the user sees
lingxia ui info Button              # its props and doc
lingxia ui patterns                 # whole pages: settings, sign-in, dashboard, ...
lingxia ui scaffold settings prefs  # write one as pages/prefs/ with its keys and tests
```

```bash
lingxia dev            # run it; type errors show as you save
lingxia check          # every type error and build refusal, without building
```

`lingxia build` fails on type errors too (`--no-typecheck` skips the check). `tsc -b` at the project
root also works: the View reads the Logic's types from what it builds. The `tsconfig.*.json` files
extend bases the CLI writes into `.lingxia/` (not checked in); `npm install` writes them through its
`prepare` script, and so do `lingxia check`, `gen types`, `dev` and `build`.
