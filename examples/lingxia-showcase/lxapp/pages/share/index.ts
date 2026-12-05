import { definePage, lx, type ShareOptions } from '@lingxia/logic';

/** What the last call did; the View words it as `share.state.<name>`. */
type Status = 'ready' | 'canceled' | 'shared' | 'opened' | 'noImage' | 'image' | 'fileCanceled' | 'file';

export default definePage({
  data: {
    status: 'ready' as Status,
    selectedImagePath: '',
    selectedFilePath: '',
  },
  setup(page) {
    const share = async (options: ShareOptions) => {
      const { outcome } = await lx.share(options);
      page.set({ status: outcome === 'dismissed' ? 'canceled' : outcome === 'completed' ? 'shared' : 'opened' });
    };

    return {
      actions: {
        shareText() {
          return share({ title: lx.app.t('share.title'), text: lx.app.t('share.plainText') });
        },
        shareCurrentPage() {
          return share({ title: lx.app.t('share.title'), page: { query: { from: 'share-demo' } } });
        },
        async chooseImage() {
          const result = await lx.pick.media({ limit: 1, types: ['image'] });
          page.set(result.status === 'canceled' ? { status: 'noImage' } : { status: 'image', selectedImagePath: result.files[0].path });
        },
        async shareSelectedImage() {
          const path = page.data.selectedImagePath;
          if (!path) return lx.ui.toast(lx.app.t('share.chooseImageFirst'));
          await share({ title: lx.app.t('share.imageTitle'), files: [path] });
        },
        async chooseFile() {
          const result = await lx.pick.file();
          page.set(result.status === 'canceled'
            ? { status: 'fileCanceled', selectedFilePath: '' }
            : { status: 'file', selectedFilePath: result.file.path });
        },
        async shareSelectedFile() {
          const path = page.data.selectedFilePath;
          if (!path) return lx.ui.toast(lx.app.t('share.chooseFileFirst'));
          await share({ title: lx.app.t('share.fileTitle'), files: [path] });
        },
      },
    };
  },
});
