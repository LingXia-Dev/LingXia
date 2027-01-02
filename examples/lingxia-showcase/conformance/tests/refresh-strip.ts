import { expect, type Fixture, type TestView } from '@lingxia/test';

export type Point = [number, number];
export type RGB = [number, number, number];
export type Screen = { pixels(points: Point[]): Promise<RGB[]> };

export const delta = (a: RGB, b: RGB) => Math.max(...a.map((value, i) => Math.abs(value - b[i]!)));

// The SDK reports the pull even when its header is behind the page. Sample
// the OS compositor at the centre of the strip below the actual bar.
export async function refreshStrip(t: Fixture, view: TestView, screen: Screen, width: number,
  { center = 32, radius = 10, label = 'refresh-strip' } = {}) {
  const viewport = await view.viewport();
  const scale = width / viewport.width;
  const top = (await view.testId('page-scroll').boundingBox()).y;
  expect(top, 'content starts below the navigation bar').toBeGreaterThan(0);
  const point = (x: number, y: number): Point =>
    [Math.round(width / 2 + x * scale), Math.round((top + center + y) * scale)];
  const ring = Array.from({ length: 24 }, (_, i) => {
    const angle = i * Math.PI / 12;
    return point(radius * Math.cos(angle), radius * Math.sin(angle));
  });
  const controls = [point(0, 0), point(-22, 0), point(22, 0), point(0, -21), point(0, 21)];
  const read = () => screen.pixels([...ring, ...controls]);
  const baseline = await read();
  let sample = 0;
  return {
    async visible() {
      await expect.poll(async () => (await view.refreshIndicator()).phase).toBe('refreshing');
      const frames: RGB[][] = [];
      try {
        // A rotating arc can be short. Require contrasting ink on the ring,
        // with a clear centre and surroundings, rather than any page movement.
        await expect.poll(async () => {
          const pixels = await read();
          frames.push(pixels);
          const bg = pixels[ring.length]!;
          if (pixels.slice(ring.length).some(p => delta(p, bg) > 24)) return 0;
          return pixels.slice(0, ring.length).filter((p, i) => delta(p, bg) > 32 && delta(p, baseline[i]!) > 32).length;
        }, { timeout: 12_000 }).toBeGreaterThanOrEqual(3);
      } finally {
        await t.attach(`${label}-${++sample}.json`, JSON.stringify({ top, scale, ring, controls, baseline, frames }));
      }
    },
    async restored() {
      await expect.poll(async () => (await view.refreshIndicator()).phase).toBe('idle');
      await expect.poll(async () => {
        const pixels = await read();
        return pixels.filter((p, i) => delta(p, baseline[i]!) > 24).length;
      }, { timeout: 10_000 }).toBeLessThanOrEqual(1);
    },
  };
}
