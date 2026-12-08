import type { Child, RunChild } from '@lingxia/view';
import type { BlockProps, InlineAtom } from './schema/types';

/** Draws a custom block type registered with `defineBlock`. */
export type CustomBlockRenderer = (props: BlockProps<any>) => Child;

/** Draws a custom inline atom in a run of text. */
export type InlineAtomRenderer = (props: { readonly atom: InlineAtom }) => RunChild;
