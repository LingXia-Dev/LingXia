import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createLxMock, liveValue, mount, setLx } from '@lingxia/logic/testing';

const playerState = liveValue(
  Object.freeze({
    status: 'idle',
    queue: [],
    currentIndex: -1,
    positionMs: 0,
    durationMs: 0,
    playbackRate: 1,
    repeat: 'off',
  }),
);
const mockAudio = {
  createPlayer: () => ({ state: playerState }),
};

// Seed lx before importing gallery page modules (logic/audio.ts calls lx.audio.createPlayer() at module load).
setLx(createLxMock({ audio: mockAudio }));

const { default: homePage } = await import('../pages/home/index.ts');
const { default: categoryDocumentsPage } = await import('../pages/category-documents/index.ts');
const { default: jinshuViewPage } = await import('../pages/jinshu-view/index.ts');
const { default: jinshuEditorPage } = await import('../pages/jinshu-editor/index.ts');
const { default: jinshuDiffPage } = await import('../pages/jinshu-diff/index.ts');
const { default: huapingViewPage } = await import('../pages/huaping-view/index.ts');
const { default: huapingEditorPage } = await import('../pages/huaping-editor/index.ts');

const flush = () => new Promise(resolve => setTimeout(resolve, 10));

const documentLeafPages = [
  ['jinshu-view', jinshuViewPage],
  ['jinshu-editor', jinshuEditorPage],
  ['jinshu-diff', jinshuDiffPage],
  ['huaping-view', huapingViewPage],
  ['huaping-editor', huapingEditorPage],
];

for (const [leafName, leafDef] of documentLeafPages) {
  test(`portrait -> landscape rotation on stacked home -> category-documents -> ${leafName} hands off ${leafName} once without timer leaks`, async () => {
    const backCalls = [];
    const goCalls = [];
    const store = new Map();
    const lx = createLxMock({
      audio: mockAudio,
      nav: {
        back: async (delta = 1) => {
          backCalls.push(delta);
        },
        go: async (target) => {
          goCalls.push(target);
        },
      },
      storage: {
        get: async (key) => store.get(key),
        set: async (key, val) => {
          store.set(key, val);
        },
        delete: async (key) => {
          store.delete(key);
        },
      },
    });
    setLx(lx);

    // 1. Open home in portrait (compact), then push category-documents, then push the leaf.
    const home = await mount(homePage, { name: 'home', lx, env: { sizeClass: 'compact' } });
    await flush();
    await home.hide();

    const category = await mount(categoryDocumentsPage, { name: 'category-documents', lx, env: { sizeClass: 'compact' } });
    await flush();
    await category.hide();

    const leaf = await mount(leafDef, { name: leafName, lx, env: { sizeClass: 'compact' } });
    await flush();
    assert.deepEqual(backCalls, []);

    // 2. Rotate portrait -> landscape (`regular`): all stacked pages receive the new sizeClass in registration order.
    home.env.set(Object.freeze({ sizeClass: 'regular', canDock: true }));
    category.env.set(Object.freeze({ sizeClass: 'regular', canDock: true }));
    leaf.env.set(Object.freeze({ sizeClass: 'regular', canDock: true }));
    await flush();

    // Only the visible top leaf page triggers back(10) and remembers itself; covered category-documents must not hijack handoff.
    assert.deepEqual(backCalls, [10], `${leafName} navigates back to workspace once`);
    assert.equal(store.get('gallery.entry'), leafName);

    // 3. Pop stacked pages (including immediate unmount with no leaked setTimeout) and show home in landscape.
    await leaf.unmount();
    await category.unmount();
    await home.show();
    assert.equal(home.data.page, leafName, `home workspace opens ${leafName}, not category-documents`);

    // 4. Rotate back landscape -> portrait (`compact`): home pushes the active leaf entry cleanly.
    home.env.set(Object.freeze({ sizeClass: 'compact', canDock: false }));
    await flush();
    assert.deepEqual(goCalls, [{ page: leafName }]);

    await home.unmount();
  });
}

test('unmounting a gallery page right after a sizeClass flip cancels its pending handoff timer cleanly', async () => {
  const lx = createLxMock({
    audio: mockAudio,
    nav: { back: async () => {}, go: async () => {} },
    storage: { get: async () => undefined, set: async () => {}, delete: async () => {} },
  });
  setLx(lx);
  const leaf = await mount(jinshuEditorPage, { name: 'jinshu-editor', lx, env: { sizeClass: 'compact' } });
  await flush();
  // Flip sizeClass and unmount immediately in the same turn: mount() asserts zero leaked timers on unmount.
  leaf.env.set(Object.freeze({ sizeClass: 'regular', canDock: true }));
  await leaf.unmount();
});
