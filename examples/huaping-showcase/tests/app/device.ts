import { expect, type Fixture } from '@lingxia/test';
import { type Point, still } from './board';

/** The Android device itself, from the device fixture of the showcase: it turns, and has a pen. */
export function deviceOf(t: Fixture) {
  const base = t.arg('androidDevice', { required: false });
  if (!base) t.skip('turning and a pen need the device fixture: --secret-arg androidDevice=<url>');
  const ask = async <T>(operation: string, body?: object): Promise<T> => {
    const answer = await fetch(`${base}/${operation}`, body ? { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) } : {});
    if (!answer.ok) throw new Error(`${operation}: ${answer.status} ${await answer.text()}`);
    return answer.json() as Promise<T>;
  };
  const { view } = t.app;
  const isSideways = async () => { const { width, height } = await view.viewport(); return width > height; };
  const turn = async (orientation: 'portrait' | 'landscape') => {
    await ask('rotate', { orientation });
    await expect.poll(isSideways, { timeout: 8_000 }).toBe(orientation === 'landscape');
    await still(t);
  };
  const penScale = async () => {
    const [{ width }, screen, isLying] = [await view.viewport(), await ask<{ width: number; height: number; pen: boolean }>('size'), await isSideways()];
    if (!screen.pen) t.skip('this Android cannot be given a pen: needs 11 or later');
    return (isLying ? screen.height : screen.width) / width;
  };
  return {
    isSideways,
    turn,
    /** Turns it the other way for this test. */
    async turnOver() {
      const was = (await isSideways()) ? 'landscape' : 'portrait';
      t.defer(async () => { await turn(was); });
      await turn(was === 'landscape' ? 'portrait' : 'landscape');
      return () => turn(was);
    },
    /** The system's own pen along these places on the page, resting at the last for `hold` ms. */
    async penAlong(way: readonly Point[], hold = 0) {
      const scale = await penScale();
      await ask('trace', { points: way.map(point => point.map(value => Math.round(value * scale))), pointer: 'pen', hold });
      await still(t);
    },
    /** A stroke of the system's own pen, from one place on the page to another. */
    async pen(from: Point, to: Point, duration = 400) {
      const scale = await penScale();
      const [x1, y1, x2, y2] = [...from, ...to].map(value => Math.round(value * scale));
      await ask('swipe', { x1, y1, x2, y2, duration, pointer: 'pen' });
      await still(t);
    },
  };
}

/** The system's own Back, as a person presses it on Android and HarmonyOS. Without a device fixture the test is skipped. */
export function systemBack(t: Fixture): () => Promise<void> {
  const base = t.arg('androidDevice', { required: false }) ?? t.arg('harmonyDevice', { required: false });
  if (!base) t.skip('the system’s Back needs a device fixture: --secret-arg androidDevice=<url> or harmonyDevice=<url>');
  return async () => {
    const answer = await fetch(`${base}/key`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key: 'back' }) });
    if (!answer.ok) throw new Error(`Back: ${answer.status} ${await answer.text()}`);
    await still(t);
  };
}
