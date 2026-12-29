import type { Child, RunChild } from '@lingxia/view';
import type { IconRef } from '@liulidesign/core/Icon';
import type { BlockAttributesOf, BlockProps, BlockSpec, InlineAtom } from './schema/types';

/** What a person did with a file. */
export type JinshuFileAction = 'open' | 'download';

/** Draws a custom block using the attributes in its definition. */
export type CustomBlockRenderer = (props: BlockProps<BlockSpec<any>>) => Child;

/** How the insert menus offer a custom block. */
export interface CustomBlockInsert<TSpec extends BlockSpec<any> = BlockSpec> {
  /** Its name in the menus, in the person's language. A search finds it by this and by `keywords`. */
  readonly label: string;
  /** @default 'template' */
  readonly icon?: IconRef;
  readonly keywords?: readonly string[];
  /** What a new one starts with; it must fit the block's `attributesSchema`. @default {} */
  readonly attributes?: Readonly<BlockAttributesOf<TSpec>>;
}

/** The renderer and optional menu and layout settings for a custom block. */
export interface CustomBlockView<TSpec extends BlockSpec<any> = BlockSpec> {
  readonly renderBlock: CustomBlockRenderer;
  /** Offers the block in the `/` menu and under `+`. Without it only the app and agents insert it. */
  readonly insert?: CustomBlockInsert<TSpec>;
  /** The most nodes one draws, so that a long document builds no more than its page takes. @default 48 */
  readonly maxNodes?: number;
}

/** Renderers for custom blocks by type (`x-scope-name`). The registry holds their definitions. */
export type CustomBlocks = Readonly<Record<string, CustomBlockRenderer | CustomBlockView>>;

/** Draws an inline atom in a run of text. */
export type InlineAtomRenderer = (props: { readonly atom: InlineAtom }) => RunChild;
