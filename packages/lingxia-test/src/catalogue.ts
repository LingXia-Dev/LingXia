// The runtime inventory of the published lx surface: each surface member plus what `api.json`
// does not know (layer, members injected only where they apply, fixtures, factories). The member
// lists are pinned to the declared types by tests/catalogue-gate.ts.
export const LX_API_NAMES = [
  'host',
  'control',
  'app',
  'audio',
  'automation',
  'clipboard',
  'fs',
  'nav',
  'openExternal',
  'device',
  'media',
  'network',
  'openFile',
  'pick',
  'share',
  'storage',
  'supports',
  'ui',
] as const;

export const HOST_API = ['banner', 'info', 'notification'] as const;
// `banner` and `notification` are injected only where they apply, so a runtime
// walk of `lx.host` must not require them.
export const HOST_RUNTIME_API = HOST_API.filter(
  (name): name is Exclude<(typeof HOST_API)[number], 'banner' | 'notification'> =>
    name !== 'banner' && name !== 'notification',
);
export const CONTROL_API = [
  'activate',
  'appDisplay',
  'autostart',
  'badge',
  'cache',
  'exit',
  'preferences',
  'screenshot',
  'serviceEnv',
  'sidebarActions',
  'terminal',
  'tray',
  'update',
  'workspace',
] as const;
// `autostart`, `cache` and `terminal` are injected only where they apply, so a
// runtime walk of `lx.control` must not require them.
type ControlOptionalMember = 'autostart' | 'cache' | 'terminal';
export const CONTROL_RUNTIME_API = CONTROL_API.filter(
  (name): name is Exclude<(typeof CONTROL_API)[number], ControlOptionalMember> =>
    name !== 'autostart' && name !== 'cache' && name !== 'terminal',
);
export const CONTROL_PREFERENCES_API = ['appearance', 'contrast', 'language'] as const;
export const AUTOSTART_API = ['disable', 'enable', 'isEnabled'] as const;
export const BADGE_API = ['clear', 'set'] as const;
export const BANNER_API = ['dismiss', 'show'] as const;
export const NOTIFICATION_API = ['cancel', 'cancelAll', 'show'] as const;
export const CACHE_API = ['clear', 'size'] as const;
/** `Live<T>`: every value that changes. */
export const LIVE_API = ['get', 'watch'] as const;
// The lxapp follows what it renders in; only the Control app's `lx.control.preferences` sets it.
export const APP_FOLLOW_API = LIVE_API;
export const PREFERENCE_API = ['get', 'set', 'watch'] as const;
export const CONTROL_UPDATE_API = ['check', 'claim'] as const;
export const TAB_BAR_API = ['update'] as const;
export const UI_API = ['actionSheet', 'alert', 'confirm', 'toast'] as const;
export const PICK_API = ['capture', 'code', 'directory', 'file', 'files', 'media'] as const;
export const DEVICE_API = [
  'haptics',
  'hourCycle',
  'info',
  'location',
  'onKeyDown',
  'onKeyUp',
  'orientation',
  'permission',
  'screen',
  'systemSettings',
  'timeZone',
] as const;
export const ORIENTATION_API = LIVE_API;
export const NETWORK_API = ['download', 'sse', 'status', 'upload', 'wifi'] as const;
export const WIFI_API = ['connect', 'current', 'list', 'onChange'] as const;
export const MEDIA_API = ['compressImage', 'compressVideo', 'imageInfo', 'preview', 'saveToLibrary', 'videoInfo', 'videoThumbnail'] as const;
export const NAV_API = ['back', 'current', 'go', 'isPage', 'leaveApp', 'open', 'reset', 'surface'] as const;
export const TERMINAL_API = ['open'] as const;
export const WORKSPACE_API = ['collapse', 'get', 'list', 'move', 'open', 'openDeclared', 'restore'] as const;
export const APP_DISPLAY_API = ['get', 'update'] as const;
export const SERVICE_ENV_API = ['get', 'set'] as const;
export const PERMISSION_API = ['get', 'request'] as const;
export const SIDEBAR_ACTIONS_API = ['remove', 'replace', 'update'] as const;
export const TRAY_API = ['menu', 'onClick', 'update'] as const;
export const TRAY_MENU_API = ['replace'] as const;
export const CLIPBOARD_API = ['clear', 'kinds', 'read', 'readText', 'write', 'writeText'] as const;
export const FILE_SYSTEM_API = [
  'copy',
  'exists',
  'file',
  'mkdir',
  'readDir',
  'remove',
  'rename',
  'stat',
  'userCache',
  'userData',
  'write',
] as const;
export const LX_FILE_API = [
  'arrayBuffer',
  'base64',
  'bytes',
  'exists',
  'json',
  'path',
  'stat',
  'text',
] as const;
export const STORAGE_API = ['clear', 'delete', 'get', 'has', 'info', 'list', 'set'] as const;
export const APP_API = ['appearance', 'info', 'language', 'moreActions', 't', 'tabBar', 'update'] as const;
export const APP_UPDATE_API = ['apply', 'onError', 'pending'] as const;
export const MORE_ACTIONS_API = ['replace'] as const;
export const AUDIO_API = ['createPlayer', 'loadSound', 'route'] as const;
export const AUDIO_ROUTE_API = LIVE_API;
export const AUDIO_PLAYER_API = [
  'dispose',
  'load',
  'next',
  'onError',
  'onInterruption',
  'onItemChange',
  'pause',
  'play',
  'previous',
  'seek',
  'setMuted',
  'setOutput',
  'setPlaybackRate',
  'setRepeat',
  'setVolume',
  'skipTo',
  'state',
  'stop',
] as const;
export const SOUND_API = ['dispose', 'durationMs', 'play', 'stopAll'] as const;
export const SOUND_VOICE_API = ['ended', 'stop'] as const;

