// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as CardSpecimen } from '../../core/src/Card/Card.examples';
import { Specimen as ItemSpecimen } from '../../core/src/Item/Item.examples';
import { Specimen as DetailsSpecimen } from '../../core/src/Details/Details.examples';
import { Specimen as AvatarSpecimen } from '../../core/src/Avatar/Avatar.examples';
import { Specimen as IconSpecimen } from '../../core/src/Icon/Icon.examples';
import { Specimen as TableSpecimen } from '../../core/src/Table/Table.examples';
import { Specimen as MarkdownSpecimen } from '../../core/src/Markdown/Markdown.examples';
import { Specimen as MetadataListSpecimen } from '../../core/src/MetadataList/MetadataList.examples';
import { Specimen as SectionSpecimen } from '../../core/src/Section/Section.examples';
import { Specimen as DividerSpecimen } from '../../core/src/Divider/Divider.examples';
import { Specimen as KbdSpecimen } from '../../core/src/Kbd/Kbd.examples';
import { Specimen as TimerSpecimen } from '../../core/src/Timer/Timer.examples';
import { Specimen as CodeSpecimen } from '../../core/src/Code/Code.examples';
import { Specimen as TimestampSpecimen } from '../../core/src/Timestamp/Timestamp.examples';
import { Specimen as MessageBubbleSpecimen } from '../../core/src/MessageBubble/MessageBubble.examples';
import { Specimen as ListDetailSpecimen } from '../../core/src/ListDetail/ListDetail.examples';
import { Specimen as SplitSpecimen } from '../../core/src/Split/Split.examples';
import { Specimen as ScheduleSpecimen } from '../../core/src/Schedule/Schedule.examples';
import { Specimen as QRCodeSpecimen } from '../../core/src/QRCode/QRCode.examples';
import { Specimen as OverflowListSpecimen } from '../../core/src/OverflowList/OverflowList.examples';
import { Specimen as CitationSpecimen } from '../../core/src/Citation/Citation.examples';
import { Follow as JumpToLatestSpecimen } from '../../core/src/JumpToLatest/JumpToLatest.examples';
import { Specimen as LogStreamSpecimen } from '../../core/src/LogStream/LogStream.examples';
import { Specimen as CommentThreadSpecimen } from '../../core/src/CommentThread/CommentThread.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.content.lead")}</text>
      <Category title={t("count.components", { count: 24 })}>
        <Tile
          name={"Card"}
          tagline={doc("Card.tagline", "Related content")}
          page={"card"}
          onSelect={onSelect}
          testId={"open-card"}
        >
          <CardSpecimen />
        </Tile>
        <Tile
          name={"Item"}
          tagline={doc("Item.tagline", "One row of a list")}
          page={"item"}
          onSelect={onSelect}
          testId={"open-item"}
        >
          <ItemSpecimen />
        </Tile>
        <Tile
          name={"Details"}
          tagline={doc("Details.tagline", "More, behind a row")}
          page={"details"}
          onSelect={onSelect}
          testId={"open-details"}
        >
          <DetailsSpecimen />
        </Tile>
        <Tile
          name={"Avatar"}
          tagline={doc("Avatar.tagline", "Who, at a glance")}
          page={"avatar"}
          onSelect={onSelect}
          testId={"open-avatar"}
        >
          <AvatarSpecimen />
        </Tile>
        <Tile
          name={"Icon"}
          tagline={doc("Icon.tagline", "Icons by meaning")}
          page={"icon"}
          onSelect={onSelect}
          testId={"open-icon"}
        >
          <IconSpecimen />
        </Tile>
        <Tile
          name={"Table"}
          tagline={doc("Table.tagline", "Rows and columns")}
          page={"table"}
          onSelect={onSelect}
          testId={"open-table"}
        >
          <TableSpecimen />
        </Tile>
        <Tile
          name={"Markdown"}
          tagline={doc("Markdown.tagline", "Written text, shown")}
          page={"markdown"}
          onSelect={onSelect}
          testId={"open-markdown"}
        >
          <MarkdownSpecimen />
        </Tile>
        <Tile
          name={"MetadataList"}
          tagline={doc("MetadataList.tagline", "Labels and values")}
          page={"metadata-list"}
          onSelect={onSelect}
          testId={"open-metadata-list"}
        >
          <MetadataListSpecimen />
        </Tile>
        <Tile
          name={"Section"}
          tagline={doc("Section.tagline", "A titled part")}
          page={"section"}
          onSelect={onSelect}
          testId={"open-section"}
        >
          <SectionSpecimen />
        </Tile>
        <Tile
          name={"Divider"}
          tagline={doc("Divider.tagline", "A line between")}
          page={"divider"}
          onSelect={onSelect}
          testId={"open-divider"}
        >
          <DividerSpecimen />
        </Tile>
        <Tile
          name={"Kbd"}
          tagline={doc("Kbd.tagline", "Keys of a shortcut")}
          page={"kbd"}
          onSelect={onSelect}
          testId={"open-kbd"}
        >
          <KbdSpecimen />
        </Tile>
        <Tile
          name={"Timer"}
          tagline={doc("Timer.tagline", "Minutes and seconds")}
          page={"timer"}
          onSelect={onSelect}
          testId={"open-timer"}
        >
          <TimerSpecimen />
        </Tile>
        <Tile
          name={"Code"}
          tagline={doc("Code.tagline", "Code, as written")}
          page={"code"}
          onSelect={onSelect}
          testId={"open-code"}
        >
          <CodeSpecimen />
        </Tile>
        <Tile
          name={"Timestamp"}
          tagline={doc("Timestamp.tagline", "When it happened")}
          page={"timestamp"}
          onSelect={onSelect}
          testId={"open-timestamp"}
        >
          <TimestampSpecimen />
        </Tile>
        <Tile
          name={"MessageBubble"}
          tagline={doc("MessageBubble.tagline", "A message")}
          page={"message-bubble"}
          onSelect={onSelect}
          testId={"open-message-bubble"}
        >
          <MessageBubbleSpecimen />
        </Tile>
        <Tile
          name={"ListDetail"}
          tagline={doc("ListDetail.tagline", "List and detail")}
          page={"list-detail"}
          onSelect={onSelect}
          testId={"open-list-detail"}
        >
          <ListDetailSpecimen />
        </Tile>
        <Tile
          name={"Split"}
          tagline={doc("Split.tagline", "Primary and aside")}
          page={"split"}
          onSelect={onSelect}
          testId={"open-split"}
        >
          <SplitSpecimen />
        </Tile>
        <Tile
          name={"Schedule"}
          tagline={doc("Schedule.tagline", "Events in time")}
          page={"schedule"}
          onSelect={onSelect}
          testId={"open-schedule"}
        >
          <ScheduleSpecimen />
        </Tile>
        <Tile
          name={"QRCode"}
          tagline={doc("QRCode.tagline", "A code for a camera")}
          page={"qrcode"}
          onSelect={onSelect}
          testId={"open-qrcode"}
        >
          <QRCodeSpecimen />
        </Tile>
        <Tile
          name={"OverflowList"}
          tagline={doc("OverflowList.tagline", "One line, the rest")}
          page={"overflow-list"}
          onSelect={onSelect}
          testId={"open-overflow-list"}
        >
          <OverflowListSpecimen />
        </Tile>
        <Tile
          name={"Citation"}
          tagline={doc("Citation.tagline", "An answer's sources")}
          page={"citation"}
          onSelect={onSelect}
          testId={"open-citation"}
        >
          <CitationSpecimen />
        </Tile>
        <Tile
          name={"JumpToLatest"}
          tagline={doc("JumpToLatest.tagline", "Back to the latest")}
          page={"jump-to-latest"}
          onSelect={onSelect}
          testId={"open-jump-to-latest"}
        >
          <JumpToLatestSpecimen />
        </Tile>
        <Tile
          name={"LogStream"}
          tagline={doc("LogStream.tagline", "Live logs")}
          page={"log-stream"}
          onSelect={onSelect}
          testId={"open-log-stream"}
        >
          <LogStreamSpecimen />
        </Tile>
        <Tile
          name={"CommentThread"}
          tagline={doc("CommentThread.tagline", "Threads and pins")}
          page={"comment-thread"}
          onSelect={onSelect}
          testId={"open-comment-thread"}
        >
          <CommentThreadSpecimen />
        </Tile>
      </Category>
    </>
  );
}
