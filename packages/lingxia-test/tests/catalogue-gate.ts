// Compile-time gates: each catalogue member list equals its declared type's keys, and every
// runtime member the shape walk calls is a function. `tsc -p tests/tsconfig.json` fails on drift.
import type {
  Automation,
  BrowserConsole,
  BrowserCookies,
  BrowserDriver,
  ClockDriver,
  DialogDriver,
  DesktopApp,
  DesktopAx,
  DesktopClipboard,
  DesktopDriver,
  DesktopKey,
  DesktopPointer,
  DesktopProcess,
  DesktopWait,
  DesktopWindowDriver,
  DeviceDriver,
  LxAppDriver,
  LxAppManager,
  MockDriver,
  NavDriver,
  NetworkDriver,
  NetworkRoute,
  Scenario,
  FeedbackDriver,
  PageDriver,
  ProfileDriver,
  PageKey,
  PageGesture,
  PagePointer,
  PluginDriver,
  ShellDriver,
  TerminalDriver,
} from '@lingxia/logic/automation';
import type {
  AppAppearanceApi,
  AudioApi,
  AudioPlayer,
  AudioRouteApi,
  AppLanguageApi,
  AutostartApi,
  CacheApi,
  ControlApi,
  ControlPreferencesApi,
  BadgeApi,
  BannerApi,
  CompressVideoTask,
  AppearancePreferenceApi,
  ContrastPreferenceApi,
  LanguagePreferenceApi,
  DownloadTask,
  ClipboardApi,
  FileSystemApi,
  HostApi,
  ControlUpdateInfo,
  ControlUpdateTask,
  Lx,
  LxFile,
  UiApi,
  NavApi,
  PickApi,
  MediaApi,
  NetworkApi,
  DeviceApi,
  OrientationApi,
  WifiApi,
  NotificationApi,
  PageHandle,
  PreviewMediaHandle,
  TabSurface,
  PageSurface,
  Sound,
  SoundVoice,
  Storage,
  WorkspaceApi,
  TabBarApi,
  TrayApi,
  TrayMenuApi,
  ControlUpdateApi,
  LxAppUpdateApi,
  MoreActionsApi,
  LxAppApi,
  UploadTask,
} from '@lingxia/logic';
import type {
  APP_API,
  APP_DISPLAY_API,
  APP_FOLLOW_API,
  APP_UPDATE_API,
  AUDIO_API,
  AUDIO_PLAYER_API,
  AUDIO_ROUTE_API,
  AUTOMATION_API,
  AUTOSTART_API,
  BADGE_API,
  BANNER_API,
  BROWSER_CONSOLE_API,
  BROWSER_COOKIES_API,
  BROWSER_DRIVER_API,
  CACHE_API,
  CLIPBOARD_API,
  CLOCK_DRIVER_API,
  COMPRESS_VIDEO_TASK_API,
  CONTROL_API,
  CONTROL_PREFERENCES_API,
  CONTROL_UPDATE_API,
  CONTROL_UPDATE_INFO_API,
  CONTROL_UPDATE_TASK_API,
  DESKTOP_APP_API,
  DESKTOP_AX_API,
  DESKTOP_CLIPBOARD_API,
  DESKTOP_DRIVER_API,
  DESKTOP_KEY_API,
  DESKTOP_POINTER_API,
  DESKTOP_PROCESS_API,
  DESKTOP_WAIT_API,
  DESKTOP_WINDOW_API,
  DEVICE_API,
  DEVICE_DRIVER_API,
  DIALOG_DRIVER_API,
  DOWNLOAD_TASK_API,
  FEEDBACK_DRIVER_API,
  FILE_SYSTEM_API,
  HOST_API,
  LIVE_API,
  LXAPP_DRIVER_API,
  LXAPP_MANAGER_API,
  LX_API_NAMES,
  LX_FILE_API,
  LX_RUNTIME_SURFACES,
  MEDIA_API,
  MOCK_DRIVER_API,
  MORE_ACTIONS_API,
  NAV_API,
  NAV_DRIVER_API,
  NETWORK_API,
  NETWORK_DRIVER_API,
  NETWORK_ROUTE_API,
  NOTIFICATION_API,
  ORIENTATION_API,
  PAGE_DRIVER_API,
  PAGE_GESTURE_API,
  PAGE_HANDLE_API,
  PAGE_KEY_API,
  PAGE_POINTER_API,
  PAGE_SURFACE_API,
  PERMISSION_API,
  PICK_API,
  PREFERENCE_API,
  PREVIEW_MEDIA_API,
  PROFILE_DRIVER_API,
  SCENARIO_API,
  SERVICE_ENV_API,
  PLUGIN_DRIVER_API,
  SHELL_DRIVER_API,
  SIDEBAR_ACTIONS_API,
  SOUND_API,
  SOUND_VOICE_API,
  STORAGE_API,
  TAB_BAR_API,
  TAB_SURFACE_API,
  TERMINAL_API,
  TERMINAL_DRIVER_API,
  TRAY_API,
  TRAY_MENU_API,
  UI_API,
  UPLOAD_TASK_API,
  WIFI_API,
  WORKSPACE_API,
} from '../src/catalogue.js';

