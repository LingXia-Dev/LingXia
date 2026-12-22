import { t } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import type { View } from './$types';

export function render(_: View) {
  return (
    <page title={t('home.title')} className="p-4 gap-4">
      <text data-testid="home-title" role="heading" aria-level={1} className="text-display font-semibold tracking-tight text-text">
        {t('home.heading')}
      </text>
      <Banner tone="info" title={t('home.noLogicTitle')} description={t('home.noLogic')} />
    </page>
  );
}
