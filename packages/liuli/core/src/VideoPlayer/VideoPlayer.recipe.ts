import type { VideoPlayerVariant } from './VideoPlayer';

export const videoPlayerParts = {
  root: 'view',
  frame: 'view',
  video: 'video',
  controls: 'view',
  captions: 'view',
  captionText: 'text',
} as const;

/** The picture fills its frame; the video backs itself in black where the picture leaves room. */
export const videoPlayerRecipe = {
  root: {
    variant: { overlay: 'relative overflow-hidden rounded-container', bar: 'gap-1' } satisfies Record<VideoPlayerVariant, string>,
  },
  frame: {
    base: 'relative overflow-hidden rounded-container',
  },
  video: {
    base: 'w-full',
  },
  captions: {
    base: 'absolute inset-x-3 items-center',
    overlay: 'bottom-14',
    bar: 'bottom-3',
  },
  captionText: {
    base: 'bg-media/75 text-on-media px-2.5 py-1 rounded-segment text-footnote text-center',
  },
} as const;
