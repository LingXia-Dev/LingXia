import type { PageSensors, SensorKind } from '../src/sensors.js';
import type { Lx, LxFeature } from '../src/generated/logic.js';
declare const sensors: PageSensors;
declare const lx: Lx;
declare const kind: SensorKind;

const feature: LxFeature = `device.sensors.${kind}`;
const supported: boolean = lx.supports(feature);
// @ts-expect-error Each sensor is asked for on its own.
lx.supports('device.sensors');

sensors.read('compass', { axes: 'device' }).then(sample => sample.headingDeg);
// @ts-expect-error A shake is an event, not a reading.
sensors.read('shake');
// @ts-expect-error One reading has no rate.
sensors.read('motion', { intervalMs: 20 });

sensors.open('motion', { intervalMs: 16, smoothingMs: 50, axes: 'screen' }).onSample(sample => {
  const pitch: number = sample.tilt.pitchDeg;
  // @ts-expect-error A device without three-axis tracking has no attitude.
  void sample.attitude.referenceId;
  return sample.attitude ? sample.attitude.referenceId : pitch;
});
sensors.open('gyroscope', { buffered: true, intervalMs: 10 }).onError(failure => failure.code);
sensors.open('shake', { cooldownMs: 0 }).onSample(sample => sample.peakAcceleration + sample.timeStamp);
// @ts-expect-error A raw sensor is not smoothed.
sensors.open('gyroscope', { smoothingMs: 20 });
// @ts-expect-error A shake is the same in any axes.
sensors.open('shake', { axes: 'device' });
// @ts-expect-error Every shake counts as it is.
sensors.open('shake', { buffered: true });

const state = sensors.open('compass').state.get();
// @ts-expect-error Only a failed stream has an error.
void state.error.code;
if (state.status === 'failed') void state.error.code;
