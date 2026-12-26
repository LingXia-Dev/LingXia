import { useEnv, useLocal, useWebView, type WebViewBlockedEvent, type WebViewErrorEvent, type WebViewLoadEvent, type WebViewMessageEvent } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import type { PageConfig } from '@lingxia/view';

export const config = { title: { message: 'title.specWebview' } } satisfies PageConfig;

type BootMsg = {
  kind?: string;
  epoch?: string;
  hash?: string;
  count?: number;
  seq?: number;
  error?: string;
  iframeHasLingxia?: boolean;
};

export function render() {
  const web = useWebView();
  const env = useEnv();
  const src = useLocal('public/embed/demo.html');
  const sheetOpen = useLocal(false);
  const dialogOpen = useLocal(false);
  const loadedTitle = useLocal('');
  const loadedUrl = useLocal('');
  const bootEpoch = useLocal('');
  const lastHash = useLocal('');
  const htmlTaps = useLocal(0);
  const fabTaps = useLocal(0);
  const origins = useLocal('');
  const iframeClean = useLocal('pending');
  const coalesced = useLocal('');
  const queued = useLocal('');
  const oversizeErr = useLocal('');
  const floodLast = useLocal(0);
  const blockedUrl = useLocal('');
  const lastErr = useLocal('');

  const onLoad = (ev: WebViewLoadEvent) => {
    loadedTitle.set(ev.title);
    loadedUrl.set(ev.url);
  };

  const onMessage = (ev: WebViewMessageEvent) => {
    origins.set(ev.origin);
    const d = (ev.data ?? {}) as BootMsg;
    if (d.kind === 'boot') {
      bootEpoch.set(d.epoch ?? '');
      lastHash.set(d.hash ?? '');
      iframeClean.set(d.iframeHasLingxia === false ? 'true' : 'false');
    } else if (d.kind === 'hash') {
      bootEpoch.set(d.epoch ?? '');
      lastHash.set(d.hash ?? '');
    } else if (d.kind === 'tap') {
      htmlTaps.set(d.count ?? 0);
      if (d.epoch) bootEpoch.set(d.epoch);
    } else if (d.kind === 'coalesce') {
      coalesced.set(coalesced.value ? `${coalesced.value},${d.seq}` : String(d.seq));
    } else if (d.kind === 'queued') {
      queued.set(queued.value ? `${queued.value},${d.seq}` : String(d.seq));
    } else if (d.kind === 'oversize') {
      oversizeErr.set(d.error ?? '');
    } else if (d.kind === 'flood') {
      floodLast.set(d.seq ?? 0);
    }
  };

  const onBlocked = (ev: WebViewBlockedEvent) => {
    blockedUrl.set(ev.url);
  };

  const onError = (ev: WebViewErrorEvent) => {
    lastErr.set(ev.error.reason ?? ev.error.code);
  };

  return (
    <page translate="no" data-testid="spec-webview" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <view className="gap-3 p-3">
            <view className="relative h-48 rounded-2xl overflow-hidden border border-line">
              <webview
                webView={web}
                data-testid="spec-webview-frame"
                src={src.value}
                aria-label="Embedded demo document"
                onLoad={onLoad}
                onMessage={onMessage}
                onBlocked={onBlocked}
                onError={onError}
                className="w-full h-full rounded-2xl"
              />
              <button
                data-testid="spec-webview-fab"
                aria-label="Overlay action"
                onClick={() => fabTaps.set(fabTaps.value + 1)}
                className="absolute right-3 bottom-3 px-3 py-2 rounded-xl bg-danger-solid items-center justify-center"
              >
                <text className="text-xs font-semibold text-on-danger-solid">{`FAB ${fabTaps.value}`}</text>
              </button>
            </view>

            <view className="flex-row flex-wrap gap-2">
              <Button variant="primary" data-testid="wv-btn-hash" size="sm" onClick={() => src.set('public/embed/demo.html#section-2')} label="Hash" />
              <Button variant="primary" data-testid="wv-btn-coalesce" size="sm" onClick={() => src.set('public/embed/demo.html#coalesce')} label="Coalesce" />
              <Button variant="primary" data-testid="wv-btn-queue" size="sm" onClick={() => src.set('public/embed/demo.html#queue')} label="Queue" />
              <Button variant="primary" data-testid="wv-btn-oversize" size="sm" onClick={() => src.set('public/embed/demo.html#oversize')} label="Oversize" />
              <Button variant="primary" data-testid="wv-btn-overflow" size="sm" onClick={() => src.set('public/embed/demo.html#overflow')} label="Overflow" />
              <Button variant="primary" data-testid="wv-btn-block" size="sm" onClick={() => src.set('public/embed/demo.html#block-nav')} label="Block" />
              <Button variant="primary" data-testid="wv-btn-bad-src" size="sm" onClick={() => src.set('tel:10086')} label="BadSrc" />
              <Button variant="primary" data-testid="wv-btn-ungranted" size="sm" onClick={() => src.set('https://intranet/page')} label="Ungranted" />
              <Button variant="primary" data-testid="wv-btn-reset" size="sm" onClick={() => src.set('public/embed/demo.html')} label="Reset" />
              <Button variant="primary" data-testid="wv-btn-reload" size="sm" onClick={() => web.reload()} label="Reload" />
              <Button variant="primary" data-testid="wv-btn-sheet" size="sm" onClick={() => sheetOpen.set(true)} label="Sheet" />
              <Button variant="primary" data-testid="wv-btn-dialog" size="sm" onClick={() => dialogOpen.set(true)} label="Dialog" />
            </view>

            <text data-testid="wv-state-load">{`title=${loadedTitle.value}|origin=${origins.value}|iframeClean=${iframeClean.value}`}</text>
            <text data-testid="wv-state-epoch">{`epoch=${bootEpoch.value}|hash=${lastHash.value}|sheet=${sheetOpen.value}`}</text>
            <text data-testid="wv-state-taps">{`html=${htmlTaps.value}|fab=${fabTaps.value}`}</text>
            <text data-testid="wv-state-msg">{`coalesced=${coalesced.value}|queued=${queued.value}|oversize=${oversizeErr.value}|flood=${floodLast.value}`}</text>
            <text data-testid="wv-state-inset">{`safe=${env.safeArea.top},${env.safeArea.bottom}`}</text>
            <text data-testid="wv-state-status">{`status=${web.status}|loading=${web.loading}|host=${web.host}|error=${web.error?.code ?? ''}`}</text>
            <text data-testid="wv-state-err">{`blocked=${blockedUrl.value}|err=${lastErr.value}`}</text>

            <dialog
              bind={sheetOpen}
              closedBy="any"
              aria-label="Expanded embedded sheet"
              data-testid="wv-sheet"
              className="mt-auto mb-0 mx-0 w-full h-[70%] rounded-t-2xl bg-surface overflow-hidden"
            >
              <view className="flex-row items-center justify-between px-4 py-2 border-b border-line">
                <text className="text-sm font-semibold">{web.title || 'Embed Demo'}</text>
                <Button variant="primary" data-testid="wv-sheet-close" size="sm" onClick={() => sheetOpen.set(false)} label="Close sheet" />
              </view>
              <webview
                webView={web}
                data-testid="spec-webview-sheet-frame"
                aria-label="Embedded demo document"
                className="w-full grow"
              />
            </dialog>

            <dialog
              bind={dialogOpen}
              aria-label="Modal over WebView"
              data-testid="wv-modal"
              className="p-4 rounded-2xl bg-surface gap-3 w-64"
            >
              <text className="text-sm font-semibold">Modal covering WebView</text>
              <Button variant="primary" data-testid="wv-modal-close" size="sm" onClick={() => dialogOpen.set(false)} label="Close modal" />
            </dialog>
          </view>
        </view>
      </scroll>
    </page>
  );
}
