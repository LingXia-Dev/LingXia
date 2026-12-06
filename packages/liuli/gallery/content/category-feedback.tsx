// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as BadgeSpecimen } from '../../core/src/Badge/Badge.examples';
import { Specimen as ProgressBarSpecimen } from '../../core/src/ProgressBar/ProgressBar.examples';
import { Specimen as BannerSpecimen } from '../../core/src/Banner/Banner.examples';
import { Specimen as EmptyStateSpecimen } from '../../core/src/EmptyState/EmptyState.examples';
import { Specimen as SkeletonSpecimen } from '../../core/src/Skeleton/Skeleton.examples';
import { Specimen as ToastSpecimen } from '../../core/src/Toast/Toast.examples';
import { Specimen as CircularProgressSpecimen } from '../../core/src/CircularProgress/CircularProgress.examples';
import { Specimen as StatusDotSpecimen } from '../../core/src/StatusDot/StatusDot.examples';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Status, progress and confirmation, from a badge to a toast."}</text>
      <Category title={"8 components"}>
        <Tile
          name={"Badge"}
          tagline={"A status label"}
          page={"badge"}
          onSelect={onSelect}
          testId={"open-badge"}
        >
          <BadgeSpecimen />
        </Tile>
        <Tile
          name={"ProgressBar"}
          tagline={"Progress, or a wait"}
          page={"progress-bar"}
          onSelect={onSelect}
          testId={"open-progress-bar"}
        >
          <ProgressBarSpecimen />
        </Tile>
        <Tile
          name={"Banner"}
          tagline={"Stays until fixed"}
          page={"banner"}
          onSelect={onSelect}
          testId={"open-banner"}
        >
          <BannerSpecimen />
        </Tile>
        <Tile
          name={"EmptyState"}
          tagline={"Nothing here yet"}
          page={"empty-state"}
          onSelect={onSelect}
          testId={"open-empty-state"}
        >
          <EmptyStateSpecimen />
        </Tile>
        <Tile
          name={"Skeleton"}
          tagline={"Content on its way"}
          page={"skeleton"}
          onSelect={onSelect}
          testId={"open-skeleton"}
        >
          <SkeletonSpecimen />
        </Tile>
        <Tile
          name={"Toast"}
          tagline={"Just happened"}
          page={"toast"}
          onSelect={onSelect}
          testId={"open-toast"}
        >
          <ToastSpecimen />
        </Tile>
        <Tile
          name={"CircularProgress"}
          tagline={"Progress as a ring"}
          page={"circular-progress"}
          onSelect={onSelect}
          testId={"open-circular-progress"}
        >
          <CircularProgressSpecimen />
        </Tile>
        <Tile
          name={"StatusDot"}
          tagline={"A dot and a word"}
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