type StringKey<T> = Extract<keyof T, string>;
type Members<T extends readonly string[]> = T[number];
type Exact<T, TMembers extends readonly string[]> = [
  Exclude<StringKey<T>, Members<TMembers>>,
  Exclude<Members<TMembers>, StringKey<T>>,
] extends [never, never]
  ? true
  : false;
type AssertTrue<T extends true> = T;
type PublishedLx = Lx & { automation(): Automation };

export type ManifestGate = [
  AssertTrue<Exact<PublishedLx, typeof LX_API_NAMES>>,
  AssertTrue<Exact<HostApi, typeof HOST_API>>,
  AssertTrue<Exact<ControlApi, typeof CONTROL_API>>,
  AssertTrue<Exact<ControlPreferencesApi, typeof CONTROL_PREFERENCES_API>>,
  AssertTrue<Exact<AutostartApi, typeof AUTOSTART_API>>,
  AssertTrue<Exact<BadgeApi, typeof BADGE_API>>,
  AssertTrue<Exact<BannerApi, typeof BANNER_API>>,
  AssertTrue<Exact<NotificationApi, typeof NOTIFICATION_API>>,
  AssertTrue<Exact<CacheApi, typeof CACHE_API>>,
  AssertTrue<Exact<LanguagePreferenceApi, typeof PREFERENCE_API>>,
  AssertTrue<Exact<AppearancePreferenceApi, typeof PREFERENCE_API>>,
  AssertTrue<Exact<ContrastPreferenceApi, typeof PREFERENCE_API>>,
  AssertTrue<Exact<AppLanguageApi, typeof APP_FOLLOW_API>>,
  AssertTrue<Exact<AppAppearanceApi, typeof APP_FOLLOW_API>>,
  AssertTrue<Exact<TabBarApi, typeof TAB_BAR_API>>,
  AssertTrue<Exact<UiApi, typeof UI_API>>,
  AssertTrue<Exact<PickApi, typeof PICK_API>>,
  AssertTrue<Exact<MediaApi, typeof MEDIA_API>>,
  AssertTrue<Exact<NetworkApi, typeof NETWORK_API>>,
  AssertTrue<Exact<DeviceApi, typeof DEVICE_API>>,
  AssertTrue<Exact<OrientationApi, typeof ORIENTATION_API>>,
  AssertTrue<Exact<WifiApi, typeof WIFI_API>>,
  AssertTrue<Exact<NavApi, typeof NAV_API>>,
  AssertTrue<Exact<ControlApi['terminal'], typeof TERMINAL_API>>,
  AssertTrue<Exact<ControlApi['sidebarActions'], typeof SIDEBAR_ACTIONS_API>>,
  AssertTrue<Exact<ControlApi['appDisplay'], typeof APP_DISPLAY_API>>,
  AssertTrue<Exact<ControlApi['serviceEnv'], typeof SERVICE_ENV_API>>,
  AssertTrue<Exact<DeviceApi['permission'], typeof PERMISSION_API>>,
  AssertTrue<Exact<DeviceApi['timeZone'], typeof LIVE_API>>,
  AssertTrue<Exact<DeviceApi['hourCycle'], typeof LIVE_API>>,
  AssertTrue<Exact<DeviceApi['screen'], typeof LIVE_API>>,
  AssertTrue<Exact<LxAppUpdateApi['pending'], typeof LIVE_API>>,
  AssertTrue<Exact<TrayApi, typeof TRAY_API>>,
  AssertTrue<Exact<TrayMenuApi, typeof TRAY_MENU_API>>,
  AssertTrue<Exact<ControlUpdateApi, typeof CONTROL_UPDATE_API>>,
  AssertTrue<Exact<LxAppUpdateApi, typeof APP_UPDATE_API>>,
  AssertTrue<Exact<MoreActionsApi, typeof MORE_ACTIONS_API>>,
  AssertTrue<Exact<NetworkApi['status'], typeof LIVE_API>>,
  AssertTrue<Exact<FileSystemApi, typeof FILE_SYSTEM_API>>,
  AssertTrue<Exact<ClipboardApi, typeof CLIPBOARD_API>>,
  AssertTrue<Exact<LxFile, typeof LX_FILE_API>>,
  AssertTrue<Exact<Storage, typeof STORAGE_API>>,
  AssertTrue<Exact<LxAppApi, typeof APP_API>>,
  AssertTrue<Exact<AudioApi, typeof AUDIO_API>>,
  AssertTrue<Exact<AudioRouteApi, typeof AUDIO_ROUTE_API>>,
  AssertTrue<Exact<AudioPlayer, typeof AUDIO_PLAYER_API>>,
  AssertTrue<Exact<Sound, typeof SOUND_API>>,
  AssertTrue<Exact<SoundVoice, typeof SOUND_VOICE_API>>,
  AssertTrue<Exact<Automation, typeof AUTOMATION_API>>,
  AssertTrue<Exact<PluginDriver, typeof PLUGIN_DRIVER_API>>,
  AssertTrue<Exact<ShellDriver, typeof SHELL_DRIVER_API>>,
  AssertTrue<Exact<TerminalDriver, typeof TERMINAL_DRIVER_API>>,
  AssertTrue<Exact<LxAppDriver, typeof LXAPP_DRIVER_API>>,
  AssertTrue<Exact<LxAppManager, typeof LXAPP_MANAGER_API>>,
  AssertTrue<Exact<PageDriver, typeof PAGE_DRIVER_API>>,
  AssertTrue<Exact<FeedbackDriver, typeof FEEDBACK_DRIVER_API>>,
  AssertTrue<Exact<PagePointer, typeof PAGE_POINTER_API>>,
  AssertTrue<Exact<PageGesture, typeof PAGE_GESTURE_API>>,
  AssertTrue<Exact<PageKey, typeof PAGE_KEY_API>>,
  AssertTrue<Exact<NavDriver, typeof NAV_DRIVER_API>>,
  AssertTrue<Exact<NetworkDriver, typeof NETWORK_DRIVER_API>>,
  AssertTrue<Exact<NetworkRoute, typeof NETWORK_ROUTE_API>>,
  AssertTrue<Exact<Scenario, typeof SCENARIO_API>>,
  AssertTrue<Exact<MockDriver, typeof MOCK_DRIVER_API>>,
  AssertTrue<Exact<ProfileDriver, typeof PROFILE_DRIVER_API>>,
  AssertTrue<Exact<ClockDriver, typeof CLOCK_DRIVER_API>>,
  AssertTrue<Exact<DialogDriver, typeof DIALOG_DRIVER_API>>,
  AssertTrue<Exact<DeviceDriver, typeof DEVICE_DRIVER_API>>,
  AssertTrue<Exact<BrowserDriver, typeof BROWSER_DRIVER_API>>,
  AssertTrue<Exact<BrowserCookies, typeof BROWSER_COOKIES_API>>,
  AssertTrue<Exact<BrowserConsole, typeof BROWSER_CONSOLE_API>>,
  AssertTrue<Exact<DesktopDriver, typeof DESKTOP_DRIVER_API>>,
  AssertTrue<Exact<DesktopPointer, typeof DESKTOP_POINTER_API>>,
  AssertTrue<Exact<DesktopKey, typeof DESKTOP_KEY_API>>,
  AssertTrue<Exact<DesktopWindowDriver, typeof DESKTOP_WINDOW_API>>,
  AssertTrue<Exact<DesktopClipboard, typeof DESKTOP_CLIPBOARD_API>>,
  AssertTrue<Exact<DesktopAx, typeof DESKTOP_AX_API>>,
  AssertTrue<Exact<DesktopWait, typeof DESKTOP_WAIT_API>>,
  AssertTrue<Exact<DesktopApp, typeof DESKTOP_APP_API>>,
  AssertTrue<Exact<DesktopProcess, typeof DESKTOP_PROCESS_API>>,
  AssertTrue<Exact<DownloadTask, typeof DOWNLOAD_TASK_API>>,
  AssertTrue<Exact<UploadTask, typeof UPLOAD_TASK_API>>,
  AssertTrue<Exact<CompressVideoTask, typeof COMPRESS_VIDEO_TASK_API>>,
  AssertTrue<Exact<ControlUpdateInfo, typeof CONTROL_UPDATE_INFO_API>>,
  AssertTrue<Exact<ControlUpdateTask, typeof CONTROL_UPDATE_TASK_API>>,
  AssertTrue<Exact<PreviewMediaHandle, typeof PREVIEW_MEDIA_API>>,
  AssertTrue<Exact<WorkspaceApi, typeof WORKSPACE_API>>,
  AssertTrue<Exact<PageSurface, typeof PAGE_SURFACE_API>>,
  AssertTrue<Exact<Extract<TabSurface, { scope: 'tab' }>, typeof TAB_SURFACE_API>>,
  AssertTrue<Exact<PageHandle, typeof PAGE_HANDLE_API>>,
];

