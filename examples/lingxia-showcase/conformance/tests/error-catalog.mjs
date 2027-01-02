// Owners are repository-relative executable tests. Normalization/envelope
// coverage does not imply that every native business failure was induced.
export const families = [
  {
    family: 'LxErrorCode', layer: 'normalization',
    owner: 'packages/lingxia-logic/tests/error-runtime.mjs',
    codes: ['E_ABORT', 'E_ALREADY_EXISTS', 'E_INTERNAL', 'E_INVALID_ARG', 'E_INVALID_DATA',
      'E_INVALID_STATE', 'E_IO', 'E_NETWORK', 'E_NOT_FOUND', 'E_NOT_SUPPORTED',
      'E_PERMISSION_DENIED', 'E_QUOTA', 'E_TIMEOUT'],
    remaining: 'Native production of every code needs individual API, permission, network, and host-version fixtures.',
  },
  {
    family: 'LxErrorReason', layer: 'normalization',
    owner: 'crates/lingxia-logic/src/i18n.rs',
    codes: ['noAppForUrl', 'cameraPermissionDenied', 'locationPermissionDenied',
      'microphonePermissionDenied', 'photosPermissionDenied', 'storagePermissionDenied',
      'clipboardPermissionDenied', 'locationServicesDisabled',
      'networkUnavailable', 'serverErrorStatus', 'connectionFailed', 'connectionClosed', 'deviceUnsupported',
      'hostUpgradeRequired', 'wifiSystemError', 'wifiPasswordWrong', 'wifiTimedOut', 'wifiUnsupported',
      'wifiPermissionDenied', 'wifiDisabled',
      'wifiNetworkNotFound', 'placementUnsupported', 'appOpenInOtherRole', 'rootSurfaceLocked', 'surfaceClosed',
      'appUnderMaintenance',
      'appSuspended', 'notControlApp', 'tabAlreadyOpen', 'stackFull', 'appClosed', 'pageUnloaded',
      'tabBarNotDeclared', 'directoryNotEmpty', 'appIncompatible', 'appNotInstalled', 'audioFormatUnsupported',
      'audioOutputUnsupported', 'audioDisposed', 'audioInterrupted', 'audioNotLoaded',
      'microphoneInUse', 'appHidden',
      'sourceInvalid', 'sourceNotGranted', 'sourceIsDownload', 'sourceOpensApp', 'videoFormatUnsupported', 'videoDecodeFailed', 'videoDecoderMissing', 'videoPlayerMissing', 'videoSeekUnsupported', 'videoSessionLimit',
      'imageTooLarge', 'imageFormatUnsupported', 'imageDecodeFailed', 'webviewCrashed', 'webviewUnsupported', 'messageBacklogFull',
      'storageQuotaExceeded',
      'storageFull',
      'elementNotFound', 'automationWaitTimedOut',
      'evalTimedOut', 'webviewNotReady', 'ambiguousTarget', 'staleTarget', 'desktopUnavailable',
      'pageNotFound', 'hostRunRequired', 'accessRevoked', 'fileReadOnly', 'fileTooLarge',
      'handleForgotten', 'pickerOpen'],
    remaining: 'The table maps business codes to reasons; placement, takedown, package-compatibility, audio and most business failures are not induced on a device here.',
  },
  {
    family: 'BRIDGE_*', layer: 'error-envelope',
    owner: 'packages/lingxia-webview/tests/bridge/test-channel-errors.mjs',
    codes: ['BRIDGE_NOT_READY',
      'BRIDGE_PROTOCOL_MISMATCH', 'BRIDGE_HANDSHAKE_FAILED', 'BRIDGE_MALFORMED_MESSAGE',
      'BRIDGE_METHOD_NOT_FOUND', 'BRIDGE_TOPIC_NOT_FOUND', 'BRIDGE_CAPABILITY_DENIED',
      'BRIDGE_OUTBOX_FULL', 'BRIDGE_STREAM_OVERFLOW',
      'BRIDGE_STREAM_CLOSED', 'BRIDGE_MESSAGE_TOO_LARGE'],
    remaining: 'Error-envelope tests inject rejected acknowledgements; overflow and handshake failure origins are not exhaustively induced here.',
  },
];

// Stronger real-device contracts are listed separately from code handling.
export const runtimeOwners = [
  { code: 'E_INVALID_STATE', id: 'PULL-001', file: 'packages/lingxia-test/showcase/pages/pull-to-refresh.test.ts' },
  { code: 'BRIDGE_STREAM_CLOSED', id: 'CHANNEL-ERROR-001', file: 'packages/lingxia-test/showcase/pages/channel.test.ts' },
  { code: 'BRIDGE_TOPIC_NOT_FOUND', id: 'CHANNEL-ERROR-001', file: 'packages/lingxia-test/showcase/pages/channel.test.ts' },
];
