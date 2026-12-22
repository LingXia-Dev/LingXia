import type { QRCodeSize } from './QRCode';

export const qrCodeParts = { root: 'view', code: 'vector', logoFrame: 'view', logo: 'image' } as const;

/** A square tile, dark modules on light with the quiet zone inside it, in both themes. */
export const qrCodeRecipe = {
  root: {
    base: 'relative shrink-0 overflow-hidden rounded-control',
    size: { sm: 'size-24', md: 'size-40', lg: 'size-60' } satisfies Record<QRCodeSize, string>,
    /** No code: the value is too long for it. */
    empty: 'bg-text/6',
  },
  code: {
    base: 'size-full',
  },
  /** Centers the logo over the cleared center modules. */
  logoFrame: {
    base: 'absolute inset-0 items-center justify-center',
  },
  /** Centered in the cleared center modules, with a one-module quiet margin around it. */
  logo: {
    base: 'object-cover rounded-checkbox',
  },
} as const;