export const AUTOMATION_API = [
  'browser',
  'desktop',
  'device',
  'lxapp',
  'lxapps',
  'plugin',
  'shell',
  'terminal',
] as const;
export const PLUGIN_DRIVER_API = ['closeAllNative', 'closeNative', 'openNative', 'openUrlCallback'] as const;
export const SHELL_DRIVER_API = ['pins', 'setPin', 'reorderPins'] as const;
export const TERMINAL_DRIVER_API = ['input', 'newTab', 'setMaximized', 'snapshot', 'split'] as const;
export const LXAPP_DRIVER_API = ['clock', 'dialogs', 'eval', 'feedback', 'info', 'mock', 'nav', 'network', 'page', 'pages', 'profile', 'setAsideCollapsed', 'surfaceLayout', 'system'] as const;
export const MOCK_DRIVER_API = ['reset', 'use'] as const;
export const CLOCK_DRIVER_API = ['install', 'runAll', 'setSystemTime', 'tick', 'uninstall'] as const;
export const DIALOG_DRIVER_API = [
  'actionSheets',
  'answerNextActionSheet',
  'answerNextModal',
  'modals',
  'setAnswerMode',
  'toasts',
  'unanswered',
  'unwatch',
  'watch',
] as const;
export const PROFILE_DRIVER_API = ['checkpoint', 'drop', 'restore'] as const;
export const NETWORK_DRIVER_API = ['captureResponses', 'requests', 'responses', 'route', 'unrouteAll'] as const;
export const NETWORK_ROUTE_API = ['id', 'pattern', 'requests', 'requestsAfter', 'unroute'] as const;
export const SCENARIO_API = ['calls', 'callsAfter', 'name', 'rules', 'unroute', 'variant'] as const;
export const LXAPP_MANAGER_API = [
  'applink',
  'close',
  'current',
  'list',
  'open',
  'restart',
  'screenshot',
  'uninstall',
  'windows',
] as const;
export const PAGE_DRIVER_API = [
  'action',
  'advanceFrames',
  'advanceMotion',
  'advanceTime',
  'blur',
  'click',
  'dblclick',
  'environment',
  'eval',
  'fill',
  'gesture',
  'hud',
  'key',
  'loseDevice',
  'pinState',
  'refuseWebGPU',
  'pointer',
  'semanticAction',
  'press',
  'query',
  'screenshot',
  'scroll',
  'scrollTo',
  'selectOption',
  'tree',
  'type',
  'uiFrame',
  'waitFor',
] as const;
export const FEEDBACK_DRIVER_API = [
  'blur',
  'click',
  'dblclick',
  'fill',
  'press',
  'query',
  'screenshot',
  'scrollTo',
  'selectOption',
  'semanticAction',
  'state',
  'tree',
  'type',
  'uiFrame',
] as const;
export const PAGE_POINTER_API = ['click', 'down', 'drag', 'move', 'scroll', 'up'] as const;
export const PAGE_KEY_API = ['press', 'type'] as const;
export const PAGE_GESTURE_API = ['capabilities', 'chrome', 'edgeBack', 'inputs', 'orientWindow', 'perform', 'refreshIndicator', 'viewport'] as const;
export const NAV_DRIVER_API = [
  'back',
  'current',
  'go',
  'info',
  'press',
  'reset',
  'stack',
] as const;
export const DEVICE_DRIVER_API = ['get', 'list', 'set'] as const;
export const BROWSER_DRIVER_API = [
  'activate',
  'back',
  'check',
  'click',
  'close',
  'console',
  'cookies',
  'current',
  'drag',
  'eval',
  'fill',
  'forward',
  'hover',
  'open',
  'press',
  'query',
  'reload',
  'screenshot',
  'scroll',
  'scrollTo',
  'selectOption',
  'setInputFiles',
  'snapshot',
  'tabs',
  'text',
  'type',
  'uncheck',
  'wait',
] as const;
export const BROWSER_COOKIES_API = ['clear', 'delete', 'list', 'set'] as const;
export const BROWSER_CONSOLE_API = ['clear', 'list'] as const;
export const DESKTOP_DRIVER_API = [
  'app',
  'ax',
  'clipboard',
  'displays',
  'doctor',
  'key',
  'permissions',
  'pixel',
  'pointer',
  'process',
  'screenshot',
  'snapshot',
  'wait',
  'window',
  'windows',
] as const;
export const DESKTOP_POINTER_API = ['click', 'down', 'drag', 'move', 'scroll', 'up'] as const;
export const DESKTOP_KEY_API = ['down', 'press', 'type', 'up'] as const;
export const DESKTOP_WINDOW_API = [
  'activate',
  'close',
  'focus',
  'maximize',
  'minimize',
  'moveTo',
  'moveToDisplay',
  'raise',
  'resize',
  'restore',
  'setAlwaysOnTop',
  'status',
] as const;
export const DESKTOP_CLIPBOARD_API = ['clear', 'get', 'paste', 'set'] as const;
export const DESKTOP_AX_API = [
  'collapse',
  'expand',
  'focus',
  'hitTest',
  'invoke',
  'query',
  'scrollIntoView',
  'select',
  'setValue',
  'tree',
] as const;
export const DESKTOP_WAIT_API = ['ax', 'pixel', 'window'] as const;
export const DESKTOP_APP_API = ['launch', 'quit'] as const;
export const DESKTOP_PROCESS_API = ['kill', 'list'] as const;

