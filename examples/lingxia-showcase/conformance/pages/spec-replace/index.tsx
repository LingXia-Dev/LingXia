import { useAction, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/logic';
import type { View } from './$types';

export const config = {
  title: { message: 'title.specReplace' },
  orientation: 'auto',
} satisfies PageConfig;

export function render({ data, actions }: View) {
  const localCount = useLocal(0);
  const bumpLogic = useAction(actions.bumpLogic);
  const replaceSelf = useAction(actions.replaceSelf);
  return (
    <page translate="no" data-testid="spec-replace" className="bg-canvas gap-4 p-6">
      <text data-testid="spec-replace-step">{data.step}</text>
      <text data-testid="spec-replace-inst">{String(data.inst)}</text>
      <text data-testid="spec-replace-logic-count">{String(data.logicCount)}</text>
      <text data-testid="spec-replace-local-count">{String(localCount.value)}</text>
      <button
        data-testid="spec-replace-bump-local"
        onClick={() => localCount.set(n => n + 1)}
        className="rounded-lg bg-surface-sunken px-4 py-2"
      >
        <text>Bump local</text>
      </button>
      <button
        data-testid="spec-replace-bump-logic"
        onClick={() => bumpLogic.run()}
        className="rounded-lg bg-surface-sunken px-4 py-2"
      >
        <text>Bump logic</text>
      </button>
      <button
        data-testid="spec-replace-go"
        onClick={() => replaceSelf.run({ step: 'replaced' })}
        className="rounded-lg bg-surface-sunken px-4 py-2"
      >
        <text>Replace self</text>
      </button>
    </page>
  );
}
