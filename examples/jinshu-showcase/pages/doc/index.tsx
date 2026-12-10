import type { View } from '@lingxia/view';
import type { JinshuDocument, OutlineItem } from '@liulidesign/jinshu/schema';
import type { JinshuChannelAction } from '@liulidesign/jinshu/JinshuView';
import type { JinshuPageState } from '@liulidesign/jinshu/source';
import { Workspace, type DocMode } from '../../components/workspace';
import type { RunLog, ScenarioId, ShownFile } from '../../shared/agent';
import type { PageConfig } from '@lingxia/logic';

export const config = { navigationBar: 'none', title: '文档' } satisfies PageConfig;

type Actions = {
  syncDoc: JinshuChannelAction;
  setMode(args: { mode: DocMode }): void;
  showFile(): Promise<void>;
  copyFile(args: { as: 'file' | 'markdown' }): Promise<void>;
  closeFile(): void;
  dismissNotes(): void;
  run(args: { scenario: ScenarioId }): void;
  openPage(args: { page: string }): Promise<void>;
  back(): Promise<void>;
};

type Data = {
  doc: JinshuPageState;
  mode: DocMode;
  isCourse: boolean;
  outline: OutlineItem[];
  savedDoc: JinshuDocument | null;
  draftDoc: JinshuDocument | null;
  runs: RunLog[];
  openAt: string;
  file: ShownFile | null;
  importNotes: string[];
};

export function render({ data, actions }: View<Actions, Data>) {
  return (
    <Workspace
      docKey={data.doc.key}
      mode={data.mode}
      isCourse={data.isCourse}
      waiting={data.doc.waiting}
      saveStatus={data.doc.saveStatus}
      revision={data.doc.revision}
      outline={data.outline ?? []}
      savedDoc={data.savedDoc}
      draftDoc={data.draftDoc}
      runs={data.runs ?? []}
      openAt={data.openAt || undefined}
      format={data.doc.format}
      file={data.file ?? null}
      importNotes={data.importNotes ?? []}
      onShowFile={() => void actions.showFile()}
      onCloseFile={() => actions.closeFile()}
      onCopyFile={as => void actions.copyFile({ as })}
      onDismissNotes={() => actions.dismissNotes()}
      syncDoc={actions.syncDoc}
      onMode={mode => actions.setMode({ mode })}
      onRun={scenario => actions.run({ scenario })}
      onOpenPage={page => void actions.openPage({ page })}
      onBack={() => void actions.back()}
    />
  );
}