export const LX_RUNTIME_SURFACES = [
  {
    name: 'lx',
    layer: 'logic',
    expression: 'lx',
    members: LX_API_NAMES,
    properties: [
      'app',
      'audio',
      'clipboard',
      'control',
      'fs',
      'device',
      'host',
      'media',
      'nav',
      'network',
      'pick',
      'storage',
      'ui',
    ],
  },
  {
    name: 'lx.host',
    layer: 'logic',
    expression: 'lx.host',
    members: HOST_RUNTIME_API,
    properties: ['info'],
  },
  {
    name: 'lx.host.banner',
    layer: 'logic',
    expression: 'lx.host.banner',
    members: BANNER_API,
  },
  {
    name: 'lx.host.notification',
    layer: 'logic',
    expression: 'lx.host.notification',
    members: NOTIFICATION_API,
  },
  {
    name: 'lx.control',
    layer: 'logic',
    expression: 'lx.control',
    members: CONTROL_RUNTIME_API,
    properties: ['appDisplay', 'badge', 'preferences', 'serviceEnv', 'sidebarActions', 'tray', 'update', 'workspace'],
  },
  {
    name: 'lx.control.serviceEnv',
    layer: 'logic',
    expression: 'lx.control.serviceEnv',
    members: SERVICE_ENV_API,
  },
  {
    name: 'lx.control.update',
    layer: 'logic',
    expression: 'lx.control.update',
    members: CONTROL_UPDATE_API,
  },
  {
    name: 'lx.control.autostart',
    layer: 'logic',
    expression: 'lx.control.autostart',
    members: AUTOSTART_API,
  },
  {
    name: 'lx.control.badge',
    layer: 'logic',
    expression: 'lx.control.badge',
    members: BADGE_API,
  },
  {
    name: 'lx.control.cache',
    layer: 'logic',
    expression: 'lx.control.cache',
    members: CACHE_API,
  },
  {
    name: 'lx.control.preferences',
    layer: 'logic',
    expression: 'lx.control.preferences',
    members: CONTROL_PREFERENCES_API,
    properties: CONTROL_PREFERENCES_API,
  },
  {
    name: 'lx.control.preferences.language',
    layer: 'logic',
    expression: 'lx.control.preferences.language',
    members: PREFERENCE_API,
  },
  {
    name: 'lx.control.preferences.appearance',
    layer: 'logic',
    expression: 'lx.control.preferences.appearance',
    members: PREFERENCE_API,
  },
  {
    name: 'lx.control.preferences.contrast',
    layer: 'logic',
    expression: 'lx.control.preferences.contrast',
    members: PREFERENCE_API,
  },
  {
    name: 'lx.app.language',
    layer: 'logic',
    expression: 'lx.app.language',
    members: APP_FOLLOW_API,
  },
  {
    name: 'lx.app.appearance',
    layer: 'logic',
    expression: 'lx.app.appearance',
    members: APP_FOLLOW_API,
  },


  {
    name: 'lx.app.tabBar',
    layer: 'logic',
    expression: 'lx.app.tabBar',
    members: TAB_BAR_API,
  },
  {
    name: 'lx.ui',
    layer: 'logic',
    expression: 'lx.ui',
    members: UI_API,
  },
  {
    name: 'lx.pick',
    layer: 'logic',
    expression: 'lx.pick',
    members: PICK_API,
  },
  {
    name: 'lx.device',
    layer: 'logic',
    expression: 'lx.device',
    members: DEVICE_API,
    properties: ['hourCycle', 'info', 'orientation', 'permission', 'screen', 'timeZone'],
  },
  {
    name: 'lx.device.permission',
    layer: 'logic',
    expression: 'lx.device.permission',
    members: PERMISSION_API,
  },
  {
    name: 'lx.device.orientation',
    layer: 'logic',
    expression: 'lx.device.orientation',
    members: ORIENTATION_API,
  },
  {
    name: 'lx.device.timeZone',
    layer: 'logic',
    expression: 'lx.device.timeZone',
    members: LIVE_API,
  },
  {
    name: 'lx.device.hourCycle',
    layer: 'logic',
    expression: 'lx.device.hourCycle',
    members: LIVE_API,
  },
  {
    name: 'lx.device.screen',
    layer: 'logic',
    expression: 'lx.device.screen',
    members: LIVE_API,
  },
  {
    name: 'lx.network',
    layer: 'logic',
    expression: 'lx.network',
    members: NETWORK_API,
    properties: ['status', 'wifi'],
  },
  {
    name: 'lx.network.status',
    layer: 'logic',
    expression: 'lx.network.status',
    members: LIVE_API,
  },
  {
    name: 'lx.network.wifi',
    layer: 'logic',
    expression: 'lx.network.wifi',
    members: WIFI_API,
  },
  {
    name: 'lx.media',
    layer: 'logic',
    expression: 'lx.media',
    members: MEDIA_API,
  },
  {
    name: 'lx.nav',
    layer: 'logic',
    expression: 'lx.nav',
    members: NAV_API,
    properties: ['current'],
  },
  {
    name: 'lx.control.terminal',
    layer: 'logic',
    expression: 'lx.control.terminal',
    members: TERMINAL_API,
  },
  {
    name: 'lx.audio',
    layer: 'logic',
    expression: 'lx.audio',
    members: AUDIO_API,
    properties: ['route'],
  },
  {
    name: 'lx.audio.route',
    layer: 'logic',
    expression: 'lx.audio.route',
    members: AUDIO_ROUTE_API,
  },

  {
    name: 'lx.control.workspace',
    layer: 'logic',
    expression: 'lx.control.workspace',
    members: WORKSPACE_API,
  },
  {
    name: 'lx.control.sidebarActions',
    layer: 'logic',
    expression: 'lx.control.sidebarActions',
    members: SIDEBAR_ACTIONS_API,
  },
  {
    name: 'lx.control.appDisplay',
    layer: 'logic',
    expression: 'lx.control.appDisplay',
    members: APP_DISPLAY_API,
  },
  { name: 'lx.control.tray', layer: 'logic', expression: 'lx.control.tray', members: TRAY_API, properties: ['menu'] },
  { name: 'lx.control.tray.menu', layer: 'logic', expression: 'lx.control.tray.menu', members: TRAY_MENU_API },
  {
    name: 'lx.fs',
    layer: 'logic',
    expression: 'lx.fs',
    members: FILE_SYSTEM_API,
    properties: ['userCache', 'userData'],
  },
  { name: 'lx.clipboard', layer: 'logic', expression: 'lx.clipboard', members: CLIPBOARD_API },
  { name: 'lx.storage', layer: 'logic', expression: 'lx.storage', members: STORAGE_API },
  { name: 'lx.app', layer: 'logic', expression: 'lx.app', members: APP_API, properties: ['appearance', 'info', 'language', 'moreActions', 'tabBar', 'update'] },
  { name: 'lx.app.update', layer: 'logic', expression: 'lx.app.update', members: APP_UPDATE_API, properties: ['pending'] },
  { name: 'lx.app.update.pending', layer: 'logic', expression: 'lx.app.update.pending', members: LIVE_API },
  { name: 'lx.app.moreActions', layer: 'logic', expression: 'lx.app.moreActions', members: MORE_ACTIONS_API },
  {
    name: 'Automation',
    layer: 'automation',
    expression: 'lx.automation()',
    members: AUTOMATION_API,
    // The desktop tier is deliberately absent on mobile hosts. Keep the
    // portable shape contract honest while the desktop entry covers it on
    // Windows and macOS.
    optionalMembers: ['desktop'],
    properties: ['browser', 'desktop', 'device', 'lxapps', 'plugin', 'shell', 'terminal'],
  },
  { name: 'PluginDriver', layer: 'automation', expression: 'lx.automation().plugin', members: PLUGIN_DRIVER_API },
  { name: 'ShellDriver', layer: 'automation', expression: 'lx.automation().shell', members: SHELL_DRIVER_API },
  {
    name: 'TerminalDriver',
    layer: 'automation',
    expression: 'lx.automation().terminal',
    members: TERMINAL_DRIVER_API,
  },
  {
    name: 'LxAppDriver',
    layer: 'automation',
    expression: 'lx.automation().lxapp()',
    members: LXAPP_DRIVER_API,
    properties: ['clock', 'dialogs', 'feedback', 'mock', 'nav', 'network', 'page', 'profile', 'system'],
  },
  { name: 'MockDriver', layer: 'automation', expression: 'lx.automation().lxapp().mock', members: MOCK_DRIVER_API },
  {
    name: 'PageDriver',
    layer: 'automation',
    expression: 'lx.automation().lxapp().page',
    members: PAGE_DRIVER_API,
    properties: ['gesture', 'key', 'pointer'],
  },
  { name: 'PageGesture', layer: 'automation', expression: 'lx.automation().lxapp().page.gesture', members: PAGE_GESTURE_API },
  { name: 'PagePointer', layer: 'automation', expression: 'lx.automation().lxapp().page.pointer', members: PAGE_POINTER_API },
  { name: 'PageKey', layer: 'automation', expression: 'lx.automation().lxapp().page.key', members: PAGE_KEY_API },
  { name: 'NavDriver', layer: 'automation', expression: 'lx.automation().lxapp().nav', members: NAV_DRIVER_API },
  {
    name: 'NetworkDriver',
    layer: 'automation',
    expression: 'lx.automation().lxapp().network',
    members: NETWORK_DRIVER_API,
  },
  {
    name: 'ProfileDriver',
    layer: 'automation',
    expression: 'lx.automation().lxapp().profile',
    members: PROFILE_DRIVER_API,
  },
  {
    name: 'ClockDriver',
    layer: 'automation',
    expression: 'lx.automation().lxapp().clock',
    members: CLOCK_DRIVER_API,
  },
  {
    name: 'DialogDriver',
    layer: 'automation',
    expression: 'lx.automation().lxapp().dialogs',
    members: DIALOG_DRIVER_API,
  },
  {
    name: 'NetworkRoute',
    layer: 'automation',
    expression: 'lx.automation().lxapp().network.route()',
    members: NETWORK_ROUTE_API,
    properties: ['id', 'pattern'],
  },
  {
    name: 'Scenario',
    layer: 'automation',
    expression: 'lx.automation().lxapp().mock.use()',
    members: SCENARIO_API,
    properties: ['name', 'rules', 'variant'],
  },
  { name: 'LxAppManager', layer: 'automation', expression: 'lx.automation().lxapps', members: LXAPP_MANAGER_API },
  { name: 'DeviceDriver', layer: 'automation', expression: 'lx.automation().device', members: DEVICE_DRIVER_API },
  {
    name: 'BrowserDriver',
    layer: 'automation',
    expression: 'lx.automation().browser',
    members: BROWSER_DRIVER_API,
    properties: ['console', 'cookies'],
  },
  { name: 'BrowserConsole', layer: 'automation', expression: 'lx.automation().browser.console', members: BROWSER_CONSOLE_API },
  { name: 'BrowserCookies', layer: 'automation', expression: 'lx.automation().browser.cookies', members: BROWSER_COOKIES_API },
  {
    name: 'DesktopDriver',
    layer: 'automation',
    expression: 'lx.automation().desktop',
    members: DESKTOP_DRIVER_API,
    optional: true,
    properties: ['app', 'ax', 'clipboard', 'key', 'pointer', 'process', 'wait', 'window'],
  },
  { name: 'DesktopPointer', layer: 'automation', expression: 'lx.automation().desktop.pointer', members: DESKTOP_POINTER_API, optional: true },
  { name: 'DesktopKey', layer: 'automation', expression: 'lx.automation().desktop.key', members: DESKTOP_KEY_API, optional: true },
  { name: 'DesktopWindow', layer: 'automation', expression: 'lx.automation().desktop.window', members: DESKTOP_WINDOW_API, optional: true },
  { name: 'DesktopClipboard', layer: 'automation', expression: 'lx.automation().desktop.clipboard', members: DESKTOP_CLIPBOARD_API, optional: true },
  { name: 'DesktopAx', layer: 'automation', expression: 'lx.automation().desktop.ax', members: DESKTOP_AX_API, optional: true },
  { name: 'DesktopWait', layer: 'automation', expression: 'lx.automation().desktop.wait', members: DESKTOP_WAIT_API, optional: true },
  { name: 'DesktopApp', layer: 'automation', expression: 'lx.automation().desktop.app', members: DESKTOP_APP_API, optional: true },
  { name: 'DesktopProcess', layer: 'automation', expression: 'lx.automation().desktop.process', members: DESKTOP_PROCESS_API, optional: true },
] as const;

