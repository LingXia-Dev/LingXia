// The bundled Terminal Settings lxapp is the only caller of these members, so they stay
// out of the public `Lx`; its runtime mounts them on `lx.control.terminal`.
import type { CanceledResult, ManagedPath, SignalOptions, TerminalApi } from '../generated/logic.js';

/** The terminal's font: family candidates, size, line height and ligatures. */
export type TerminalFontSettings = {
  /** Ordered candidates; the first installed monospaced family wins. */
  family: readonly string[];
  /**
   * Font size in points.
   * @default 13
   */
  size: number;
  /**
   * Line height as a multiple of the font size.
   * @default 1
   */
  lineHeight: number;
  /** Draw the font's ligatures. */
  ligatures: boolean;
};

/**
 * A light scheme and a dark one. Which is in use follows the
 * product's light/dark setting; the terminal has no switch of its own.
 */
export type TerminalThemeSettings = {
  /** Color scheme name used in light appearance. */
  light: string;
  /** Color scheme name used in dark appearance. */
  dark: string;
  /**
   * The contrast ratio text has with its background at least, from 1 to 21, whatever colors a
   * program chose. 1 changes no color; 4.5 is what WCAG asks of text.
   * @default 1
   */
  minimumContrast: number;
};

/** How keys reach the program. */
export type TerminalKeyboardSettings = {
  /**
   * Option sends Alt instead of typing the character on its level.
   * @default false
   * @platform macOS: the only platform that has the key.
   */
  optionAsAlt: boolean;
  /**
   * Keys by action, over the defaults, each such as `"ctrl+shift+t"`. An empty string turns one
   * off. The actions: `newTab`, `closePane`, `nextTab`, `previousTab`, `tab1` to `tab8`,
   * `lastTab`, `moveTabLeft`, `moveTabRight`, `splitRight`, `splitDown`, `focusPaneLeft`,
   * `focusPaneRight`, `focusPaneUp`, `focusPaneDown`, `resizePaneLeft`, `resizePaneRight`,
   * `resizePaneUp`, `resizePaneDown`, `zoomPane`, `find`, `previousCommand`, `nextCommand`,
   * `copyCommandOutput`, `selectAll`, `copyMode`, `openHistory`, `scrollPageUp`,
   * `scrollPageDown`, `scrollToTop`, `scrollToBottom`, `clear`, `reset`, `restartShell`,
   * `increaseFontSize`, `decreaseFontSize` and `resetFontSize`.
   */
  shortcuts?: Readonly<Record<string, string>>;
};

/** The cursor of programs that do not choose one. */
export type TerminalCursorSettings = {
  /**
   * What it looks like.
   * @default 'block'
   */
  shape: 'block' | 'bar' | 'underline';
  /**
   * The cursor blinks.
   * @default false
   */
  blinking: boolean;
};

/** How much a terminal keeps above the screen. */
export type TerminalScrollbackSettings = {
  /**
   * Rows, up to 100000, in terminals opened from now on.
   * @default 10000
   */
  lines: number;
};

/** What terminals opened from now on run. */
export type TerminalShellSettings = {
  /** Path of the program; empty for the user's own shell. */
  program: string;
  /** Its arguments. */
  args: readonly string[];
};

/** Selecting text. */
export type TerminalSelectionSettings = {
  /**
   * Selecting text copies it.
   * @default false
   */
  copyOnSelect: boolean;
};

/** What a terminal tells a user who is elsewhere. */
export type TerminalNotificationSettings = {
  /**
   * The system shows the notifications programs send.
   * @default true
   */
  programs: boolean;
  /**
   * The system tells when a command that took ten seconds or more has ended.
   * @default false
   */
  longCommands: boolean;
  /**
   * The terminal bell makes a sound.
   * @default false
   */
  bellSound: boolean;
};

/** How a terminal opens after the app has started. */
export type TerminalStartupSettings = {
  /**
   * With the tabs, panes and text it had when the app quit, stored on the device until then.
   * @default false
   */
  restoreTabs: boolean;
};

