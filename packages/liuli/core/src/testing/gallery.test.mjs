import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { points, render } from '@lingxia/view/testing/wire';
import { argumentsOf, galleryCatalogues, galleryMessages } from './gallery-messages.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const gallery = resolve(dirname(fileURLToPath(import.meta.url)), '../../../gallery');
// Home, the categories, then each entry: the order home reads in.
const { entries, galleryCategories } = await import(resolve(gallery, 'components/catalog.generated.ts'));
const pages = ['home', ...galleryCategories.map(category => category.page), ...entries.map(entry => entry.page)]
  .map(name => ({ name, path: `pages/${name}/index` }));

// Device tests find a gallery page's elements by test id, so ids must not repeat across its examples.
for (const page of pages) {
  test(`gallery ${page.name}: every test id on the page is unique`, async () => {
    const screen = await render(resolve(gallery, `${page.path}.tsx`), {}, { root: gallery, messages: galleryMessages() });
    const ids = screen.queryAll(node => Boolean(node.testId)).map(node => node.testId);
    const repeated = ids.filter((id, index) => ids.indexOf(id) !== index);
    assert.deepEqual(repeated, []);
  });
}

const tilesOf = async path => {
  const screen = await render(resolve(gallery, path), {}, { root: gallery, messages: galleryMessages() });
  return screen.queryAll(node => node.testId?.startsWith('open-')).map(node => node.testId.slice('open-'.length));
};
const categoryPages = pages.map(page => page.name).filter(name => name.startsWith('category-'));
const leafPages = pages.map(page => page.name).filter(name => name !== 'home' && !name.startsWith('category-'));

// Home is an index: one card per category page, in catalog order.
test('gallery home: one card per category, in catalog order', async () => {
  assert.deepEqual(await tilesOf('pages/home/index.tsx'), categoryPages);
});

// Every other page is reached from exactly one category page, and the categories read in catalog order.
test('gallery categories: every page sits in exactly one category', async () => {
  const reached = [];
  for (const category of categoryPages) reached.push(...await tilesOf(`pages/${category}/index.tsx`));
  assert.deepEqual(reached, leafPages);
});

// Every component in the catalog is listed once in the generated index the home page searches.
test('gallery index: every catalog component appears exactly once', () => {
  const catalog = JSON.parse(readFileSync(resolve(gallery, '../core/catalog.json'), 'utf8')).components.map(entry => entry.name);
  const index = readFileSync(resolve(gallery, 'components/catalog.generated.ts'), 'utf8');
  const listed = [...index.matchAll(/"name": "([^"]+)"/g)].map(match => match[1]);
  for (const name of catalog) assert.equal(listed.filter(each => each === name).length, 1, name);
});

// The device spec walks home → category → page from its own lists; keep them equal to the gallery.
// The device specs are local and untracked, so this is skipped where they are absent.
const deviceSpec = resolve(gallery, 'zz-tests/gallery.test.ts');
test('gallery device spec: walks every category and page', { skip: !existsSync(deviceSpec) }, async () => {
  const spec = readFileSync(deviceSpec, 'utf8');
  const block = spec.match(/const categories: Record<string, string\[\]> = \{([\s\S]*?)\n\};/)[1];
  const walked = Object.fromEntries([...block.matchAll(/'([a-z-]+)': \[([^\]]*)\]/g)].map(([, category, list]) => [category, [...list.matchAll(/'([a-z-]+)'/g)].map(match => match[1])]));
  const expected = {};
  for (const category of categoryPages) expected[category] = await tilesOf(`pages/${category}/index.tsx`);
  assert.deepEqual(walked, expected);
});

