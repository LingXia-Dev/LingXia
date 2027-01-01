import type { Live, SignalOptions } from './generated/logic.js';
import type { LxFailure } from './error.js';

// BEGIN shared sensor samples
/** x and y of the page as it is shown now, or of the device as it is normally held. */
export type SensorAxes = 'screen' | 'device'
/** Three right-handed axes. */
export type SensorVector = Readonly<{
  /** Toward the right edge. */
  x: number;
  /** Toward the top edge. */
  y: number;
  /** Out of the display, toward the user. */
  z: number;
}>
/** How far a heading can be trusted; `unreliable` also near metal and with the phone upright. On Windows the driver alone decides. */
export type SensorAccuracy = 'high' | 'medium' | 'low' | 'unreliable' | 'unknown'

/** What every sample carries. */
export interface SensorSample {
  /** When the sensor measured it, in epoch ms (the base of `Date.now()`). */
  readonly timeStamp: number
}

/** How the device is held and moved. */
export interface MotionSample extends SensorSample {
  /**
   * Degrees from lying flat, -90 to 90. Positive: `pitchDeg` with the top edge raised, `rollDeg` with the
   * right edge lowered. Face down reads 0 too; `gravity.z` is positive then.
   */
  readonly tilt: Readonly<{ pitchDeg: number; rollDeg: number }>
  /** The pull toward Earth, in m/s²: z is about -9.8 lying face up. */
  readonly gravity: SensorVector
  /** Acceleration without gravity, in m/s². */
  readonly linearAcceleration: SensorVector
  /**
   * The rotation from these axes to a world with z up, as a unit quaternion; `null` without
   * three-axis tracking. Which way the world's x points is arbitrary and changes with `referenceId`.
   */
  readonly attitude: (SensorVector & Readonly<{ w: number; referenceId: number }>) | null
}

/** Where the top edge points. */
export interface CompassSample extends SensorSample {
  /** Degrees clockwise from magnetic north, 0 to below 360. */
  readonly headingDeg: number
  /** How far to trust it; show no direction while `unreliable`. */
  readonly accuracy: SensorAccuracy
}

/** The sample each sensor gives. */
export interface SensorSampleMap {
  /** Tilt, gravity and movement. */
  motion: MotionSample
  /** Magnetic heading. */
  compass: CompassSample
  /** Acceleration with gravity in m/s²: z is about +9.8 at rest, face up. */
  accelerometer: SensorSample & SensorVector
  /** Turning rate in rad/s, counterclockwise seen from the end of each axis. */
  gyroscope: SensorSample & SensorVector
  /** One shake. */
  shake: SensorSample & {
    /** The strongest acceleration of the shake, without gravity, in m/s². */
    readonly peakAcceleration: number;
  }
}
/** A sensor a page can read. */
export type SensorKind = keyof SensorSampleMap

// END shared sensor samples

type ContinuousKind = Exclude<SensorKind, 'shake'>
/** `active`: samples arrive. `pending`: none yet, or none for a while. `paused`: the page is hidden, or for shakes has no focus. */
export type SensorState =
  | { readonly status: 'pending' | 'active' | 'paused' | 'closed'; readonly error: null }
  | { readonly status: 'failed'; readonly error: LxFailure }

/** How to read one sample. */
export interface SensorReadOptions extends SignalOptions {
  /**
   * Which x and y the values use.
   * @default 'screen'
   */
  axes?: SensorAxes
}
/** How often a stream gives a sample, and which. */
export interface SensorStreamOptions extends SensorReadOptions {
  /**
   * The shortest time between two samples in ms, 10 to 1000; the device may be slower.
   * @default 100
   */
  intervalMs?: number
  /**
   * Give every sample in order, not just the newest. Who falls 256 behind loses the oldest.
   * @default false
   */
  buffered?: boolean
}
/** A stream's options with smoothing. */
export interface SmoothedStreamOptions extends SensorStreamOptions {
  /**
   * Evens out jitter: the time in ms in which the value makes about two thirds of a change, 0 (off) to 2000.
   * @default 0
   */
  smoothingMs?: number
}
/** How often a shake counts. */
export interface ShakeStreamOptions extends SignalOptions {
  /**
   * The shortest time between two shakes in ms, 0 to 60000.
   * @default 800
   */
  cooldownMs?: number
}

/** Samples of one sensor while the page is on screen; breaking out of a loop over it closes it. */
export interface SensorStream<T> extends AsyncIterable<T> {
  /** What the stream does now, and why it failed. */
  readonly state: Live<SensorState>
  /** Runs for each sample; returns a function that stops it. */
  onSample(callback: (sample: T) => unknown, options?: SignalOptions): () => void
  /** Runs once when the stream fails, also when it already has; returns a function that stops it. */
  onError(callback: (failure: LxFailure) => unknown, options?: SignalOptions): () => void
  /** Ends the stream and lets go of the sensor. */
  close(): void
}

/** The device's sensors, for as long as this page is on screen. */
export interface PageSensors {
  /**
   * One sample, within five seconds. For a reliable heading or an attitude it waits one second at most.
   * @supports device.sensors.motion
   * @supports device.sensors.compass
   * @supports device.sensors.accelerometer
   * @supports device.sensors.gyroscope
   * @throws {E_TIMEOUT} No sample arrived in time.
   * @throws {E_ABORT} The page was hidden or the signal aborted.
   * @throws {E_INVALID_STATE} The page is not on screen.
   * @throws {E_NOT_SUPPORTED} The device has no such sensor.
   * @throws {E_PERMISSION_DENIED} The host keeps this page from it, or it is a plugin's page.
   * @throws {E_IO} The sensor stopped working.
   * @throws {E_QUOTA} The page has 32 reads and streams already.
   */
  read<K extends ContinuousKind>(kind: K, options?: SensorReadOptions): Promise<SensorSampleMap[K]>
  /**
   * A stream that pauses while the page is hidden. A missing, refused or broken
   * sensor fails it, as does the page's 33rd; `onError`, `state` and the loop over it tell. An aborted
   * `signal` closes it without a failure.
   * @supports device.sensors.motion
   * @supports device.sensors.compass
   */
  open<K extends 'motion' | 'compass'>(kind: K, options?: SmoothedStreamOptions): SensorStream<SensorSampleMap[K]>
  /**
   * A stream of raw acceleration or turning rate, without smoothing.
   * @supports device.sensors.accelerometer
   * @supports device.sensors.gyroscope
   */
  open<K extends 'accelerometer' | 'gyroscope'>(kind: K, options?: SensorStreamOptions): SensorStream<SensorSampleMap[K]>
  /**
   * Shakes, one sample each, while the page also has focus.
   * @supports device.sensors.shake
   */
  open(kind: 'shake', options?: ShakeStreamOptions): SensorStream<SensorSampleMap['shake']>
}