/** A complete set of terminal settings. */
export type TerminalSettingsValue = {
  /** Font settings. */
  font: TerminalFontSettings;
  /** Color scheme per appearance. */
  theme: TerminalThemeSettings;
  /** Keyboard settings. */
  keyboard: TerminalKeyboardSettings;
  /** Cursor settings. */
  cursor: TerminalCursorSettings;
  /** Scrollback settings. */
  scrollback: TerminalScrollbackSettings;
  /** What new terminals run. */
  shell: TerminalShellSettings;
  /** Selection settings. */
  selection: TerminalSelectionSettings;
  /** Notification settings. */
  notifications: TerminalNotificationSettings;
  /** Startup settings. */
  startup: TerminalStartupSettings;
};

/** The terminal settings to change; fields left out keep their value. */
export type TerminalSettingsPatch = {
  /** Font fields to change; others keep their value. */
  font?: Partial<TerminalFontSettings>;
  /** Scheme names to change; others keep their value. */
  theme?: Partial<TerminalThemeSettings>;
  /** Keyboard fields to change; others keep their value. */
  keyboard?: Partial<TerminalKeyboardSettings>;
  /** Cursor fields to change; others keep their value. */
  cursor?: Partial<TerminalCursorSettings>;
  /** Scrollback fields to change; others keep their value. */
  scrollback?: Partial<TerminalScrollbackSettings>;
  /** Shell fields to change; others keep their value. */
  shell?: Partial<TerminalShellSettings>;
  /** Selection fields to change; others keep their value. */
  selection?: Partial<TerminalSelectionSettings>;
  /** Notification fields to change; others keep their value. */
  notifications?: Partial<TerminalNotificationSettings>;
  /** Startup fields to change; others keep their value. */
  startup?: Partial<TerminalStartupSettings>;
};

/** A problem with the user's saved terminal settings, reported instead of thrown. */
export type TerminalSettingsWarning = {
  /** What is wrong: the user's settings file does not parse, or names a scheme that does not exist. */
  code: 'invalidUserFile' | 'missingColorScheme';
  /** A sentence for a person. */
  message: string;
};

/** The terminal settings at one revision: defaults, the user's overrides and what is in effect. */
export type TerminalSettingsSnapshot = {
  /** Monotonic process revision used by update/reset compare-and-swap. */
  revision: number;
  /** Framework defaults. */
  defaults: TerminalSettingsValue;
  /** User-authored fields only. */
  overrides: TerminalSettingsPatch;
  /** Resolved configuration after all valid layers. */
  value: TerminalSettingsValue;
  /** What the terminal draws with now. */
  effective: {
    /** The scheme the product is in, and therefore the terminal too. */
    appearance: 'light' | 'dark';
    /** The scheme in use, or `null` when its name resolves to none. */
    colorScheme: string | null;
    /** The font in use. */
    font: {
      /** The family drawn. */
      family: string;
      /** Requested families that are not installed. */
      missing: readonly string[];
      /** None of the requested families is installed, so a system monospace font is drawn. */
      fellBack: boolean;
    };
  };
  /** Problems found while reading the settings; they never block it. */
  warnings: readonly TerminalSettingsWarning[];
};

