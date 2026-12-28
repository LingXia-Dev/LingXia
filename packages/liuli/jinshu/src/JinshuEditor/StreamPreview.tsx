/** What an agent is writing, where it will land, with Stop. */
import type { JSX, Local } from '@lingxia/view';
import { BlockBody, withSmall, type BlockRenderContext } from '../internal/Blocks';
import { ROOM, shapeOf } from '../internal/cost';
import { planRows } from '../internal/plan';
import { drawRows } from '../internal/Rows';
import type { JinshuBlock, Origin } from '../schema/types';
import type { AgentActivity } from '../source/types';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

export interface StreamSoFar {
  readonly streamId: string;
  readonly origin: Origin;
  /** Held outside a cell, which copies what it is set to: a finished block stays the same object and is not drawn again. */
  readonly blocks: readonly JinshuBlock[];
}

export interface StreamView {
  readonly held: { readonly current: StreamSoFar | null };
  /** Counts what arrives. */
  readonly tick: Local<number>;
}

export function StreamPreview({ stream, ctx, renderActivity }: {
  readonly stream: StreamView;
  readonly ctx: BlockRenderContext;
  readonly renderActivity: (act: AgentActivity) => JSX.Element;
}) {
  void stream.tick.value;
  const now = stream.held.current;
  if (!now) return null;
  // Beside the document it is written into.
  const plan = planRows(now.blocks.map(block => shapeOf(block, ctx.screen)), ctx.screen, { room: ROOM / 3 });
  return (
    <view className={e.stream.base}>
      {renderActivity({ id: now.streamId, origin: now.origin, kind: 'writing', blockIds: [], streamId: now.streamId })}
      {drawRows({
        items: now.blocks,
        isLong: plan.nodes > plan.room,
        sizes: plan,
        keyOf: block => block.id,
        renderRow: (block, index) => (
          <view key={block.id}>
            <BlockBody block={block} prevType={index > 0 ? now.blocks[index - 1].type : null} ctx={withSmall(ctx, plan.smallIn(index))} />
          </view>
        ),
      })}
    </view>
  );
}
