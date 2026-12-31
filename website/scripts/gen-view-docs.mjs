// Publishes the View language docs (docs/view in this repository) as Starlight pages under
// src/content/docs/view/: the overview, one page per guide chapter, and the schema-generated
// reference (under reference/view/). Output is a build artifact (gitignored); edit docs/view, never the copies.

import { fileURLToPath } from 'node:url';
import { dirname, join, posix } from 'node:path';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';

const __dirname = dirname(fileURLToPath(import.meta.url));
const source = join(__dirname, '../../docs/view');
const docsDir = join(__dirname, '../src/content/docs');
const outDirs = ['view', 'reference/view'].map((d) => join(docsDir, d));

// Sidebar order; a chapter added to or dropped from docs/view fails the build here.
const CHAPTERS = [
  'pages-and-components', 'layout', 'styling', 'glass', 'theme', 'text', 'images-and-vectors', 'canvas', 'video-and-web',
  'inputs-and-forms', 'lists-and-scrolling', 'state-and-data', 'interaction', 'overlays',
  'accessibility', 'rtl-and-i18n', 'motion', 'diagnostics', 'limits-and-compatibility',
  'coming-from-react',
];
const REFERENCE = ['elements', 'styles', 'utilities', 'variants', 'limits', 'errors', 'environment', 'semantics'];

// Source file (relative to docs/view) → page path (relative to the site root, no slashes).
const pages = new Map([
  ['README.md', 'view'],
  ['reference/', 'reference/view'],
  ...CHAPTERS.map((c) => [`guide/${c}.md`, `view/${c}`]),
  ...REFERENCE.map((r) => [`reference/${r}.md`, `reference/view/${r}`]),
]);

for (const file of pages.keys()) {
  if (!file.endsWith('/') && !existsSync(join(source, file))) {
    throw new Error(`[gen-view-docs] docs/view/${file} is gone; update CHAPTERS/REFERENCE`);
  }
}

/** Rewrites a docs/view relative link into a site-relative one, or fails on a dead link. */
function rewriteLink(from, href) {
  if (/^[a-z]+:|^#|^\//i.test(href)) return href;
  const [path, hash] = href.split('#');
  const resolved = posix.normalize(posix.join(posix.dirname(from), path));
  const target = pages.get(resolved) ?? pages.get(resolved + '/');
  if (!target) throw new Error(`[gen-view-docs] docs/view/${from} links to ${href}, which the site does not publish`);
  let rel = posix.relative(pages.get(from), target);
  rel = rel ? `${rel}/` : './';
  return hash ? `${rel}#${hash}` : rel;
}

function transform(from, markdown, order) {
  const lines = markdown.replace(/\r/g, '').split('\n');
  let title = '';
  let inFence = false;
  let inCode = false;
  let refused = false;
  const body = [];
  for (const line of lines) {
    if (line.startsWith('```')) {
      inFence = !inFence;
      // Fence metadata is for the doc tests; a reader needs only the language, and to see that code is refused.
      const code = inFence && line.match(/^```\w+ error (VIEW_\w+)/)?.[1];
      if (code) body.push('<div class="refused">', '');
      body.push(inFence ? line.split(/\s+/)[0] + (code ? ` title="Refused: ${code}"` : '') + (line === '```text' ? ' wrap' : '') : line);
      if (code) refused = true;
      else if (!inFence && refused) { body.push('', '</div>'); refused = false; }
      continue;
    }
    if (!inFence && !title && line.startsWith('# ')) {
      title = line.slice(2).trim();
      continue;
    }
    if (inFence || line.startsWith('_Generated from the View schema')) {
      if (!inFence) continue;
      body.push(line);
      continue;
    }
    // Text inside inline code (which may span lines of a paragraph) is not a link.
    if (!line.trim()) inCode = false;
    body.push(line.split('`').map((part, i) => {
      if (i > 0) inCode = !inCode;
      return inCode ? part : part.replace(/\]\(([^)\s]+)\)/g, (_, href) => `](${rewriteLink(from, href)})`);
    }).join('`'));
  }
  if (!title) throw new Error(`[gen-view-docs] docs/view/${from} has no # title`);
  const quoted = JSON.stringify(title);
  const label = from === 'README.md' ? '\n  label: Overview' : '';
  return `---\ntitle: ${quoted}\neditUrl: false\nsidebar:\n  order: ${order}${label}\n---\n\n${body.join('\n').trim()}\n`;
}

for (const dir of outDirs) rmSync(dir, { recursive: true, force: true });
let order = 0;
for (const [file, page] of pages) {
  if (file.endsWith('/')) continue;
  const out = join(docsDir, `${page}${page === 'view' ? '/index' : ''}.md`);
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, transform(file, readFileSync(join(source, file), 'utf8'), order++));
}

// The reference's landing page, which docs/view links as `reference/`.
const refIndex = [
  '---', 'title: "View reference"', 'editUrl: false', 'sidebar:', '  order: 0', '  label: Overview', '---', '',
  'Generated from the View schema and the compiler, so it always matches the runtime.', '',
  ...REFERENCE.map((r) => {
    const text = readFileSync(join(source, `reference/${r}.md`), 'utf8');
    const title = text.match(/^# (.+)$/m)[1];
    const intro = text.split(/\n\s*\n/).find((p) => p && !p.startsWith('#') && !p.startsWith('_'))?.replace(/\s*\n\s*/g, ' ').split(/(?<=\.)\s/)[0] ?? '';
    return `- [${title}](./${r}/) — ${intro}`;
  }),
  '',
].join('\n');
writeFileSync(join(docsDir, 'reference/view/index.md'), refIndex);

console.log(`[gen-view-docs] ${pages.size} pages → src/content/docs/{view,reference/view}/`);
