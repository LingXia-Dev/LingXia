export enum SurfacePosition {
  Center = 0,
  Bottom = 1,
  Left = 2,
  Right = 3,
  Top = 4
}

export interface SurfaceDimensions {
  screenWidthVp: number;
  screenHeightVp: number;
  widthVp: number;
  heightVp: number;
  leftVp: number;
  topVp: number;
  bottomInset: number;
  fullWidth: boolean;
  fullHeight: boolean;
}

export interface SurfaceLayoutConfig {
  id: string;
  appId: string;
  content: number;
  // Page content: the instance's webview tag, and the id its lifecycle
  // reports take. Empty for URL content.
  webTag: string;
  pageInstanceId: string;
  // URL content: the document to load. Empty for page content.
  url: string;
  kind: number;
  role: number;
  closeButton: boolean;
  dismissOnOutside: boolean;
  modal: boolean;
  position: SurfacePosition;
  measure: (width: number, height: number) => SurfaceDimensions;
  frame: SurfaceDimensions;
  // Ephemeral URL surfaces share ArkWeb’s incognito store.
  ephemeralWebData: boolean;
  browserTabId: string;
  // A child of the side panel, which places and shows it.
  inAside: boolean;
}
