export const SHOWCASE_PAGE_EXPECTATIONS = [
  { page: 'home', text: ['Lightweight Application Framework', '轻量应用框架'] },
  { page: 'surface', text: 'Page lifecycle' },
  { page: 'feedback', text: 'Help us improve' },
  { page: 'api', text: 'capabilities provided by LingXia' },
  { page: 'video', text: 'HTML Video' },
  { page: 'media', text: 'lx.pick.media / lx.media.preview' },
  { page: 'audio', text: ['lx.audio.createPlayer plays a native queue', 'lx.audio is not available'] },
  { page: 'ui', text: 'navigateTo/Back, redirectTo' },
  { page: 'device', text: 'Get Device Information' },
  { page: 'wifi', text: 'WiFi Management' },
  { page: 'system', text: 'Fetch App Base Info' },
  { page: 'location', text: 'Current Location' },
  { page: 'file', text: 'PDF via lx.network.download()' },
  { page: 'share', text: 'lx.share opens the native system share sheet.' },
  { page: 'clipboard', text: 'lx.clipboard reads and writes the system clipboard.' },
  { page: 'components', text: 'Native-backed UI components' },
  { page: 'pull-to-refresh', text: 'Refresh Status' },
  { page: 'todo', text: ['No tasks yet', 'Mark all as complete'] },
  { page: 'stream', text: 'Stream Demo' },
  { page: 'channel', text: 'Recent Ticks' },
  { page: 'spec-embedded', text: 'Host page of the embedded-document specs.' },
  { page: 'leave-guard', text: 'Edit the draft, then go back or home' },
] as const;

export const SHOWCASE_PAGES = SHOWCASE_PAGE_EXPECTATIONS.map(({ page }) => page);

export type ShowcasePage = (typeof SHOWCASE_PAGE_EXPECTATIONS)[number]['page'];

export const SHOWCASE_PAGE_TITLES: Record<ShowcasePage, string> = {
  home: 'Home',
  surface: 'Opened Page',
  feedback: 'Feedback',
  api: 'API',
  video: 'Video',
  media: 'Media APIs',
  audio: 'Audio',
  ui: 'User Interface',
  device: 'Device',
  wifi: 'WiFi',
  system: 'System',
  location: 'Location',
  file: 'File',
  share: 'Share',
  clipboard: 'Clipboard',
  components: 'Components',
  'pull-to-refresh': 'Pull Down Refresh',
  todo: 'ToDo',
  stream: 'Stream',
  channel: 'Channel',
  'spec-embedded': 'Embedded Document',
  // Declared per language; the document <title> bakes the first entry.
  'leave-guard': 'Leave guard',
};
