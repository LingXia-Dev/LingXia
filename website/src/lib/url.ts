// Base-aware URL helper.
// Astro does NOT auto-prepend `base` to plain href/src strings, so every internal
// link and local asset goes through this. Change `base` in astro.config.mjs (e.g.
// to '/' for a custom domain) and all links follow automatically.
const BASE = import.meta.env.BASE_URL; // "/" unless BASE_PATH is set

/** Prefix an absolute-from-root path with the configured base path. */
export function withBase(path = '/'): string {
  const b = BASE.endsWith('/') ? BASE.slice(0, -1) : BASE;
  const p = path.startsWith('/') ? path : `/${path}`;
  return `${b}${p}` || '/';
}

export const GITHUB_URL = 'https://github.com/LingXia-Dev/LingXia';
export const GITHUB_RAW =
  'https://raw.githubusercontent.com/LingXia-Dev/LingXia/main';
export const RELEASES_URL = `${GITHUB_URL}/releases`;
export const RONG_URL = 'https://lingxia-dev.github.io/Rong/';
/** The site serves the repository's install scripts itself (src/pages/install.*.ts). */
export const PUBLIC_URL = `${import.meta.env.SITE}${withBase('/')}`.replace(/(?<!:)\/+/g, '/');
export const INSTALL_CMD = `curl -fsSL ${PUBLIC_URL}install.sh | sh`;
export const INSTALL_CMD_WINDOWS = `irm ${PUBLIC_URL}install.ps1 | iex`;

/** Link to a repository document that is not part of the website guide. */
export function repositoryDocUrl(rel: string): string {
  return `${GITHUB_URL}/blob/main/${rel}`;
}

/** Base-aware route to a translated website guide page. */
export function guideUrl(lang: 'en' | 'zh', slug: string): string {
  return withBase(`${lang === 'zh' ? '/zh' : ''}/guide/${slug}`);
}