/** A terminal color scheme: background, foreground, cursor, selection and the 16 ANSI colors. */
export type TerminalColorScheme = {
  /** Display name. */
  name?: string;
  /** Background color, `#rrggbb`. */
  background: string;
  /** Text color when no other is set. */
  foreground: string;
  /** Cursor color; the foreground when absent. */
  cursorColor?: string;
  /** Selection fill. */
  selectionBackground?: string;
  /** Text color inside a selection. */
  selectionForeground?: string;
  /** ANSI color 0. */
  black: string;
  /** ANSI color 1. */
  red: string;
  /** ANSI color 2. */
  green: string;
  /** ANSI color 3. */
  yellow: string;
  /** ANSI color 4. */
  blue: string;
  /** ANSI color 5. */
  purple: string;
  /** ANSI color 6. */
  cyan: string;
  /** ANSI color 7. */
  white: string;
  /** ANSI color 8. */
  brightBlack: string;
  /** ANSI color 9. */
  brightRed: string;
  /** ANSI color 10. */
  brightGreen: string;
  /** ANSI color 11. */
  brightYellow: string;
  /** ANSI color 12. */
  brightBlue: string;
  /** ANSI color 13. */
  brightPurple: string;
  /** ANSI color 14. */
  brightCyan: string;
  /** ANSI color 15. */
  brightWhite: string;
};

/** A stored terminal color scheme with its name and where it came from. */
export type TerminalColorSchemeDetails = {
  /** The name settings refer to it by. */
  name: string;
  /** Shipped with the product, or imported by the user. */
  source: 'builtIn' | 'imported';
  /** Its colors. */
  scheme: TerminalColorScheme;
};

/** A font family installed on this machine. */
export type InstalledTerminalFont = {
  /** Family name, as `TerminalFontSettings.family` takes it. */
  family: string;
  /** Every glyph has the same width. */
  monospace: boolean;
  /** The font has programming ligatures. */
  ligatures: boolean;
  /** The font carries Nerd Font icons. */
  nerdIcons: boolean;
};

/** Shows a color scheme live in open terminals without saving it. */
export type TerminalPreviewController = {
  /** Preview a stored name or an unpersisted scheme. Last request wins. */
  show(scheme: string | TerminalColorScheme): Promise<void>;
  /** Restore saved settings only when this controller owns the preview. */
  clear(): Promise<void>;
  /** Idempotently clear and retire this controller. */
  close(): Promise<void>;
};

/** Result of `lx.control.terminal.settings.update` and `reset`. */
export type TerminalSettingsWriteResult = {
  /** `'saved'` when applied; `'conflict'` when saved settings differed from `baseRevision`. */
  readonly outcome: 'saved' | 'conflict';
  /** Saved settings snapshot after applying (`'saved'`), or what is currently stored (`'conflict'`). */
  readonly snapshot: TerminalSettingsSnapshot;
};

/** Read and change the saved terminal settings, checked against a revision. */
export type TerminalSettingsApi = {
  /**
   * The settings now: defaults, the user's overrides, and what is in effect.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   * @throws {E_IO} The saved settings could not be read.
   */
  get(): Promise<TerminalSettingsSnapshot>;
  /**
   * Save the patched fields when the stored settings are still at `baseRevision`.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   * @throws {E_IO} The saved settings could not be read or written.
   */
  update(patch: TerminalSettingsPatch & {
    /** The `revision` the patch was made against. */
    baseRevision: number;
  }): Promise<TerminalSettingsWriteResult>;
  /**
   * Drop the user's overrides when the stored settings are still at `baseRevision`.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   * @throws {E_IO} The saved settings could not be read or written.
   */
  reset(options: {
    /** The `revision` the reset was decided against. */
    baseRevision: number;
    /** Reset only the font or only the theme; both when omitted. */
    scope?: 'font' | 'theme';
  }): Promise<TerminalSettingsWriteResult>;
  /** Fires after saved settings, effective appearance, or fonts change. */
  onChange(listener: (snapshot: TerminalSettingsSnapshot) => unknown, options?: SignalOptions): () => void;
};

