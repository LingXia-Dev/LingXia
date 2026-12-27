import { pasteboard } from '@kit.BasicServicesKit';
import { UIContext } from '@kit.ArkUI';
import { localizedString } from '../app/DisplayLanguageResources';

export interface WebTargetActions {
  openInNewTab: (url: string) => void;
  download: (url: string) => void;
  copyImage: (url: string) => void;
}

const LONGEST_TITLE = 120;

function isWeb(url: string): boolean {
  return url.startsWith('https://') || url.startsWith('http://');
}

/** The menu of the link or the image under a long press; false leaves the press to the engine. */
export function showWebTargetMenu(
  context: UIContext,
  event: OnContextMenuShowEvent,
  actions: WebTargetActions
): boolean {
  const resources = context.getHostContext()?.resourceManager;
  if (resources === undefined) {
    return false;
  }
  const link = event.param.getLinkUrl() ?? '';
  const image = event.param.existsImageContents() ? (event.param.getSourceUrl() ?? '') : '';
  const rows: Array<AlertDialogButtonOptions> = [];
  // The engine waits for one of its own actions or for the end of the menu.
  let ended = false;
  const end = () => {
    if (!ended) {
      ended = true;
      event.result.closeContextMenu();
    }
  };
  const add = (key: string, run: () => void) => {
    rows.push({
      value: localizedString(resources, key),
      fontColor: $r('sys.color.ohos_id_color_text_primary'),
      action: () => {
        run();
        end();
      }
    });
  };
  if (isWeb(link)) {
    add('lx_browser_open_link_in_new_tab', () => actions.openInNewTab(link));
  }
  if (link.length > 0) {
    add('lx_browser_copy_link_address', () => {
      pasteboard.getSystemPasteboard()
        .setDataSync(pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, link));
    });
  }
  if (image.length > 0) {
    // The engine's own copy does nothing here: its menu is over once this sheet has the focus.
    add('lx_browser_copy_image', () => actions.copyImage(image));
  }
  if (isWeb(image)) {
    add('lx_browser_download_image', () => actions.download(image));
  }
  if (rows.length === 0) {
    return false;
  }
  rows.push({ value: localizedString(resources, 'lx_common_cancel'), action: end });
  // An action sheet draws its rows without any room between them.
  context.showAlertDialog({
    title: (link.length > 0 || image.startsWith('data:') ? link : image).slice(0, LONGEST_TITLE),
    message: '',
    buttons: rows,
    buttonDirection: DialogButtonDirection.VERTICAL,
    // Back and a tap beside it.
    onWillDismiss: (action: DismissDialogAction) => {
      action.dismiss();
      end();
    }
  });
  return true;
}
