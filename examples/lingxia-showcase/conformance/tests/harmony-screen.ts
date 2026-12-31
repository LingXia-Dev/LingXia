import type { Fixture, Locator } from '@lingxia/test';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';

/** The page surface on screen, and its device pixels per page pixel. */
export async function surface(t: Fixture, app = t.app) {
  const device = harmonyDevice(t);
  const node = (await device.nodes()).filter(n => n.type === 'XComponent')
    .reduce((a, b) => ((b.bounds[2] - b.bounds[0]) * (b.bounds[3] - b.bounds[1]) > (a.bounds[2] - a.bounds[0]) * (a.bounds[3] - a.bounds[1]) ? b : a));
  const viewport = await app.view.viewport();
  // The dev mark clips a strip off the XComponent in dumpLayout. Its reported width
  // would shrink every gesture, even touches well outside that mark.
  const scale = await app.logic.eval(({ lx }) => lx.device.screen.get().scale);
  const width = Math.round(viewport.width * scale);
  const left = Math.max(0, Math.min(node.bounds[0], node.bounds[2] - width));
  // The node's top excludes the band the page draws under the title bar; its bottom is the page's.
  return { width, left, top: node.bounds[3] - viewport.height * scale, scale };
}

// A swipe can keep moving the page after the last touch. Aim only after it settles.
export async function settledBox(t: Fixture, target: Locator) {
  let lastY = NaN;
  return t.waitFor(() => target.boundingBox(), {
    interval: 200,
    until: box => {
      const still = box.y === lastY;
      lastY = box.y;
      return still;
    },
  });
}
