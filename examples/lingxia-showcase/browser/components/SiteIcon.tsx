import { hueFor } from '@liulidesign/core/hue';

const HUE_FILL = ['', 'bg-hue-1-soft', 'bg-hue-2-soft', 'bg-hue-3-soft', 'bg-hue-4-soft', 'bg-hue-5-soft', 'bg-hue-6-soft', 'bg-hue-7-soft', 'bg-hue-8-soft'];

/** A site's cached icon (an `lx://` URI), else its monogram on its hue, drawn as an Avatar's rounded tile. */
export function SiteIcon({ host, icon, size = 'md' }: { host: string; icon?: string; size?: 'sm' | 'md' }) {
  const frame = size === 'sm' ? 'size-6 rounded-checkbox' : 'size-8 rounded-segment';
  if (icon) return <image src={icon} alt="" aria-hidden className={`shrink-0 ${frame}`} />;
  return (
    <view aria-hidden className={`shrink-0 items-center justify-center ${frame} ${siteHueFill(host)}`}>
      <text className={`${size === 'sm' ? 'text-caption' : 'text-footnote'} font-semibold text-text`}>{siteMonogram(host)}</text>
    </view>
  );
}

// The site's own name, not a subdomain: cn.bing.com shows B.
// An IP address has no site label to take; it starts with its own first digit.
function siteName(host: string): string {
  return /^[\d.]+$|:/.test(host) ? host : host.split('.').slice(-2)[0] ?? host;
}

export function siteMonogram(host: string): string {
  return (siteName(host).match(/[\p{L}\p{N}]/u)?.[0] ?? '?').toUpperCase();
}

export function siteHueFill(host: string): string {
  return HUE_FILL[hueFor(siteName(host))];
}
