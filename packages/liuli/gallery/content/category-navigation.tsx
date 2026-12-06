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
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Ways to move between views, through a set, and through the steps of a task."}</text>
      <Category title={"9 components"}>
        <Tile
          name={"Tabs"}
          tagline={"A few peer views"}
          page={"tabs"}
          onSelect={onSelect}
          testId={"open-tabs"}
        >
          <TabsSpecimen />
        </Tile>
        <Tile
          name={"NavList"}
          tagline={"A sidebar of places"}
          page={"nav-list"}
          onSelect={onSelect}
          testId={"open-nav-list"}
        >
          <NavListSpecimen />
        </Tile>
        <Tile
          name={"Breadcrumb"}
          tagline={"The way back up"}
          page={"breadcrumb"}
          onSelect={onSelect}
          testId={"open-breadcrumb"}
        >
          <BreadcrumbSpecimen />
        </Tile>
        <Tile
          name={"Pagination"}
          tagline={"A page at a time"}
          page={"pagination"}
          onSelect={onSelect}
          testId={"open-pagination"}
        >
          <PaginationSpecimen />
        </Tile>
        <Tile
          name={"Stepper"}
          tagline={"Steps of a task"}
          page={"stepper"}
          onSelect={onSelect}
          testId={"open-stepper"}
        >
          <StepperSpecimen />
        </Tile>
        <Tile
          name={"Link"}
          tagline={"Words that lead on"}
          page={"link"}
          onSelect={onSelect}
          testId={"open-link"}
        >
          <LinkSpecimen />
        </Tile>
        <Tile
          name={"PageControl"}
          tagline={"Which page of a few"}
          page={"page-control"}
          onSelect={onSelect}
          testId={"open-page-control"}
        >
          <PageControlSpecimen />
        </Tile>
        <Tile
          name={"TreeList"}
          tagline={"Nested, in place"}
          page={"tree-list"}
          onSelect={onSelect}
          testId={"open-tree-list"}
        >
          <TreeListSpecimen />
        </Tile>
        <Tile
          name={"TopBar"}
          tagline={"A page's own header"}
          isWide
          page={"top-bar"}
          onSelect={onSelect}
          testId={"open-top-bar"}
        >
          <TopBarSpecimen />
        </Tile>
      </Category>
    </>
  );
}
