import { useEnv, type View } from '@lingxia/view';
import { Content } from '../../content/home';
import { GalleryPage } from '../../components/Layout';
import { Workspace } from '../../components/Workspace';
import type { PageConfig } from '@lingxia/logic';

export const config = { navigationBar: 'none', title: 'Liuli' } satisfies PageConfig;

type Actions = {
  select(target: { page: string }): Promise<void>;
};

// A phone opens each page on its own; a wide window shows them all in one workspace.
export function render({ data, actions }: View<Actions, { page: string }>) {
  const env = useEnv();
  if (env.sizeClass === 'regular') return <Workspace page={data.page} onSelect={page => void actions.select({ page })} />;
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