export const DOWNLOAD_TASK_API = ["result", "pause", "resume", "cancel"] as const;
export const UPLOAD_TASK_API = ["result", "cancel"] as const;
export const COMPRESS_VIDEO_TASK_API = ["result", "cancel"] as const;
export const CONTROL_UPDATE_INFO_API = ['apply', 'releaseNotes', 'size', 'version', 'via'] as const;
export const CONTROL_UPDATE_TASK_API = ["result"] as const;
export const PREVIEW_MEDIA_API = ['current', 'opened', 'result'] as const;
export const PAGE_SURFACE_API = [
  'alive',
  'close',
  'closed',
  'focus',
  'hide',
  'key',
  'kind',
  'onMessage',
  'opened',
  'placement',
  'result',
  'send',
  'show',
  'visible',
] as const;
export const TAB_SURFACE_API = [
  'activate',
  'alive',
  'close',
  'closed',
  'key',
  'kind',
  'opened',
  'placement',
  'scope',
  'visible',
] as const;
export const PAGE_HANDLE_API = ['close', 'onMessage', 'opened', 'result', 'send'] as const;

export const LX_RETURNED_OBJECT_SURFACES = [
  {
    name: 'LxFile',
    members: LX_FILE_API,
    properties: ['path'],
    optionalProperties: [],
    fixture: 'runtime-safe',
    factory: 'lx.fs.file',
  },
  {
    name: 'AudioPlayer',
    members: AUDIO_PLAYER_API,
    properties: ['state'],
    optionalProperties: [],
    fixture: 'external-media',
    factory: 'lx.audio.createPlayer',
    optional: true,
  },
  {
    name: 'Sound',
    members: SOUND_API,
    properties: ['durationMs'],
    optionalProperties: [],
    fixture: 'external-media',
    factory: 'lx.audio.loadSound',
    optional: true,
  },
  {
    name: 'SoundVoice',
    members: SOUND_VOICE_API,
    properties: ['ended'],
    optionalProperties: [],
    fixture: 'external-media',
    factory: 'Sound.play',
    optional: true,
  },
  {
    name: 'DownloadTask',
    members: DOWNLOAD_TASK_API,
    properties: ['result'],
    optionalProperties: [],
    fixture: 'external-service',
    factory: 'lx.network.download',
  },
  {
    name: 'UploadTask',
    members: UPLOAD_TASK_API,
    properties: ['result'],
    optionalProperties: [],
    fixture: 'external-service',
    factory: 'lx.network.upload',
  },
  {
    name: 'CompressVideoTask',
    members: COMPRESS_VIDEO_TASK_API,
    properties: ['result'],
    optionalProperties: [],
    fixture: 'external-media',
    factory: 'lx.media.compressVideo',
  },
  {
    name: 'ControlUpdateInfo',
    members: CONTROL_UPDATE_INFO_API,
    properties: ['via', 'releaseNotes', 'size', 'version'],
    optionalProperties: ['releaseNotes', 'size'],
    fixture: 'external-service',
    factory: 'lx.control.update.check()',
  },
  {
    name: 'ControlUpdateTask',
    members: CONTROL_UPDATE_TASK_API,
    properties: ['result'],
    optionalProperties: [],
    fixture: 'external-service',
    factory: 'ControlUpdateInfo.apply',
  },
  {
    name: 'PreviewMediaHandle',
    members: PREVIEW_MEDIA_API,
    properties: ['current', 'opened', 'result'],
    optionalProperties: [],
    fixture: 'external-ui',
    factory: 'lx.media.preview',
  },
  {
    name: 'PageSurface',
    members: PAGE_SURFACE_API,
    properties: ['alive', 'closed', 'key', 'kind', 'opened', 'placement', 'result', 'visible'],
    optionalProperties: ['key'],
    fixture: 'surface',
    factory: 'lx.nav.open',
  },
  {
    name: 'TabSurface',
    members: TAB_SURFACE_API,
    properties: ['alive', 'closed', 'key', 'kind', 'opened', 'placement', 'scope', 'visible'],
    optionalProperties: ['key'],
    fixture: 'surface',
    factory: 'lx.nav.open',
  },
  {
    name: 'PageHandle',
    members: PAGE_HANDLE_API,
    properties: ['opened', 'result'],
    fixture: 'navigation',
    factory: 'lx.nav.open',
  },
] as const;

/**
 * Shape coverage a run on any host must prove. A surface marked `optional`, or
 * a member listed in `optionalMembers`, is absent on hosts that do not build
 * it, so a suite that skips it has not covered it. Requiring it here would let the
 * covers gate report a surface nobody touched as proven.
 */
export const LX_REQUIRED_RUNTIME_SHAPE_NAMES = [
  ...LX_RUNTIME_SURFACES.flatMap((surface) => {
    if ('optional' in surface && surface.optional) return [];
    const optionalMembers: readonly string[] =
      'optionalMembers' in surface ? surface.optionalMembers : [];
    return surface.members
      .filter((member) => !optionalMembers.includes(member))
      .map((member) => `shape:${surface.name}.${member}`);
  }),
  ...LX_RETURNED_OBJECT_SURFACES
    .filter((surface) => surface.fixture === 'runtime-safe'
      && !('optional' in surface && surface.optional))
    .flatMap(({ name, members }) => members.map((member) => `shape:${name}.${member}`)),
];
