/**
 * LingXia Web Runtime
 *
 * Injected into SPA HTML to handle:
 * - Bridge initialization for native communication
 * - Error UI rendering when page cannot be loaded
 */

export type {
  ActionFailure,
  BridgeConfig,
  CallOptions,
  ChannelCloseEvent,
  ChannelOptions,
  ChannelOpenOptions,
  BridgeErrorCode,
  DataSubscriber,
  ErrorInfo,
  LingXiaBridgeInterface,
  LxChannel,
  LxError,
  LxFailure,
  LxMethod,
  LxMethodParams,
  LxMethodResult,
  LxMethodStreamData,
  LxStream,
  NativeComponentMessage,
  NativeChannel,
  NativeStream,
  NotifyOptions,
  InvokeOptions,
  SignalOptions,
  StateInfo,
  StreamCallOptions,
  StreamOptions,
  StreamEventName,
} from './types';

export {
  LingXiaBridge,
  channel,
  initBridge,
  invoke,
  notify,
  stream,
} from './bridge';
export { isLxError } from './invocation';
export { getHost, subscribeHost, type LxHost } from './host';
export type { PlatformOS } from './types';
export { registerCatalogues, t, type CompiledCatalogues, type MessageKey } from './i18n';
export { getLanguage, subscribeLanguage } from './runtime-env';
export { holdBackHandler, holdLeaveGuard } from './leave-guard';
export type { LxLeaveHandler, LxLeaveReason, LxLeaveRequest } from './leave-guard';
export { renderErrorUI, renderPageFault, hasError, getErrorInfo } from './error';
export { boot, bootWhenReady } from './boot';

import { bootWhenReady } from './boot';

bootWhenReady();