/** The terminal color schemes: list, import and preview. */
export type TerminalColorSchemesApi = {
  /**
   * Every scheme, shipped and imported.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   */
  list(): Promise<TerminalColorSchemeDetails[]>;
  /**
   * Add a scheme from its text.
   * @throws {E_INVALID_DATA} The text is not a scheme in any of the three formats.
   * @throws {E_ALREADY_EXISTS} A scheme has that name and `overwrite` is not set.
   * @throws {E_IO} It could not be saved.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   */
  import(options: {
    /** A Windows Terminal JSON scheme, or Xresources or kitty `name: value` lines. */
    text: string;
    /** Name to save it under; the scheme's own name, else `imported`, when absent. */
    name?: string;
    /** Existing names are rejected unless overwrite is explicit. */
    overwrite?: boolean;
  }): Promise<TerminalColorSchemeDetails>;
  /**
   * Ask the person for a scheme file and add it, named after the file.
   * Resolves `{ status: 'canceled' }` only when they dismiss the picker.
   * @throws {E_INVALID_DATA} The file is not a scheme in any of the three formats, or not text.
   * @throws {E_ALREADY_EXISTS} A scheme has that name and `overwrite` is not set.
   * @throws {E_IO} The file could not be read, or the scheme saved.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   */
  importFile(options?: {
    /** Existing names are rejected unless overwrite is explicit. */
    overwrite?: boolean;
  }): Promise<{
    /** A file was picked and its scheme saved. */
    status: 'ok';
    /** The saved scheme, under the file's name. */
    scheme: TerminalColorSchemeDetails;
  } | CanceledResult>;
  /** A controller that shows a scheme live without saving it. */
  createPreview(): TerminalPreviewController;
};

/** The font families a terminal can use. */
export type TerminalFontsApi = {
  /**
   * The font families installed on this machine.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   */
  list(): Promise<InstalledTerminalFont[]>;
};

/** Whether the Microsoft ConPTY runtime that passes inline images through is installed and selected. */
export type ConptyStatus = {
  /** New terminal sessions use the installed runtime. */
  enabled: boolean;
  /** The runtime is installed. */
  installed: boolean;
  /** The one package version this host installs. */
  package: {
    /** Its version. */
    version: string;
    /** Where to download it. */
    url: string | URL;
    /** The SHA-256 digest `install` checks. */
    sha256: string;
    /** Its size in bytes. */
    bytes: number;
  };
};

/** Install and select the Windows console runtime (ConPTY) a terminal needs for inline images. */
export type ConptyApi = {
  /**
   * Whether the runtime is installed and selected.
   * @supports control.terminal.conpty
   * @platform Windows: the only platform that has it.
   * @throws {E_NOT_SUPPORTED} Off Windows.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   */
  status(): Promise<ConptyStatus>;
  /**
   * Verify and install the fixed Microsoft ConPTY package from lxapp temp storage.
   * @supports control.terminal.conpty
   * @platform Windows: the only platform that has it.
   * @throws {E_NOT_SUPPORTED} Off Windows.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface, or `path` is not this lxapp's temp file.
   * @throws {E_INVALID_DATA} The package fails verification.
   */
  install(options: {
    /** The downloaded package, an `lx://temp/` path. */
    path: ManagedPath;
  }): Promise<ConptyStatus>;
  /**
   * Select the installed runtime for new terminal sessions.
   * @supports control.terminal.conpty
   * @platform Windows: the only platform that has it.
   * @throws {E_NOT_SUPPORTED} Off Windows.
   * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
   * @throws {E_INVALID_STATE} Enabling before the runtime is installed.
   */
  setEnabled(options: {
    /** Use the runtime for new sessions. */
    enabled: boolean;
  }): Promise<ConptyStatus>;
};

/** `lx.control.terminal` inside the bundled Terminal Settings lxapp: settings, color schemes, fonts and the Windows console runtime. */
export type ControlSurfaceTerminalApi = TerminalApi & {
  /** Saved terminal settings, revision-checked on write. */
  readonly settings: TerminalSettingsApi;
  /** Installed color schemes, plus import and live preview. */
  readonly colorSchemes: TerminalColorSchemesApi;
  /** Terminal fonts installed on this machine. */
  readonly fonts: TerminalFontsApi;
  /** The Windows console runtime a terminal needs for inline images. */
  readonly conpty: ConptyApi;
};
