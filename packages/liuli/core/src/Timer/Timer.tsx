import { cx, useNow } from '@lingxia/view';
import { timerRecipe as r } from './Timer.recipe';
import { dataOf } from '../internal/data';

export type TimerSize = 'sm' | 'md' | 'lg';

/** What the Timer shows: seconds the app counts, or a moment it counts from or to by itself. */
export type TimerTime =
  | {
      /** The time to show, in seconds: what is left of a countdown, or what has passed. The app counts; Timer draws. */
      seconds: number;
      since?: never;
      until?: never;
    }
  | {
      /** Counts up from this moment, in epoch ms: a call, a recording. */
      since: number;
      seconds?: never;
      until?: never;
    }
  | {
      /** Counts down to this moment, in epoch ms, and stays at zero: a code that expires, an auction. */
      until: number;
      seconds?: never;
      since?: never;
    };

export type TimerProps = TimerTime & TimerOwnProps;

interface TimerOwnProps {
  /** How it is read: "2 minutes 5 seconds left". Without it the digits are read as written. */
  label?: string;
  /** Always shows hours, as `0:02:05`. Otherwise hours appear from one hour on. @default false */
  hasHours?: boolean;
  /** @default 'md' */
  size?: TimerSize;
  className?: string;
  'data-testid'?: string;
}

const two = (n: number) => String(n).padStart(2, '0');

/** `m:ss`, or `h:mm:ss` from an hour on. */
export function formatTimer(seconds: number, hasHours = false): string {
  const whole = Math.max(0, Math.floor(seconds));
  const [h, m, s] = [Math.floor(whole / 3600), Math.floor((whole % 3600) / 60), whole % 60];
  return h > 0 || hasHours ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

/** A length of time in steady digits: a countdown, a recording, a workout. */
export function Timer({ seconds: given, since, until, label, hasHours = false, size = 'md', className, 'data-testid': testId, ...attributes }: TimerProps) {
  // Only a Timer that counts by itself re-renders each second; the shape of its props never changes.
  const now = given === undefined ? useNow('second') : 0;
  const seconds = given ?? (since !== undefined ? (now - since) / 1000 : Math.max(0, Math.ceil(((until ?? now) - now) / 1000)));
  return (
    <text dir="ltr" data-testid={testId} {...dataOf(attributes)} aria-label={label} className={cx(r.root.base, r.root.size[size], since === undefined && seconds <= 0 && r.root.done, className)}>
      {formatTimer(seconds, hasHours)}
    </text>
  );
}
