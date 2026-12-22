// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as TabsSpecimen } from '../../core/src/Tabs/Tabs.examples';
import { Specimen as NavListSpecimen } from '../../core/src/NavList/NavList.examples';
import { Specimen as BreadcrumbSpecimen } from '../../core/src/Breadcrumb/Breadcrumb.examples';
import { Specimen as PaginationSpecimen } from '../../core/src/Pagination/Pagination.examples';
import { Specimen as StepperSpecimen } from '../../core/src/Stepper/Stepper.examples';
import { Specimen as LinkSpecimen } from '../../core/src/Link/Link.examples';
import { Specimen as PageControlSpecimen } from '../../core/src/PageControl/PageControl.examples';
import { Specimen as TreeListSpecimen } from '../../core/src/TreeList/TreeList.examples';
import { Specimen as TopBarSpecimen } from '../../core/src/TopBar/TopBar.examples';
import { Specimen as OutlineSpecimen } from '../../core/src/Outline/Outline.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.navigation.lead")}</text>
      <Category title={t("count.components", { count: 10 })}>
        <Tile
          name={"Tabs"}
          tagline={doc("Tabs.tagline", "A few peer views")}
          page={"tabs"}
          onSelect={onSelect}
          testId={"open-tabs"}
        >
          <TabsSpecimen />
        </Tile>
        <Tile
          name={"NavList"}
          tagline={doc("NavList.tagline", "A sidebar of places")}
          page={"nav-list"}
          onSelect={onSelect}
          testId={"open-nav-list"}
        >
          <NavListSpecimen />
        </Tile>
        <Tile
          name={"Breadcrumb"}
          tagline={doc("Breadcrumb.tagline", "The way back up")}
          page={"breadcrumb"}
          onSelect={onSelect}
          testId={"open-breadcrumb"}
        >
          <BreadcrumbSpecimen />
        </Tile>
        <Tile
          name={"Pagination"}
          tagline={doc("Pagination.tagline", "A page at a time")}
          page={"pagination"}
          onSelect={onSelect}
          testId={"open-pagination"}
        >
          <PaginationSpecimen />
        </Tile>
        <Tile
          name={"Stepper"}
          tagline={doc("Stepper.tagline", "Steps of a task")}
          page={"stepper"}
          onSelect={onSelect}
          testId={"open-stepper"}
        >
          <StepperSpecimen />
        </Tile>
        <Tile
          name={"Link"}
          tagline={doc("Link.tagline", "Words that lead on")}
          page={"link"}
          onSelect={onSelect}
          testId={"open-link"}
        >
          <LinkSpecimen />
        </Tile>
        <Tile
          name={"PageControl"}
          tagline={doc("PageControl.tagline", "Which page of a few")}
          page={"page-control"}
          onSelect={onSelect}
          testId={"open-page-control"}
        >
          <PageControlSpecimen />
        </Tile>
        <Tile
          name={"TreeList"}
          tagline={doc("TreeList.tagline", "Nested, in place")}
          page={"tree-list"}
          onSelect={onSelect}
          testId={"open-tree-list"}
        >
          <TreeListSpecimen />
        </Tile>
        <Tile
          name={"TopBar"}
          tagline={doc("TopBar.tagline", "A page's own header")}
          page={"top-bar"}
          onSelect={onSelect}
          testId={"open-top-bar"}
        >
          <TopBarSpecimen />
        </Tile>
        <Tile
          name={"Outline"}
          tagline={doc("Outline.tagline", "Contents, progress")}
          page={"outline"}
          onSelect={onSelect}
          testId={"open-outline"}
        >
          <OutlineSpecimen />
        </Tile>
      </Category>
    </>
  );
}
