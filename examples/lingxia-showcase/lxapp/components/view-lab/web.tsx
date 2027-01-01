import { useLocal, useWebView, type Local } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';

// A packaged HTML document shared between an inline card and a 70%-height `<dialog>` sheet without reloading.
export function WebViewDemo() {
  const web = useWebView();
  const hash = useLocal('');
  const ackHash = useLocal('');
  const sheet = useLocal(false);
  const taps = useLocal(0);
  const t = useSay();
  return (
    <>
      <view className="relative h-36 rounded-xl overflow-hidden border border-line">
        <webview
          webView={web}
          data-testid="lab-webview-frame"
          src={`public/embed/demo.html${hash.value}`}
          aria-label={t(labels.demoPage)}
          onMessage={ev => {
            const msg = ev.data as { kind?: string; count?: number; hash?: string } | null;
            if (msg?.kind === 'tap' && typeof msg.count === 'number') taps.set(msg.count);
            else if (msg?.kind === 'hash' && typeof msg.hash === 'string') ackHash.set(msg.hash);
          }}
          className="w-full h-full rounded-xl"
        />
        <button
          data-testid="lab-webview-expand"
          aria-label={t(labels.expandWeb)}
          onClick={() => sheet.set(true)}
          className="absolute top-2.5 right-2.5 w-9 h-9 rounded-full bg-media text-on-media items-center justify-center"
        >
          <vector viewBox={[0, 0, 24, 24]} paths={['M8 3H5a2 2 0 0 0-2 2v3', 'M21 8V5a2 2 0 0 0-2-2h-3', 'M3 16v3a2 2 0 0 0 2 2h3', 'M16 21h3a2 2 0 0 0 2-2v-3'].map(d => ({ d, fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }))} className="shrink-0 w-4 h-4 text-on-media" />
        </button>
      </view>
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-webview-hash" size="sm" onClick={() => hash.set(hash.value === '#part-2' ? '#part-1' : '#part-2')} label={hash.value === '#part-2' ? '#part-1' : '#part-2'} />
        <Readout data-testid="lab-webview-state" state={`title=${web.title} hash=${ackHash.value} taps=${taps.value} sheet=${sheet.value}`}>
          {`${web.status === 'done' ? web.title : web.status}${ackHash.value ? ` · ${ackHash.value}` : ''} · taps=${taps.value}`}
        </Readout>
      </view>
      <dialog
        bind={sheet}
        closedBy="any"
        aria-label={t(labels.demoSheet)}
        data-testid="lab-webview-sheet"
        className="mt-auto mb-0 mx-0 w-full h-[70%] rounded-t-2xl bg-surface overflow-hidden"
      >
        <view className="flex-row items-center justify-between px-4 py-2.5 border-b border-line">
          <text translate="no" className="text-sm font-semibold">{web.title || 'Embed Demo'}</text>
          <Button data-testid="lab-webview-sheet-close" size="sm" variant="secondary" onClick={() => sheet.set(false)} label={t(labels.close)} />
        </view>
        <webview
          webView={web}
          data-testid="lab-webview-sheet-frame"
          aria-label={t(labels.demoPage)}
          className="w-full grow"
        />
      </dialog>
    </>
  );
}

type Pin = { x: number; y: number; moves: number; end?: 'done' | 'canceled' };
const pinText = (pin: Pin | null) => (pin ? `${pin.x},${pin.y} moves=${pin.moves}${pin.end ? ` ${pin.end}` : ''}` : 'none');

// The same page twice, which cannot scroll: a drag on the first passes to the screen, the second
// keeps every drag that starts on it and moves its pin.
export function WebDragsDemo() {
  const plainWeb = useWebView();
  const ownWeb = useWebView();
  const plain = useLocal<Pin | null>(null);
  const own = useLocal<Pin | null>(null);
  const loaded = useLocal(0);
  const src = 'public/embed/pin.html';
  const t = useSay();
  const take = (into: Local<Pin | null>) => (ev: { data: unknown }) => {
    const msg = ev.data as Partial<Pin> & { kind?: string } | null;
    if (msg?.kind === 'pin' && typeof msg.x === 'number' && typeof msg.y === 'number')
      into.set({ x: msg.x, y: msg.y, moves: msg.moves ?? 0, end: msg.end === 'done' || msg.end === 'canceled' ? msg.end : undefined });
  };
  return (
    <>
      <text className="text-xs text-muted">{t(labels.webPlain)}</text>
      <webview webView={plainWeb} data-testid="lab-web-drags-plain" src={src} aria-label={t(labels.webPlain)}
        onMessage={take(plain)} onLoad={() => loaded.set(loaded.value + 1)} className="w-full h-28 rounded-xl border border-line" />
      <text className="text-xs text-muted">{t(labels.webOwn)}</text>
      <webview webView={ownWeb} data-testid="lab-web-drags-own" src={src} aria-label={t(labels.webOwn)} handlesDrags
        onMessage={take(own)} onLoad={() => loaded.set(loaded.value + 1)} className="w-full h-28 rounded-xl border border-line" />
      <view className="flex-row items-center gap-3">
        <Button data-testid="lab-web-drags-reset" size="sm" variant="secondary" onClick={() => { plain.set(null); own.set(null); }} label={t(labels.reset)} />
        <Readout data-testid="lab-web-drags-state" state={`loaded=${loaded.value} plain=${pinText(plain.value)} own=${pinText(own.value)}`}>
          {t(readouts.pins(plain.value ? `${plain.value.x}, ${plain.value.y}` : '-', own.value ? `${own.value.x}, ${own.value.y}` : '-'))}
        </Readout>
      </view>
    </>
  );
}

