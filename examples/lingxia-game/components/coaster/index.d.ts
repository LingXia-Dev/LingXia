import type { AudioContext, CanvasContextEvent, CanvasResizeEvent } from '@lingxia/view';

export type Mode = 'title' | 'ride' | 'cinema';

export interface Hud { speed: number; height: number; lap: number; metres: number }

/** A loading step, named for the progress line. */
export type Step =
  | 'gates' | 'lawns' | 'weld' | 'supports' | 'palms' | 'grass' | 'lake' | 'rides' | 'stands' | 'crowd'
  | 'station' | 'tunnel' | 'flags' | 'train' | 'polish' | 'ready';

/** A short notice over the ride. */
export type Notice = 'cinema' | 'seat' | 'soundOn' | 'soundOff';

export interface Hooks {
  progress(step: Step, fraction: number): void;
  hud(hud: Hud): void;
  say(notice: Notice): void;
  /** The train came back to the station with someone watching. */
  lap(): void;
}

/** One build task and how long it ran, in ms. */
export interface Timing { label: string; ms: number }

export declare class Coaster {
  mode: Mode;
  h: number;
  muted: boolean;
  /** The last build's tasks, in order. */
  timings: Timing[];
  wake(make: () => AudioContext): void;
}

export interface CoasterView {
  resize(event: Pick<CanvasResizeEvent, 'width' | 'height' | 'scale'>): void;
  begin(mode: 'ride' | 'cinema'): void;
  startPhotos(): void;
  toggleCamera(): void;
  toggleSound(): void;
  setTime(h: number): void;
  look(dx: number, dy: number): void;
  recentre(): void;
  dispose(): void;
}

export declare function openCoaster(event: CanvasContextEvent, game: Coaster, hooks: Hooks): Promise<CoasterView>;