test('gallery home: search lists matches by name, summary or category, and says when nothing matches', async () => {
  const screen = await render(resolve(gallery, 'pages/home/index.tsx'), {}, { root: gallery, points: true, messages: galleryMessages() });
  screen.type(screen.getByTestId('home-search'), 'date');
  const results = () => screen.queryAll(node => node.testId?.startsWith('result-')).map(node => node.testId.slice('result-'.length));
  assert.ok(results().includes('date-input'));
  assert.equal(screen.queryAll(node => node.testId?.startsWith('open-category-')).length, 0);
  screen.type(screen.getByTestId('home-search'), 'overlays');
  assert.deepEqual(results(), ['dialog', 'menu', 'tooltip', 'info-tip', 'action-sheet', 'popover', 'command-palette', 'tour']);
  screen.type(screen.getByTestId('home-search'), 'zzzz');
  assert.equal(results().length, 0);
  screen.getByTestId('home-no-results');
});

test('gallery home: a table of contents in three groups, each row with its icon, line and count; nothing is dated', async () => {
  const screen = await render(resolve(gallery, 'pages/home/index.tsx'), {}, { root: gallery, points: true, messages: galleryMessages() });
  const lists = screen.queryAll(node => node.props.role === 'list');
  assert.deepEqual(lists.map(list => list.props.ariaLabel), ['Foundations', 'Components', 'Patterns']);
  assert.deepEqual(lists.map(list => list.children.length), [1, categoryPages.length - 2, 1]);
  const row = screen.getByTestId('open-category-inputs');
  assert.deepEqual([row.tag, row.props.link], ['button', 1], 'a phone row links to its page');
  const [slot, text, count, chevron] = row.children;
  const icon = slot.children[1];
  assert.deepEqual([icon.props.width, icon.props.background], [32, 'accent-soft'], 'one tint for every row');
  assert.equal(text.children[1].text, 'Text, dates and amounts', 'a line short enough to stay on one line of a phone');
  assert.match(count.children[0].text, /^\d+$/);
  assert.equal(chevron.tag, 'vector');
  assert.equal(screen.queryAll(node => /^new-/.test(node.testId ?? '') || node.text === 'New').length, 0);
  const catalog = readFileSync(resolve(gallery, 'components/catalog.generated.ts'), 'utf8');
  assert.equal(/export const newest|"(since|status)":/.test(catalog), false, 'the catalog carries no dates or statuses');
});

test('gallery motion: each control plays what its caption says', async () => {
  const screen = await render(resolve(gallery, 'pages/motion/index.tsx'), {}, { root: gallery, points: true, messages: galleryMessages() });
  const said = text => screen.queryAll(node => node.text === text).length > 0;
  // A transition reaches the screen as JSON text; its duration is a theme step.
  const motion = node => points(wire(node.props.transition));
  const named = label => screen.queryAll(node => node.props.ariaLabel === label && node.tag !== 'text')[0];
  // Press: the fill eases out in 150 ms.
  assert.equal(motion(screen.getByTestId('press-primary')).durationMs, 150);
  screen.press(screen.getByTestId('press-primary'));
  assert.ok(said('Saved'));
  // Enter: a replay mounts the panel anew, which starts from its starting style again.
  const panel = screen.getByTestId('enter-panel');
  assert.deepEqual([motion(panel).durationMs, Boolean(panel.props.stateStyles?.starting)], [200, true]);
  screen.press(screen.getByTestId('replay-enter'));
  assert.notEqual(screen.getByTestId('enter-panel').key, panel.key);
  // Dialog: opens, and an action closes it.
  screen.press(screen.getByTestId('open-dialog'));
  assert.ok(said('Turn on backups?'));
  screen.press(named('Turn on'));
  assert.ok(!said('Turn on backups?'));
  // Menu: opens and its item answers.
  screen.press(screen.getByTestId('open-menu'));
  screen.press(named('Rename'));
  assert.ok(said('Chose Rename'));
});

