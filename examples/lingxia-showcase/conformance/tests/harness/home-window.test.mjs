import { test } from 'node:test';
import assert from 'node:assert/strict';
import { homeAppearance } from '../home-window.mjs';

const page = { width: 200, height: 240 };
const logo = { x: 68, y: 50, width: 64, height: 64 };
const title = { x: 70, y: 124, width: 60, height: 20 };

// A compositor can change the chrome while leaving the page stuck.
function capture(scale, look, { mark = true, ink = true, spinner = false } = {}) {
  const [paper, text] = look === 'light' ? [221, 30] : [48, 206];
  return {
    width: 224 * scale, height: 280 * scale,
    at(px, py) {
      if (spinner && px < 18 && py < 18) return [255, 255, 255];
      const x = px / scale - 17, y = py / scale - 9;
      const u = (x - logo.x) / logo.width, v = (y - logo.y) / logo.height;
      if (mark && u >= 0 && u < 1 && v >= 0 && v < 1) {
        if (Math.hypot(u - .5, v - .4) < .10) return [25, 202, 166];
        const arm = Math.abs(u - .5);
        const grey = arm < .265 && v > .4 && v < .72 && (arm > .17 || v > .63) ? 35 : 236;
        return [grey, grey, grey];
      }
      const glyph = x >= title.x && x < title.x + title.width && y > title.y && y < title.y + title.height && x % 5 < 1;
      const value = ink && glyph ? text : paper;
      return [value, value, value];
    },
  };
}

for (const scale of [1, 1.5, 3]) {
  test(`home at ${scale}x identifies the requested ink, not a changed frame`, () => {
    const read = (look, options) => homeAppearance(capture(scale, look, options), page, scale, logo, title);
    assert.equal(read('light'), 'light');
    assert.equal(read('dark'), 'dark');
    assert.equal(read('light', { spinner: true }), 'light');
    assert.notEqual(read('light', { mark: false }), 'light');
    assert.notEqual(read('dark', { ink: false }), 'dark');
  });
}
