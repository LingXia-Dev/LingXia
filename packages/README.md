# packages

- `lingxia-bridge`: Web runtime package for LxApp bridge and host integration.
- `lingxia-webview`: What WebView pages import: the page API (`@lingxia/webview`), React hooks and `<Canvas>` (`@lingxia/webview/react`), the `<script>` build (`/global`) and the Tailwind role preset (`/tailwind.css`).
- `lingxia-logic`: What lxapp Logic imports (`lx`, `defineApp`, `definePage`) and every generated API type, mock and automation type.
- `lingxia-test`: Authoring SDK and clock for lxapp tests (`test`, locators, `expect`). Run by `lxdev test`.

## Release

Use the unified release scripts from repository root:

```bash
scripts/release/main.sh doctor
scripts/release/main.sh npm --package all --dry-run
scripts/release/main.sh npm --package all --publish
```

Or run package-specific release:

```bash
scripts/release/npm.sh --package bridge --publish
scripts/release/npm.sh --package webview --publish
scripts/release/npm.sh --package types --publish
scripts/release/npm.sh --package test --publish
```
