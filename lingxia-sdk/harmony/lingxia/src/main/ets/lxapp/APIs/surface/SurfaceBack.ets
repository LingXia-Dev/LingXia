import { gpuPageCloseRequest, onLxappEvent, UiEventType } from 'liblingxia.so';
import { GpuPages } from '../../../view/GpuPages';
import type { SurfaceLayoutConfig } from './SurfaceModel';

const CONTENT_PAGE = 0;

/**
 * Back in the surface: its page's open dialog takes it, then the page, and `close` ends a web
 * document. False when the surface stays and the app goes to the background instead.
 */
export function backInSurface(layout: SurfaceLayoutConfig, close: () => void): boolean {
  if (layout.content !== CONTENT_PAGE) {
    close();
    return true;
  }
  const page = GpuPages.byWebTag(layout.webTag);
  if (page !== undefined && gpuPageCloseRequest(page.token)) {
    return true;
  }
  return onLxappEvent(layout.appId, UiEventType.BackPress, layout.id);
}
