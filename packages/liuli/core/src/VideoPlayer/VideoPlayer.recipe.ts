import type { VideoPlayerVariant } from './VideoPlayer';

export const videoPlayerParts = {
  root: 'view',
  frame: 'view',
  video: 'video',
  controls: 'view',
  captions: 'view',
  captionText: 'text',
  surface: 'button',
  center: 'view',
  start: 'button',
  chrome: 'view',
  bar: 'view',
  scrubber: 'slider',
  button: 'button',
  time: 'text',
  live: 'text',
  menu: 'view',
  chip: 'button',
  fullscreen: 'dialog',
} as const;

/**
 * The picture fills its frame; the video backs itself in black where the picture leaves room. Under
 * the bar the video rounds itself, so the frame clips nothing and costs no layer.
 */
export const videoPlayerRecipe = {
  root: {
    variant: { overlay: 'relative overflow-hidden rounded-container', bar: 'gap-1' } satisfies Record<VideoPlayerVariant, string>,
  },
  frame: {
    base: 'relative',
  },
  video: {
    base: 'w-full',
    bar: 'rounded-container',
  },
  captions: {
    base: 'absolute inset-x-3 items-center',
    overlay: 'bottom-14',
    bar: 'bottom-3',
  },
  captionText: {
    base: 'max-w-full bg-media/75 text-on-media px-2.5 py-1 rounded-segment text-footnote text-center break-words',
  },
} as const;
