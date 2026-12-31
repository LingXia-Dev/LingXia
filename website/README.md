# LingXia website

The marketing site for [LingXia](../Readme.md) — a polished, bilingual (EN / 中文)
landing page built with **Astro 7** and **Tailwind CSS v4**, ready for static hosting.

## Develop

```bash
cd website
npm install
npm run dev      # http://localhost:4321/
```

| Command           | Action                                      |
| ----------------- | ------------------------------------------- |
| `npm run dev`     | Start the dev server with HMR               |
| `npm run build`   | Build the static site to `dist/`            |
| `npm run preview` | Serve the production build locally          |

`dev` / `build` run the generators first, so the published references track HEAD:

- `scripts/gen-logic-api.mjs` reads `packages/lingxia-logic` → `src/content/docs/reference/api/`
- `scripts/gen-view-docs.mjs` copies `docs/view` → `src/content/docs/view/` and `reference/view/`

Both outputs are gitignored; edit the sources, never the copies.

`src/lib/release.ts` reads the LingXia and Liuli versions and the component counts from
`packages/` at build time, so the landing page never states them by hand.

## Real frames

Everything that looks like a screen or a terminal on the landing page is recorded, not drawn:

- `src/assets/frames/*.webp` and `public/loops/*` — the lxapp in `capture/`, in the Runner at a device's full
  density. `capture/scripts/record.sh` records them from a running session, and
  `capture/scripts/frames.mjs` (needs `ffmpeg`) turns them into the page's files.
  `capture/scripts/sheet.sh` records one lxapp opening another, in a Runner copy of yours.
  `capture/scripts/games.sh` records the games of `examples/lingxia-game`; it says how to set up the copy.
- `src/assets/screens/jinshu-*.webp` — `JinshuEditor` on a short document in each language.
- `capture/pages/packing/` — the code sample: the page on the picture beside it, imported as it is.
- `src/samples/session.ts` — an `lxdev` session on that page.

Record them again when the look or the output changes. No picture may show personal data or an address.
Drawn instead: the phone bodies, status bars and window bars around the frames, the record covers
(`node capture/scripts/covers.mjs`), and the lake scenes (`node capture/scripts/scenes.mjs`), which the lxapp shows and the hero
stands on, and the shell preview, a schematic of the hosts' layout rules.

## Structure

```text
website/
├─ astro.config.mjs        # site address + base path
├─ capture/                # the lxapp on the pictures, and the scenes it shows
├─ src/
│  ├─ pages/
│  │  ├─ index.astro       # English (served at /)
│  │  ├─ zh/index.astro    # 中文 (served at /zh/)
│  ├─ content/docs/        # Starlight guides (EN / 中文) + generated references
│  ├─ components/          # Landing sections + shared UI
│  │  └─ Landing.astro     # composes every section for a given language
│  ├─ layouts/Base.astro   # <head>, SEO/OG, fonts
│  ├─ i18n/ui.ts           # ALL copy, keyed by language (en / zh)
│  ├─ lib/                 # base-aware links, release facts, shell layout rules
│  ├─ samples/             # the recorded lxdev session
│  └─ styles/global.css    # Tailwind v4 theme tokens + brand styles
│                          # (starlight.css carries them into the docs)
└─ public/                 # favicon, social card, response headers
```

## Editing content

Landing-page copy lives in [`src/i18n/ui.ts`](src/i18n/ui.ts), keyed by language.
Edit the `en` and `zh` objects together — components read from `t = ui[lang]`.

Human guides live in `src/content/docs/guide/` and
`src/content/docs/zh/guide/`; keep those trees in parity. The Logic JS API is
generated from `@lingxia/logic` by `scripts/gen-logic-api.mjs`, and the View
language guide and reference come from `docs/view`; edit those sources, not the
generated Markdown.

Add a marketing language by extending `ui`, `LANGS`, and adding a
`src/pages/<lang>/index.astro` that renders `<Landing lang="<lang>" />`. A docs
locale also needs a Starlight locale entry and a matching content tree.

## Brand / design tokens

Colors, fonts, and effects are defined as Tailwind v4 `@theme` tokens in
[`src/styles/global.css`](src/styles/global.css):

- **Paper / Line** — white page, a cool grey band and hairlines
- **Ink** — text, code and the dark band (`--color-ink-*`)
- **Jade** — the accent, the "spark in the vessel" (`--color-jade-*`)
- **Dusk and night** — the hero and the Look section, in the colours of the lake scenes
- Fonts: Inter, with its display cut for headings · JetBrains Mono (code),
  all self-hosted via `@fontsource` (no external requests)

## Brand assets

The mark is 凵, the open vessel of 匣, holding a rising jade pearl (灵). Masters and their
construction are in [`design/`](../design/README.md); this site carries copies.

| Asset | Where | Source |
| ----- | ----- | ------ |
| Logo | `src/components/Logo.astro` | `design/app-icon/icon-vessel-glyph.svg` |
| Favicon | `public/favicon.svg` | same geometry on an ink tile |
| Social card | `public/og.png` | `design/og/og-source.html`, rendered at 1200×630 |

## Deployment

The site is a static build, served by Cloudflare at `https://www.lingxia.app`. Publishing is not automated: the account,
custom domain and rollback procedure are operational runbooks kept outside this repository.

```bash
npm ci && npm run build        # website/dist/, the folder to publish
```

The build reads the repository around it (`packages/`, `docs/view/`, `install.sh`), so build from a full checkout.
It is a classic Cloudflare Pages project, because the domain's DNS lives in another account, which Workers does not allow.
Upload from an empty folder: inside the project wrangler rewrites it for Workers.

```bash
cd "$(mktemp -d)" && npx wrangler pages deploy <checkout>/website/dist --project-name lingxia --branch main
```

`public/_headers` sets the cache of hashed files and the type of `install.ps1`. For another address, pass it to the build; every link goes
through `withBase()` in `src/lib/url.ts` and follows:

```bash
SITE_URL=https://example.com BASE_PATH=/docs npm run build
```