type FunctionKeys<T> = {
  [K in StringKey<T>]-?: NonNullable<T[K]> extends (...args: never[]) => unknown ? K : never;
}[StringKey<T>];

/** The declared type each Logic runtime surface walks. */
type RuntimeSurfaceTypes = {
  lx: PublishedLx;
  'lx.host': HostApi;
  'lx.host.banner': BannerApi;
  'lx.host.notification': NotificationApi;
  'lx.control': ControlApi;
  'lx.control.update': ControlUpdateApi;
  'lx.control.autostart': AutostartApi;
  'lx.control.cache': CacheApi;
  'lx.control.preferences': ControlPreferencesApi;
  'lx.control.preferences.language': LanguagePreferenceApi;
  'lx.control.preferences.appearance': AppearancePreferenceApi;
  'lx.control.preferences.contrast': ContrastPreferenceApi;
  'lx.app.language': AppLanguageApi;
  'lx.app.appearance': AppAppearanceApi;
  'lx.app.tabBar': TabBarApi;
  'lx.ui': UiApi;
  'lx.pick': PickApi;
  'lx.device': DeviceApi;
  'lx.device.orientation': OrientationApi;
  'lx.device.timeZone': DeviceApi['timeZone'];
  'lx.device.hourCycle': DeviceApi['hourCycle'];
  'lx.device.screen': DeviceApi['screen'];
  'lx.network': NetworkApi;
  'lx.network.status': NetworkApi['status'];
  'lx.network.wifi': WifiApi;
  'lx.media': MediaApi;
  'lx.nav': NavApi;
  'lx.control.terminal': ControlApi['terminal'];
  'lx.control.workspace': WorkspaceApi;
  'lx.control.sidebarActions': ControlApi['sidebarActions'];
  'lx.control.appDisplay': ControlApi['appDisplay'];
  'lx.control.serviceEnv': ControlApi['serviceEnv'];
  'lx.device.permission': DeviceApi['permission'];
  'lx.control.badge': BadgeApi;
  'lx.control.tray': TrayApi;
  'lx.control.tray.menu': TrayMenuApi;
  'lx.fs': FileSystemApi;
  'lx.clipboard': ClipboardApi;
  'lx.storage': Storage;
  'lx.app': LxAppApi;
  'lx.app.update': LxAppUpdateApi;
  'lx.app.update.pending': LxAppUpdateApi['pending'];
  'lx.app.moreActions': MoreActionsApi;
  'lx.audio': AudioApi;
  'lx.audio.route': AudioRouteApi;
};

/**
 * `surface.member` for each runtime member the shape check would require to be a
 * function while its declared type is not one (an object such as `preference`
 * belongs in `properties`).
 */
type RuntimeKindMismatch<S> = S extends { name: infer N; members: infer M extends readonly string[] }
  ? N extends keyof RuntimeSurfaceTypes
    ? `${N}.${Exclude<
        Members<M>,
        (S extends { properties: infer P extends readonly string[] } ? Members<P> : never)
        | FunctionKeys<RuntimeSurfaceTypes[N]>
      >}`
    : never
  : never;
type AssertNever<T extends never> = T;
type RuntimeSurfaceName = (typeof LX_RUNTIME_SURFACES)[number]['name'];

export type RuntimeKindGate = [
  AssertNever<RuntimeKindMismatch<(typeof LX_RUNTIME_SURFACES)[number]>>,
  // Every Logic surface has a declared type to check against.
  AssertNever<Exclude<Extract<(typeof LX_RUNTIME_SURFACES)[number], { layer: 'logic' }>['name'], keyof RuntimeSurfaceTypes>>,
  AssertNever<Exclude<keyof RuntimeSurfaceTypes, RuntimeSurfaceName>>,
];
