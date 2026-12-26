//! A dialog with more to say than the window holds keeps its title and its buttons in the panel: what
//! lies between them scrolls.
use super::*;
use crate::scene::node::NodeSnapshot;

const PAGE: &str = r#"
import { useView } from '@lingxia/view';
import { ActionSheet, AlertDialog, Button, Dialog } from '@liulidesign/core';

const none = () => {};
const said = 'Everyone you shared it with loses it too. Its pictures, its comments and its earlier versions go with it, ' +
  'on every device you are signed in on, and nobody can bring them back. Notes that link to it keep the link, which then says that the note is gone.';
const actions = () => <><Button label="Cancel" onClick={none} data-testid="it-cancel" /><Button label="Delete" variant="destructive" onClick={none} data-testid="it-confirm" /></>;
const its = { open: true, onOpenChange: none, label: 'Delete this note?', description: said, 'data-testid': 'it' };

export function render() {
  const { data } = useView<{ panel?: string }>();
  return (
    <page>
      {data.panel === 'alert' && <AlertDialog {...its} confirmLabel="Delete" destructive confirmAction={none} />}
      {data.panel === 'centered' && <Dialog {...its} hasCloseButton actions={actions()}><text>Kept for a day in Deleted notes.</text></Dialog>}
      {data.panel === 'bottom' && <Dialog {...its} placement="bottom" actions={actions()}><text>Kept for a day in Deleted notes.</text></Dialog>}
      {data.panel === 'own scroll' && <Dialog {...its} contentScrolls actions={actions()}><scroll data-testid="it-content"><view className="h-200" /></scroll></Dialog>}
      {data.panel === 'actions' && <ActionSheet {...its} items={[{ label: 'Archive', onClick: none }, { label: 'Delete', variant: 'destructive', onClick: none, 'data-testid': 'it-confirm' }]} />}
    </page>
  );
}
"#;

const SIZE: (u16, u16) = (340, 620);

/// The frame once the footer has measured its labels, with `offsets` scrolled to.
fn settled(page: &mut ViewSession, offsets: Option<&HashMap<String, f32>>) -> crate::DisplayList {
    let frame = |page: &mut ViewSession| {
        page.prepare_view_animated(SIZE.0, SIZE.1, 1.0, true, offsets, Duration::ZERO, Ok)
            .unwrap()
    };
    let mut shown = frame(page);
    while page.report_frame_events().unwrap() {
        shown = frame(page);
    }
    shown
}

fn find<'a>(
    frame: &'a crate::DisplayList,
    what: &str,
    is: impl Fn(&NodeSnapshot) -> bool,
) -> &'a NodeSnapshot {
    let found = frame.nodes.iter().find(|node| is(node));
    found.unwrap_or_else(|| panic!("no {what}"))
}

fn within(inner: [f32; 4], outer: [f32; 4]) -> bool {
    inner[1] >= outer[1] - 0.5 && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

/// `panel` at 340 x 620 and twice the text size: its title and its buttons lie in it and stay where
/// they are while the words between them scroll to their end.
fn keeps_its_buttons(panel: &str) {
    static MODULE: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| hot_swap::written_page_module(PAGE));
    let mut page = ViewSession::new(&MODULE).unwrap();
    page.set_environment(serde_json::json!({
        "appearance": "light", "insets": {"top": 0, "right": 0, "bottom": 0, "left": 0},
        "keyboard": {"height": 0}, "pointer": "coarse", "os": "unknown", "language": "en", "canDock": false,
        "reducedMotion": true, "textScale": [[0, 0], [16384, 32768]],
    }))
    .unwrap();
    let surface = crate::session::lifecycle::SurfaceTicket::new(1);
    page.set_animation_surface(Some(surface), Duration::ZERO)
        .unwrap();
    page.write_state(crate::session::state::StateWrite::Snapshot {
        rev: 0,
        state: serde_json::json!({ "panel": panel }),
    })
    .unwrap();

    let words = |node: &NodeSnapshot| node.text.starts_with("Everyone you shared it with");
    let fixed = |frame: &crate::DisplayList| {
        let outer = find(frame, "panel", |node| node.test_id == "it").bounds;
        let title = find(frame, "title", |node| node.text == "Delete this note?").bounds;
        let [cancel, delete] =
            ["it-cancel", "it-confirm"].map(|id| find(frame, id, |node| node.test_id == id).bounds);
        for (name, bounds) in [("the title", title), ("Cancel", cancel), ("Delete", delete)] {
            assert!(within(bounds, outer), "{name} {bounds:?} in {outer:?}");
        }
        [outer, title, cancel, delete]
    };
    let frame = settled(&mut page, None);
    let resting = fixed(&frame);
    let body = find(&frame, "words", words).scroll_parent.clone().unwrap();
    let is_body = |node: &NodeSnapshot| node.scroll.as_ref().is_some_and(|it| it.id == body);
    let scroll = find(&frame, "scroll", is_body);
    let end = scroll.scroll.as_ref().unwrap().max_offset;
    assert!(end > 0.0, "there is more than the panel holds");
    assert!(scroll.bounds[3] >= 44.0, "a line of it shows");
    if panel == "own scroll" {
        let content = find(&frame, "content", |node| node.test_id == "it-content").bounds;
        assert!(content[3] >= 44.0, "so does the content: {content:?}");
    }

    let offsets = HashMap::from([(body.clone(), end)]);
    let frame = settled(&mut page, Some(&offsets));
    assert_eq!(fixed(&frame), resting, "only what lies between moves");
    let last = find(&frame, "words", words).bounds;
    let shown = find(&frame, "scroll", is_body).bounds;
    assert!(
        last[1] + last[3] <= shown[1] + shown[3] + 0.5,
        "the last line shows: {last:?} in {shown:?}"
    );
}

#[test]
fn an_alert_longer_than_the_window_keeps_its_buttons() {
    keeps_its_buttons("alert");
}

#[test]
fn a_dialog_longer_than_the_window_keeps_its_buttons() {
    keeps_its_buttons("centered");
}

#[test]
fn a_bottom_sheet_longer_than_the_window_keeps_its_buttons() {
    keeps_its_buttons("bottom");
}

#[test]
fn a_dialog_whose_content_scrolls_itself_keeps_its_buttons_and_its_content() {
    keeps_its_buttons("own scroll");
}

#[test]
fn an_action_sheet_longer_than_the_window_keeps_its_actions_and_cancel() {
    keeps_its_buttons("actions");
}
