# Sensors

Tilt, heading, acceleration, turning rate and shakes of the device, for the page on screen. Nothing to declare, and sampling never prompts. A hidden page pauses; one covered by a sheet keeps sampling. There is no recording in the background and no step counter.

Logic reads through `page.sensors`, a GPU View through `useMotion` and `useCompass`. Values are in page axes as shown now; `axes: 'device'` keeps the phone's own. A wrong option throws and names itself.

| Kind | Gives |
| --- | --- |
| `motion` | `tilt.pitchDeg` (positive: top edge raised), `tilt.rollDeg` (positive: right edge lowered), `gravity`, `linearAcceleration`, `attitude` or `null` |
| `compass` | `headingDeg` from magnetic north, `accuracy` |
| `accelerometer`, `gyroscope` | `x`, `y`, `z` in m/s² with gravity, in rad/s |
| `shake` | `peakAcceleration`; Logic only, and the page needs focus |

## Logic

- Ask for each kind on its own: `lx.supports('device.sensors.compass')`. Desktops usually have none.
- One value: `await page.sensors.read('compass', { signal })`. It takes up to five seconds.
- A stream: `page.sensors.open(kind, { intervalMs })`, then `onSample`, `onError` and `close()`, or one `for await` loop, which closes it at the end.
- A stream gives the newest sample only. To record, pass `buffered: true`: every sample in order, of which the last 256 wait for a busy consumer.
- `intervalMs` (10–1000, default 100) is a minimum; the device may be slower. Compute with `timeStamp` (epoch ms), never with a count.
- `state`: `pending` until the first sample and when the sensor falls silent, `active`, `paused`, `closed`, `failed`.

## GPU View

- Render `useMotion().value` or `useCompass().value`; it is `null` unless `status` is `active`. On `failed`, tell `E_NOT_SUPPORTED` (no such sensor) from `E_PERMISSION_DENIED` (kept from this page) and `E_IO`. `enabled: false`, then `true`, tries again.
- To draw each frame, use `useMotion({ mode: 'frame' })` and read `current` in `paintFrame`. It renders nothing by itself.
- Hide the needle while `accuracy` is `'unreliable'`: near metal, or with the phone upright.
- Set a zero for `tilt` again when the screen turns, or use `axes: 'device'`. A zero for `attitude` ends when `attitude.referenceId` changes.

## Host

Every lxapp page may read. To keep some away, call this once in `HostAddon::install_logic_extensions`:

```rust
lingxia::restrict_sensors(|caller, kind| {
    caller.class == lingxia::AppSessionClass::ControlApp || kind != lingxia::SensorKind::Compass
});
```

It runs before every reading, so answer from memory. `false` ends the page's streams with `E_PERMISSION_DENIED`.
