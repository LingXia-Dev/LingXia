import '../../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.specBreak' },
  orientation: 'auto',
} satisfies PageConfig;

export function render({ data, actions }: View) {
  if (data.broken) throw new Error('spec-break: this update fails on purpose');
  return (
    <page translate="no" data-testid="spec-break" className="bg-canvas items-center justify-center gap-4 p-6">
      <text data-testid="spec-break-shown" className="text-sm text-muted">Shown before the update</text>
      <Button variant="primary" data-testid="spec-break-go" onClick={() => actions.breakView()} label="Break the next update" />
    </page>
  );
}
