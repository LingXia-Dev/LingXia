// Sound in the page: follows the ride. LingXia port: the page makes the AudioContext (first thing in onContext,
// so it is the page's: silent while the page is hidden), and the engine, made on the first Ride or Watch tap,
// outlives a lost GL context: each new view binds its ride and camera to it. A sound the mixer cannot take
// (a full context, a missing node) is dropped with a log, never the frame.
import { createEngine } from './engine.js';
import { snapshot } from './snapshot.js';

export function createSound(context) {
  let engine = null, muted = false, dropped = 0, ears = null;
  const guard = (what, fn) => {
    try { fn(); } catch (error) {
      if (dropped++ % 100 === 0) console.warn(`[sound] ${what} dropped (${dropped}): ${error?.name}: ${error?.message}`);
    }
  };
  return {
    get muted() { return muted; },
    get engine() { return engine; },
    get dropped() { return dropped; },
    /** The ride, camera and tunnel of the view drawing now. */
    bind(next) {
      ears = next;
      const mine = next;
      next.ride.on((type, data) => {
        if (ears !== mine || !engine || engine.ctx.state !== 'running') return;
        guard(type, () => engine.event(type, data, engine.ctx.currentTime + 0.02));
      });
    },
    unbind(old) { if (ears === old) ears = null; },
    start() {
      if (!engine) {
        guard('start', () => {
          engine = createEngine(context);
          console.log(`[sound] features ${JSON.stringify(engine.features)}`);
        });
        engine?.setVolume(muted ? 0 : 1);
      }
      // Never awaited: it waits while the page is hidden.
      context.resume();
    },
    setMuted(value) {
      muted = value;
      engine?.setVolume(muted ? 0 : 1);
    },
    update() {
      if (!engine || !ears || engine.ctx.state !== 'running') return;
      const { ride, camera, tunnel, isPOV } = ears;
      guard('update', () => engine.update(engine.ctx.currentTime + 0.02, snapshot({ ride, camera, tunnel, pov: isPOV() })));
    },
  };
}
