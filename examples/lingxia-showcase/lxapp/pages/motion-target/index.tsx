import { t } from '@lingxia/view';
import '../../theme/index.css';
import { Page, Section } from '../../shared/ui';
import { useSay } from '../../shared/view-lab/demo';
import { labels } from '../../shared/view-lab/text';

// The page the Motion group pushes to show a page transition.
export function render() {
  const t = useSay();
  return (
    <Page title={t('title.motionTarget')} testId="motion-target">
      <Section title="Motion target">
        <view className="p-4 rounded-xl bg-accent-soft border border-line gap-2">
          <view className="w-16 h-2 rounded-full bg-accent-solid" />
          <text data-testid="motion-target-body" className="text-sm text-text">{t(labels.targetBody)}</text>
        </view>
      </Section>
    </Page>
  );
}
