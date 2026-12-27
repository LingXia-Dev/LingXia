/**
 * The contract between this package and the host that runs it (lxdev's test
 * runtime). Not part of the authoring surface: spec code never sees these.
 */
import type { ProtocolReport } from "./report-types.js";
export interface LingxiaTestController {
  run(): Promise<ProtocolReport>;
  /** The specs `run()` would run, in `listed`, without running them. */
  list(): Promise<ProtocolReport>;
  readonly version: string;
  /** Clears the registry. Used by this package's own Node tests. */
  reset(): void;
}

export interface AutomationHost {
  args?: Record<string, string>;
  /** lxdev run controls, kept apart from the user's `args`. */
  control?: Record<string, string>;
  attach?: (
    name: string,
    artifact: { mimeType: string; base64: string },
  ) => void | Promise<void>;
  emit?: (event: Record<string, unknown>) => void | Promise<void>;
  report?: (event: Record<string, unknown>) => void | Promise<void>;
  logs?: () => string | string[] | Promise<string | string[]>;
  /** Logic network calls since `sinceMs`, newest `limit`. */
  networkLog?: (sinceMs: number, limit?: number) => unknown;
  /** `lxdev test --record-network`: start, or stop and return the scenario. */
  networkRecord?: (command: "start" | "stop", name?: string) => unknown;
  /** Whether the screen is locked; `undefined` where the host cannot tell. */
  screenLocked?: () => boolean | undefined;
  /** Whether GPU pages keep working behind a locked screen. */
  runsWhileLocked?: boolean;
  /** Now on the clock of the page events' `atMs`; `null` while none are recorded. */
  pageEventsNow?: () => number | null | undefined;
  /** Resolves once no shown page owes a frame, at the latest after 10 s. */
  owedFramesPresented?: () => Promise<void>;
  /**
   * Open a spec attempt: routes, mock scenarios and test clocks installed
   * from now on belong to it. Returns its token.
   */
  beginAttempt?: () => number;
  /**
   * Close the attempt: installs are refused until the next one opens, and
   * everything the attempt installed is removed. Rejects when something
   * could not be removed.
   */
  endAttempt?: (token: number) => Promise<AttemptReclaim>;
  /**
   * Refuse every further driver call from this run's context and remove
   * what the open attempt installed: the run stops running spec code.
   */
  revoke?: (reason: string) => Promise<AttemptReclaim>;
  /**
   * The dialog operator for shown system dialog answers. `doctor` only
   * reports; `ensure` starts it and holds it for the run, off the run's
   * deadline. Resolves to the operator's state as JSON text.
   */
  systemDialogs?: (verb: "doctor" | "ensure") => Promise<string>;
  /**
   * End an attempt's system dialog answers: cancel and settle what is open,
   * report what went wrong, then remove what the attempt created. Runs once.
   */
  systemAnswersEnd?: (attempt: number) => Promise<SystemAnswersEnd>;
}

/** What `systemAnswersEnd` found. */
export interface SystemAnswersEnd {
  /** Answers no dialog used. */
  unused: string[];
  /** Shown answers that did not finish: not armed, revoked, or never settled. */
  incomplete: string[];
  /** Shown answers whose outcome differed from what they asked for. */
  mismatched: string[];
  /** A booked answer the platform never read, or a dialog presented outside a scope. */
  errors: string[];
  /** What the attempt made and could not be removed: the run stops. */
  cleanup: string[];
  /** A dialog of the app was still up at the end; the operator dismissed it. */
  dismissed: boolean;
}

/** The dialog operator's state (`systemDialogs`). */
export interface SystemDialogsDoctor {
  platform: string;
  backend: string | null;
  state: "unavailable" | "stopped" | "building" | "starting" | "ready" | "busy" | "failed";
  holder: string | null;
  detail?: string;
}

/** What the host removed when an attempt closed. */
export interface AttemptReclaim {
  routes: number;
  scenarios: number;
  clocks: number;
  /** Test timers pending on the removed clocks; they never fired. */
  droppedTimers: number;
  /** Dialog watches the attempt left open. */
  dialogs?: number;
  /** System dialog answer problems `systemAnswersEnd` had not collected. */
  systemAnswers?: number;
}

declare global {
  // eslint-disable-next-line no-var
  var __LINGXIA_TEST__: LingxiaTestController | undefined;
  // eslint-disable-next-line no-var
  var __LINGXIA_AUTOMATION_HOST__: AutomationHost | undefined;
  // eslint-disable-next-line no-var
  var __RONG_TEST_HOST__: AutomationHost | undefined;
  // eslint-disable-next-line no-var
  var __LINGXIA_TEST_SOURCE_MAP__: unknown;
  // eslint-disable-next-line no-var
  var __LINGXIA_CLI_VERSION__: string | undefined;
}