// The gallery runs in Chinese: every key the source has is translated with the same arguments, and a
// page title names a key rather than one text for every language.
test('gallery catalogues: zh translates every source key with the same arguments; page titles are keys', () => {
  const catalogues = galleryCatalogues();
  assert.deepEqual(Object.keys(catalogues), ['en', 'zh']);
  assert.deepEqual(Object.keys(catalogues.zh).sort(), Object.keys(catalogues.en).sort());
  for (const [key, message] of Object.entries(catalogues.en)) assert.deepEqual(argumentsOf(catalogues.zh[key]), argumentsOf(message), key);
  // The title in a page's `config`: its catalogue key, or null for literal text.
  const titleKey = path => readFileSync(resolve(gallery, path), 'utf8').match(/^export const config = .*\btitle: \{ message: '([^']+)' \}/m)?.[1] ?? null;
  for (const page of pages) {
    const key = titleKey(`${page.path}.tsx`);
    if (key) assert.ok(key in catalogues.en, `${page.name}: ${key}`);
  }
  for (const name of [...categoryPages, 'colour', 'sign-in', 'list-and-detail'])
    assert.ok(titleKey(`pages/${name}/index.tsx`), `${name}'s title follows the language`);
});

test('gallery in Chinese: home, a category page and the workspace read from the zh catalogue', async () => {
  const zh = { env: { language: 'zh-CN' } };
  const home = await render(resolve(gallery, 'pages/home/index.tsx'), zh, { root: gallery, messages: galleryMessages() });
  assert.deepEqual(home.queryAll(node => node.props.role === 'list').map(list => list.props.ariaLabel), ['基础', '组件', '模式']);
  home.getByText('灵匣 GPU 页面的设计系统。');
  home.type(home.getByTestId('home-search'), 'zzzz');
  home.getByText('没有匹配项');
  home.type(home.getByTestId('home-search'), '列表与详情');
  assert.ok(home.queryAll(node => node.testId === 'result-list-and-detail').length, 'a search finds a guide by its shown name');
  const category = await render(resolve(gallery, 'pages/category-actions/index.tsx'), zh, { root: gallery, messages: galleryMessages() });
  category.getByText('发起操作，或打开、关闭某项设置的按钮。');
  category.getByText('5 个组件');
  const desk = await render(resolve(gallery, 'pages/home/index.tsx'), { env: { language: 'zh-CN', sizeClass: 'regular', viewport: { width: 1280, height: 800 } }, data: { page: 'category-inputs' } }, { root: gallery, messages: galleryMessages() });
  assert.equal(desk.getByTestId('gallery-title').text, '输入');
  desk.getByText('概览');
});

// A translation names the English it translated by hash: changed English or a dropped key fails here,
// and a key not yet translated only counts.
test('gallery docs: every translation still translates its English, and none is orphaned', () => {
  const dir = resolve(gallery, 'i18n/docs');
  const english = JSON.parse(readFileSync(resolve(dir, 'en.json'), 'utf8'));
  for (const language of ['zh']) {
    const translated = JSON.parse(readFileSync(resolve(dir, `${language}.json`), 'utf8'));
    const orphans = Object.keys(translated).filter(key => !(key in english));
    const stale = Object.entries(translated).filter(([key, entry]) => key in english && entry.source !== english[key].source).map(([key]) => key);
    assert.deepEqual(orphans, [], `${language}: keys the English no longer has; run node scripts/generate.mjs`);
    assert.deepEqual(stale, [], `${language}: the English changed since these were translated; translate them again and copy the new source`);
    const untranslated = Object.keys(english).filter(key => !(key in translated)).length;
    if (untranslated) console.log(`gallery docs ${language}: ${untranslated} of ${Object.keys(english).length} not yet translated`);
  }
});

test('gallery docs: a component page shows its translated lead in Chinese and the English elsewhere', async () => {
  const translated = JSON.parse(readFileSync(resolve(gallery, 'i18n/docs/zh.json'), 'utf8'))['Button.lead'].text;
  const english = JSON.parse(readFileSync(resolve(gallery, 'i18n/docs/en.json'), 'utf8'))['Button.lead'].text;
  const open = language => render(resolve(gallery, 'pages/button/index.tsx'), { env: { language } }, { root: gallery, messages: galleryMessages() });
  (await open('zh-CN')).getByText(translated);
  (await open('en-US')).getByText(english);
});
