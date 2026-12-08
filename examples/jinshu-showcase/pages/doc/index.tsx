import type { View } from '@lingxia/view';
import type { JinshuDocument, JinshuProgress, Observation, OutlineItem } from '@liulidesign/jinshu/schema';
import type { JinshuChannelAction } from '@liulidesign/jinshu/JinshuView';
import { Workspace, type DocMode } from '../../components/workspace';
import type { RunLog, ScenarioId, ShownFile } from '../../shared/agent';
import type { PageConfig } from '@lingxia/logic';

export const config = { navigationBar: 'none', title: '文档' } satisfies PageConfig;

type Actions = {
  syncDoc: JinshuChannelAction;
  setMode(args: { mode: DocMode }): void;
  observe(args: { events: readonly Observation[] }): void;
  showFile(): Promise<void>;
  copyFile(args: { as: 'file' | 'markdown' }): Promise<void>;
  closeFile(): void;
  dismissNotes(): void;
  run(args: { scenario: ScenarioId }): void;
  openPage(args: { page: string }): Promise<void>;
  back(): Promise<void>;
};

type Data = {
  docKey: string;
  mode: DocMode;
  isCourse: boolean;
  dirty: boolean;
  waiting: number;
  saveStatus: 'saved' | 'dirty' | 'saving' | 'failed';
  revision: number;
  outline: OutlineItem[];
  resume?: JinshuProgress;
  savedDoc: JinshuDocument | null;
  draftDoc: JinshuDocument | null;
  runs: RunLog[];
  openAt: string;
  format: 'json' | 'markdown';
  file: ShownFile | null;
  importNotes: string[];
};

export function render({ data, actions }: View<Actions, Data>) {
  return (
    <Workspace
      docKey={data.docKey}
      mode={data.mode}
      isCourse={data.isCourse}
      dirty={data.dirty}
      waiting={data.waiting ?? 0}
      saveStatus={data.saveStatus}
      revision={data.revision}
      outline={data.outline ?? []}
      resume={data.resume}
      savedDoc={data.savedDoc}
      draftDoc={data.draftDoc}
      runs={data.runs ?? []}
      openAt={data.openAt || undefined}
      format={data.format ?? 'json'}
      file={data.file ?? null}
      importNotes={data.importNotes ?? []}
      onShowFile={() => void actions.showFile()}
      onCloseFile={() => actions.closeFile()}
      onCopyFile={as => void actions.copyFile({ as })}
      onDismissNotes={() => actions.dismissNotes()}
      syncDoc={actions.syncDoc}
      onMode={mode => actions.setMode({ mode })}
      onObserve={events => actions.observe({ events })}
      onRun={scenario => actions.run({ scenario })}
      onOpenPage={page => void actions.openPage({ page })}
      onBack={() => void actions.back()}
    />
  );
}