// A page with no hash and no script for its theme: only `prefers-color-scheme`, which the web
// view takes from the View page's appearance. It reports what it reads, and each change.
export function WebSchemeDemo() {
  const web = useWebView();
  const read = useLocal<{ scheme: string; changes: number; background: string } | null>(null);
  const loads = useLocal(0);
  const t = useSay();
  return (
    <>
      <webview webView={web} data-testid="lab-web-scheme-frame" src="public/embed/scheme.html" aria-label={t(labels.webSchemeFrame)}
        onLoad={() => loads.set(loads.value + 1)}
        onMessage={(ev) => {
          const msg = ev.data as { kind?: string; scheme?: string; changes?: number; background?: string } | null;
          if (msg?.kind === 'scheme') read.set({ scheme: msg.scheme ?? '', changes: msg.changes ?? 0, background: msg.background ?? '' });
        }}
        className="w-full h-20 rounded-xl border border-line" />
      <Readout data-testid="lab-web-scheme-state"
        state={`loads=${loads.value} scheme=${read.value?.scheme ?? 'none'} changes=${read.value?.changes ?? 0} background=${read.value?.background ?? ''}`}>
        {t(readouts.scheme(read.value?.scheme ?? '-', read.value?.changes ?? 0))}
      </Readout>
    </>
  );
}

// A web page in a box that scales: in motion and while small it draws as its picture, which
// scales with the box; at full size the live page returns.
export function WebMotionDemo() {
  const web = useWebView();
  const faded = useLocal(false);
  const loads = useLocal(0);
  const t = useSay();
  return (
    <>
      <Button variant="primary" data-testid="lab-web-motion-toggle" size="sm" onClick={() => faded.set(!faded.value)} label={t(faded.value ? labels.show : labels.fade)} />
      <view data-testid="lab-web-motion-box" className={`w-full h-32 transition-opacity duration-700 ${faded.value ? 'opacity-40' : 'opacity-100'}`}>
        <webview webView={web} data-testid="lab-web-motion-frame" src="public/embed/motion.html" aria-label={t(labels.webMotionFrame)}
          onLoad={() => loads.set(loads.value + 1)} className="w-full h-full rounded-xl" />
      </view>
      <Readout data-testid="lab-web-motion-state" state={`loads=${loads.value} faded=${faded.value}`} />
    </>
  );
}

// A page taller than its box: a drag inside scrolls it to its edge; the next drag belongs to the screen.
export function WebScrollDemo() {
  const web = useWebView();
  const at = useLocal<{ top: number; end: boolean } | null>(null);
  const loads = useLocal(0);
  const t = useSay();
  return (
    <>
      <webview webView={web} data-testid="lab-web-scroll-frame" src="public/embed/scroll.html" aria-label={t(labels.webScrollFrame)}
        onLoad={() => loads.set(loads.value + 1)}
        onMessage={(ev) => {
          const msg = ev.data as { kind?: string; top?: number; end?: boolean } | null;
          if (msg?.kind === 'scroll' && typeof msg.top === 'number') at.set({ top: msg.top, end: msg.end === true });
        }}
        className="w-full h-40 rounded-xl border border-line" />
      <Readout data-testid="lab-web-scroll-state" state={`loads=${loads.value} top=${at.value?.top ?? -1} end=${at.value?.end === true}`}>
        {t(readouts.scrolled(at.value?.top ?? 0, at.value?.end === true))}
      </Readout>
    </>
  );
}

export const webDemos = {
  webview: WebViewDemo,
  webScheme: WebSchemeDemo,
  webScroll: WebScrollDemo,
  webDrags: WebDragsDemo,
  webMotion: WebMotionDemo,
};
