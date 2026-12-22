import { expect, test } from '@lingxia/test';
import { sample } from './pixels';
import { CONFORMANCE_APP_ID } from './conformance.js';

// The colour grammar and font model on a device: values that reach the page only as data, which
// no build check sees.
test('a vector paints short hex, a bad run-time colour is dropped and reported, em sizes follow the parent', {
  covers: ['view:styling'], app: CONFORMANCE_APP_ID, start: { page: 'spec-style' },
  expectErrors: [/VIEW_COLOR: backgroundColor: .*#12.*backgroundColor was left off its node/],
}, async (t) => {
  const view = t.app.view;
  await view.environment({ appearance: 'light', still: true });
  try {
    const vector = await view.testId('spec-style-vector').boundingBox();
    const [outer, inner] = await sample(t, [[vector.x + 4, vector.y + 4], [vector.x + vector.width / 2, vector.y + vector.height / 2]]);
    const near = (pixel: number[], rgb: number[]) => rgb.every((value, i) => Math.abs(pixel[i] - value) < 12);
    await t.attach('spec-style-light.png', await view.screenshot());
    expect({ outer: near(outer, [255, 0, 0]) ? 'red' : outer.join(','), inner: near(inner, [0, 255, 0]) ? 'green' : inner.join(',') }).toEqual({ outer: 'red', inner: 'green' });
    // The dropped colour leaves the box unpainted; the rest of its style stays.
    await expect(view.testId('spec-style-dropped')).toBeVisible();
    const [em, runtime, px] = await Promise.all(['em', 'runtime-em', 'px'].map(id => view.testId(`spec-style-${id}`).boundingBox()));
    expect(Math.abs(em.height - px.height)).toBeLessThan(1);
    expect(Math.abs(runtime.height - px.height)).toBeLessThan(1);
    // A color-mix over roles is mixed again with the dark palette.
    const mixBox = await view.testId('spec-style-mix').boundingBox();
    const mixAt: [number, number] = [mixBox.x + mixBox.width / 2, mixBox.y + mixBox.height / 2];
    const [lightMix] = await sample(t, [mixAt]);
    await view.environment({ appearance: 'dark', still: true });
    await view.settled();
    const [darkMix] = await sample(t, [mixAt]);
    expect(near(darkMix, lightMix)).toBe(false);
    await t.attach('spec-style-dark.png', await view.screenshot());
  } finally {
    await view.environment(null);
  }
});
