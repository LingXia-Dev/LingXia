import { PUBLIC_URL } from '~/lib/url';

export const GET = () => new Response(`User-agent: *\nAllow: /\n\nSitemap: ${PUBLIC_URL}sitemap-index.xml\n`);
