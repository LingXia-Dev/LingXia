# Sensors

Tilt, heading, acceleration, turning rate and shakes of the device, for the page on screen. Nothing to declare, and sampling never prompts. A hidden page pauses; one covered by a sheet keeps sampling. There is no recording in the background and no step counter.

Logic reads through `page.sensors`, a View page also through `useMotion` and `useCompass`. A WebView page has no hook: read in Logic and `page.update`. Values are in page axes as shown now; `axes: 'device'` keeps the phone's own. A wrong option throws and names itself.

| Kind | Gives |
| --- | --- |
| `motion` | `tilt.pitchDeg` (positive: top edge raised), `tilt.rollDeg` (positive: right edge lowered), `gravity` (the pull: `z` is about −9.8 face up) and `linearAcceleration` in m/s², `attitude` or `null` |
| `compass` | `headingDeg` from magnetic north, `accuracy` |
| `accelerometer`, `gyroscope` | `x`, `y`, `z`: m/s² with gravity (`z` about +9.8 face up); rad/s |
| `shake` | `peakAcceleration`; Logic only, and the page needs focus |

## Logic

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  data: { shakes: 0, problem: '', turning: null as number | null },
  setup: page => {
    const shake = page.sensors.open('shake', { cooldownMs: 1000 });
    shake.onSample(() => page.update(d => { d.shakes += 1; }));
    shake.onError(failure => page.set({ problem: failure.code }));
    return {
      actions: {
        async measure() {
          const { x, y, z } = await page.sensors.read('gyroscope');
          page.set({ turning: Math.hypot(x, y, z) });
        },
      },
    };
  },
});
```

- Ask for each kind on its own: `lx.supports('device.sensors.compass')`. Desktops usually have none.
- `read` gives one value. It rejects `E_TIMEOUT` after five seconds, `E_ABORT` when the page hides and `E_INVALID_STATE` when it is not on screen.
- `open` gives a stream that ends with the page, or sooner with `close()`. One `for await` loop works too and closes it at the end.
- A stream fails once, with `E_NOT_SUPPORTED`, `E_PERMISSION_DENIED`, `E_IO` or `E_QUOTA`.
- A stream gives the newest sample only. To record, pass `buffered: true`: every sample in order, of which the last 256 wait for a busy consumer.
- `intervalMs` (10–1000, default 100) is a minimum; the device may be slower. Compute with `timeStamp` (epoch ms), never with a count.
- `smoothingMs` (0–2000, default 0) evens out motion and compass; `cooldownMs` (0–60000, default 800) is the shortest time between two shakes.
- `state`: `pending` until the first sample and when the sensor falls silent, `active`, `paused`, `closed`, `failed`.

## View page

- Render `useMotion().value` or `useCompass().value`; it is `null` unless `status` is `active`. On `failed`, tell `E_NOT_SUPPORTED` (no such sensor) from `E_PERMISSION_DENIED` (kept from this page) and `E_IO`. `enabled: false`, then `true`, tries again.
- To draw each frame, use `useMotion({ mode: 'frame' })` and read `current` in `paintFrame`. It renders nothing by itself.
- Hide the needle while `accuracy` is `'unreliable'`: near metal, or with the phone upright.
- Set a zero for `tilt` again when the screen turns, or use `axes: 'device'`. A zero for `attitude` ends when `attitude.referenceId` changes.

## Without a phone

The Runner stands for a phone that lies flat and faces north. Move it with [`lxdev sensors`](../cli/lxdev.md#lxdev-sensors) and, in a test, [`t.sensors`](./testing-reference.md#sensors).

## Host

Every lxapp page may read; a plugin's page may not (`E_PERMISSION_DENIED`). To keep more away, call this once in `HostAddon::before_init`:

```rust
// Only the Control app may read the compass.
lingxia::restrict_sensors(|caller, kind| {
    caller.class == lingxia::AppSessionClass::ControlApp || kind != lingxia::SensorKind::Compass
});
```

It runs before every reading, so answer from memory. `false` ends the page's streams of that kind with `E_PERMISSION_DENIED`.
