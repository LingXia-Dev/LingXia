import {
  cx,
  errorText,
  useId,
  useLocal,
  useWebView,
  type Child,
  type WebView as WebSession,
  type WebViewBlockedEvent,
  type WebViewError,
  type WebViewErrorEvent,
  type WebViewLoadEvent,
  type WebViewMessageEvent,
} from '@lingxia/view';
import { Button } from '../Button/Button';
import type { DialogClosedBy } from '../Dialog/Dialog';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { webViewRecipe as r } from './WebView.recipe';
import { dataOf } from '../internal/data';

export type WebViewExpand = 'sheet' | 'full';

export type WebViewExpansion =
  | {
      /** Stays inline. @default 'none' */
      expand?: 'none';
      expandLabel?: never;
      closeLabel?: never;
      open?: never;
      onOpenChange?: never;
      closedBy?: never;
      actions?: never;
    }
  | {
      /** Adds an expand button over the frame that opens the same live document in a 70% `'sheet'` or a `'full'` dialog without reloading. */
      expand: WebViewExpand;
      /** The expand button's name: "Expand map". */
      expandLabel: string;
      /** The close button's name in the expanded header: "Close map". */
      closeLabel: string;
      /** Whether the expanded sheet or dialog is open; unset, the expand and close buttons own it. */
      open?: boolean;
      onOpenChange?: (open: boolean) => void;
      /** Which requests close the expanded sheet or dialog (`'any'` includes a backdrop tap). @default 'any' */
      closedBy?: DialogClosedBy;
      /** Footer inside the expanded sheet or dialog, such as a confirmation bar under a map. */
      actions?: Child;
    };

export type WebViewProps = WebViewExpansion & {
  /** Address or packaged path of the document. Optional when another `<webview>` already gave the same `webView` a source. */
  src?: string;
  /** Shared `useWebView` handle; when omitted, `WebView` creates its own so expanding still keeps one live document. */
  webView?: WebSession;
  /** What the embedded page shows, its accessible name and expanded heading. */
  label: string;
  /** Runs when a top-level document finishes loading. */
  onLoad?: (event: WebViewLoadEvent) => void;
  /** Runs when the page calls `window.lingxia.postMessage`. */
  onMessage?: (message: WebViewMessageEvent) => void;
  /** Runs when the host blocks an off-origin or disallowed navigation. */
  onBlocked?: (event: WebViewBlockedEvent) => void;
  /** Runs when loading fails or a queued message is dropped. A failed load also shows in the frame; see `failure`. */
  onError?: (event: WebViewErrorEvent) => void;
  /** Shown over the empty box of a document that failed, in place of the reason and its "Try again"; `null` leaves the box empty. */
  failure?: Child;
  /** Classes for the inline frame, such as its height or aspect ratio. */
  className?: string;
  /** On the inline `<webview>`; the expand button takes `<id>-expand` and the expanded dialog `<id>-sheet`. */
  'data-testid'?: string;
};

/** Whether a second time can help: the load may succeed, or the person still wants the other app. */
const canHelp = (error: WebViewError) =>
  error.code === 'E_NETWORK' || error.reason === 'webviewCrashed' || error.reason === 'sourceOpensApp';

/**
 * An embedded web document inside a framed container, with optional expansion into a 70% bottom
 * sheet or full-screen dialog that reuses the same live document without reloading.
 */
export function WebView({
  src,
  webView: web,
  label,
  expand = 'none',
  expandLabel,
  closeLabel,
  open,
  onOpenChange,
  closedBy = 'any',
  actions,
  onLoad,
  onMessage,
  onBlocked,
  onError,
  failure,
  className,
  'data-testid': testId, ...attributes
}: WebViewProps) {
  const fallback = useWebView();
  const session = web ?? fallback;
  const localOpen = useLocal(false);
  const controlled = open !== undefined;
  const shown = expand !== 'none' && (controlled ? open : localOpen.value);
  const setOpen = (next: boolean) => {
    if (!controlled) localOpen.set(next);
    onOpenChange?.(next);
  };
  const expandable = expand !== 'none';
  const panelMode = expand === 'full' ? 'full' : 'sheet';
  // The box of a failed document is empty, so the frame that shows it says why.
  const emptyBox = session.status === 'failed' && (failure !== undefined ? failure : (
    <view role="alert" data-testid={testId && `${testId}-error`} className={r.failure.base}>
      <text className={r.failureText.base}>{errorText(session.error)}</text>
      {canHelp(session.error) && (
        <Button label={liuliText('@liuli.tryAgain')} size="sm" clickAction={() => session.reload()} data-testid={testId && `${testId}-retry`} />
      )}
    </view>
  ));

  return (
    <view className={cx(r.root.base, className)}>
      <webview
        webView={session}
        src={src}
        aria-label={label}
        onLoad={onLoad}
        onMessage={onMessage}
        onBlocked={onBlocked}
        onError={onError}
        data-testid={testId} {...dataOf(attributes)}
        className={r.webview.base}
      />
      {!shown && emptyBox}
      {expandable && !shown && (
        <button
          aria-label={expandLabel}
          onClick={() => setOpen(true)}
          data-testid={testId && `${testId}-expand`}
          className={r.expand.base}
        >
          <Glyph name="expand" className={r.expandIcon.base} />
        </button>
      )}
      {shown && (
        <dialog
          open
          closedBy={closedBy}
          onOpenChange={() => setOpen(false)}
          aria-label={label}
          data-testid={testId && `${testId}-sheet`}
          className={cx(r.panel.base, r.panel.mode[panelMode])}
        >
          <view className={r.header.base}>
            <text role="heading" aria-level={2} className={r.title.base}>{session.title || label}</text>
            <button
              aria-label={closeLabel}
              onClick={() => setOpen(false)}
              data-testid={testId && `${testId}-close`}
              className={r.close.base}
            >
              <Glyph name="close" className={r.closeIcon.base} />
            </button>
          </view>
          <view className={r.stage.base}>
            <webview
              webView={session}
              aria-label={label}
              data-testid={testId && `${testId}-expanded`}
              className={r.webview.base}
            />
            {emptyBox}
          </view>
          {actions !== undefined && <view className={r.footer.base}>{actions}</view>}
        </dialog>
      )}
    </view>
  );
}
