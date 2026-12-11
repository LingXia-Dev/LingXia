// The fix each denied global's build error suggests, by name; a name not listed gets the default
// in `deniedGlobal`. Every name here must be in the deny table (tests/worker-scope.test.mjs).
const range = (prefix, names) => names.map(name => prefix + name);

export const DENIED_HINTS = [
  [['WebSocket', 'EventSource', 'XMLHttpRequest', 'XMLHttpRequestEventTarget', 'XMLHttpRequestUpload', 'WebTransport', 'WebTransportBidirectionalStream', 'WebTransportDatagramDuplexStream', 'WebTransportError', 'RTCDataChannel'],
    'go through Logic with `lx.*` and reach it from the page with an action or `useChannel`; `fetch` reads files and granted URLs'],
  [['setTimeout', 'setInterval', 'clearTimeout', 'clearInterval'],
    'use `useTimer` or `useEvery`, which follow the page\'s shown time, or `requestAnimationFrame` for frames'],
  [['queueMicrotask'], 'use `Promise.resolve().then(…)`'],
  [['structuredClone'], 'copy plain data with a spread or JSON'],
  [['indexedDB', 'caches', 'Cache', 'CacheStorage', 'StorageManager', 'CookieStore', 'CookieStoreManager', ...range('IDB', ['Cursor', 'CursorWithValue', 'Database', 'Factory', 'Index', 'KeyRange', 'ObjectStore', 'OpenDBRequest', 'Request', 'Transaction', 'VersionChangeEvent'])],
    'keep stored data in Logic with `lx.*` and pass it to the page as data'],
  [['importScripts'], 'import the module; the build bundles it'],
  [['postMessage', 'onmessage', 'onmessageerror', 'close', 'name', 'MessageChannel', 'MessagePort', 'MessageEvent', 'BroadcastChannel', 'Worker', 'DedicatedWorkerGlobalScope', 'SharedWorkerGlobalScope', 'ServiceWorker', 'ServiceWorkerContainer', 'ServiceWorkerGlobalScope', 'ServiceWorkerRegistration'],
    'a page is not a worker another context messages; talk to Logic through actions and `useChannel`'],
  [['crypto', 'Crypto', 'CryptoKey', 'SubtleCrypto'], 'do cryptography in Logic with `lx.*` and reach it through an action'],
  [[...range('WebGL', ['2RenderingContext', 'ActiveInfo', 'Buffer', 'ContextEvent', 'Framebuffer', 'Program', 'Query', 'Renderbuffer', 'RenderingContext', 'Sampler', 'Shader', 'ShaderPrecisionFormat', 'Sync', 'Texture', 'TransformFeedback', 'UniformLocation', 'VertexArrayObject'])],
    'draw with `<canvas context="webgpu">` (WebGPU), or 2D with a `<canvas>` and `useCanvas`'],
  [['OffscreenCanvasRenderingContext2D', 'CanvasGradient', 'CanvasPattern', 'TextMetrics', 'ImageBitmap', 'ImageBitmapRenderingContext', 'createImageBitmap'],
    'draw 2D through a `<canvas>` and its `useCanvas` handle'],
  [['Notification', 'NotificationEvent', 'PushManager', 'PushSubscription', 'PushSubscriptionOptions', 'PushMessageData', 'PushEvent', 'PushSubscriptionChangeEvent'],
    'notifications are Logic\'s: call `lx.*` from an action'],
  [['onerror', 'onunhandledrejection', 'onrejectionhandled', 'reportError'], 'a page\'s errors already reach the host; catch them where they happen'],
  [['Performance', 'PerformanceEntry', 'PerformanceMark', 'PerformanceMeasure', 'PerformanceObserver', 'PerformanceObserverEntryList', 'PerformanceResourceTiming', 'PerformanceServerTiming'],
    'time with `performance.now()`'],
  [['ReadableStream', 'ReadableStreamDefaultReader', 'ReadableStreamBYOBReader', 'WritableStream', 'TransformStream', 'TextEncoderStream', 'TextDecoderStream', 'CompressionStream', 'DecompressionStream'],
    'a fetch body arrives whole: read it with `arrayBuffer()`, `text()` or `json()`'],
  [['FileReader', 'FileReaderSync', 'FileList', 'FormData', 'FileSystemHandle', 'FileSystemFileHandle', 'FileSystemDirectoryHandle', 'FileSystemWritableFileStream', 'FileSystemSyncAccessHandle'],
    'read a file with `fetch` or `Blob` methods; picking, saving and uploading files are Logic\'s (`lx.*`)'],
];
