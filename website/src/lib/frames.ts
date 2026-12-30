// The recorded frames under assets/frames, by name. A missing one stops the build.
import type { ImageMetadata } from 'astro';

const files = import.meta.glob<{ default: ImageMetadata }>('../assets/frames/*.webp', { eager: true });

export function frame(name: string): ImageMetadata {
  const found = files[`../assets/frames/${name}.webp`];
  if (!found) throw new Error(`missing frame ${name}: see "Real frames" in website/README.md`);
  return found.default;
}
