// The WebView bridge's `t` reads `LxAppMessages` from its own module; augmenting the package root
// narrows it.
import type {} from '@lingxia/logic';
import { t, type MessageKey } from '../../../lingxia-webview/src/bridge/i18n.js';

declare module '@lingxia/logic' {
  interface LxAppMessages { 'cart.count': { count: number } }
}

export const key: MessageKey = 'cart.count';
// @ts-expect-error not in the catalogue
export const noKey: MessageKey = 'cart.cuont';
export const text: string = t('cart.count', { count: 2 });
// @ts-expect-error `cart.count` needs its arguments
export const bare: string = t('cart.count');
