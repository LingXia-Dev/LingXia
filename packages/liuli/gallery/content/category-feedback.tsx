// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as BadgeSpecimen } from '../../core/src/Badge/Badge.examples';
import { Specimen as ProgressSpecimen } from '../../core/src/Progress/Progress.examples';
import { Specimen as BannerSpecimen } from '../../core/src/Banner/Banner.examples';
import { Specimen as EmptyStateSpecimen } from '../../core/src/EmptyState/EmptyState.examples';
import { Specimen as SkeletonSpecimen } from '../../core/src/Skeleton/Skeleton.examples';
import { Specimen as ToastSpecimen } from '../../core/src/Toast/Toast.examples';
import { Specimen as StatusDotSpecimen } from '../../core/src/StatusDot/StatusDot.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.feedback.lead")}</text>
      <Category title={t("count.components", { count: 7 })}>
        <Tile
          name={"Badge"}
          tagline={doc("Badge.tagline", "A status label")}
          page={"badge"}
          onSelect={onSelect}
          testId={"open-badge"}
        >
          <BadgeSpecimen />
        </Tile>
        <Tile
          name={"Progress"}
          tagline={doc("Progress.tagline", "Progress, or a wait")}
          page={"progress"}
          onSelect={onSelect}
          testId={"open-progress"}
        >
          <ProgressSpecimen />
        </Tile>
        <Tile
          name={"Banner"}
          tagline={doc("Banner.tagline", "Stays until fixed")}
          page={"banner"}
          onSelect={onSelect}
          testId={"open-banner"}
        >
          <BannerSpecimen />
        </Tile>
        <Tile
          name={"EmptyState"}
          tagline={doc("EmptyState.tagline", "Nothing here yet")}
          page={"empty-state"}
          onSelect={onSelect}
          testId={"open-empty-state"}
        >
          <EmptyStateSpecimen />
        </Tile>
        <Tile
          name={"Skeleton"}
          tagline={doc("Skeleton.tagline", "Content on its way")}
          page={"skeleton"}
          onSelect={onSelect}
          testId={"open-skeleton"}
        >
          <SkeletonSpecimen />
        </Tile>
        <Tile
          name={"Toast"}
          tagline={doc("Toast.tagline", "Just happened")}
          page={"toast"}
          onSelect={onSelect}
          testId={"open-toast"}
        >
          <ToastSpecimen />
        </Tile>
        <Tile
          name={"StatusDot"}
          tagline={doc("StatusDot.tagline", "A dot and a word")}
          isWide
          page={"status-dot"}
          onSelect={onSelect}
          testId={"open-status-dot"}
        >
          <StatusDotSpecimen />
        </Tile>
      </Category>
    </>
  );
}
