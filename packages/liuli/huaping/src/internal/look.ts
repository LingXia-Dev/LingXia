import { useEnv, useRef } from '@lingxia/view';
import { DEFAULT_FONTS, type HuapingFonts, type Look } from '../draw/marks';
import { noteDates } from '../draw/note';
import { ShapeCache } from '../draw/shape';
import { PAPER } from '../schema/defaults';
import { huapingText } from '../i18n/text';
import type { Drawing } from '../schema/types';

const word = (type: string) => huapingText('@huaping.element', { type });

/** What the drawing is painted with; the same object until something in it changes. */
export function useLook(drawing: Drawing | null, fonts: HuapingFonts | undefined): { readonly look: Look; readonly shapes: ShapeCache } {
  const env = useEnv();
  const { appearance, language, timeZone } = env;
  const paper = drawing?.appState.viewBackgroundColor ?? PAPER;
  const files = drawing?.files ?? {};
  const all = { ...DEFAULT_FONTS, ...fonts };
  const key = [appearance, language, timeZone, paper, all.hand, all.sans, all.code].join('|');
  const kept = useRef<{ key: string; files: Look['files']; look: Look } | null>(null);
  const shapes = useRef<ShapeCache | null>(null);
  shapes.current ??= new ShapeCache();
  if (drawing && shapes.current.size > drawing.elements.length * 2 + 200) shapes.current.prune(new Set(drawing.elements.map(({ id }) => id)));
  if (kept.current?.key !== key || (kept.current.files !== files && drawing)) {
    const look: Look = { isDark: appearance === 'dark', paper, fonts: all, files, noteDate: noteDates(language, timeZone), words: { frame: word('frame'), magicframe: word('magicframe'), embeddable: word('embeddable'), iframe: word('iframe'), image: word('image') } };
    kept.current = { key, files, look };
  }
  return { look: kept.current!.look, shapes: shapes.current };
}
