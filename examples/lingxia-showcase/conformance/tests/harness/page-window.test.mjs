import assert from 'node:assert/strict';
import test from 'node:test';
import { pageWindow } from '../page-window.mjs';

const media = { name: 'view-media', instanceId: 'original' };

function fixture() {
  const shots = [];
  const attachments = [];
  const t = {
    current: media,
    app: { nav: { current: async () => t.current } },
    automation: { lxapps: { screenshot: async () => {
      shots.push(t.current);
      return { base64: 'shot' };
    } } },
    attach: async (name, image) => attachments.push([name, image.base64]),
  };
  return { t, shots, attachments };
}

test('a tab click during capture cannot credit the landing page pixels to view-media', async () => {
  const { t, attachments } = fixture();
  t.automation.lxapps.screenshot = async () => {
    t.current = { name: 'home', instanceId: 'home' };
    return { base64: 'wrong-window' };
  };
  await assert.rejects(pageWindow(t, media, 'light'), /view-media#original, found home#home/);
  assert.deepEqual(attachments, [['displaced-view-media-light.png', 'wrong-window']]);
});

test('a replacement between appearances fails even when the name is unchanged', async () => {
  const { t, shots } = fixture();
  assert.deepEqual(await pageWindow(t, media, 'light'), { base64: 'shot' });
  t.current = { ...media, instanceId: 'replacement' };
  await assert.rejects(pageWindow(t, media, 'dark'), /dark.*view-media#replacement/);
  assert.equal(shots.length, 1);
});
