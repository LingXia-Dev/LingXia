import '../../../theme/index.css';
import { Section } from '@liulidesign/core/Section';
import { LabPage, useSay } from '../../../components/view-lab/demo';
import { labels } from '../../../components/view-lab/text';

// The page the Motion group pushes to show a page transition.
export function render() {
  const t = useSay();
  return (
    <LabPage title={t('title.motionTarget')} testId="motion-target">
      <Section title={t(labels.motionTarget)}>
        <view className="p-4 rounded-xl bg-accent-soft border border-line gap-2">
          <view className="w-16 h-2 rounded-full bg-accent-solid" />
          <text data-testid="motion-target-body" className="text-sm text-text">{t(labels.targetBody)}</text>
        </view>
      </Section>
    </LabPage>
  );
}
