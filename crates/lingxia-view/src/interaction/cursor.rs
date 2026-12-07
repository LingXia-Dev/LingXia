//! The mouse or pen pointer's look: each node's resolved at build, the one shown found per point.
use crate::scene::node::NodeSnapshot;

/// A `cursor` value other than `auto`; hosts map it to their system cursors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    Crosshair,
    ColResize,
    RowResize,
}

impl Cursor {
    /// A wire value; `auto` and anything unknown are `None`.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "default" => Self::Default,
            "pointer" => Self::Pointer,
            "text" => Self::Text,
            "grab" => Self::Grab,
            "grabbing" => Self::Grabbing,
            "crosshair" => Self::Crosshair,
            "col-resize" => Self::ColResize,
            "row-resize" => Self::RowResize,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Pointer => "pointer",
            Self::Text => "text",
            Self::Grab => "grab",
            Self::Grabbing => "grabbing",
            Self::Crosshair => "crosshair",
            Self::ColResize => "col-resize",
            Self::RowResize => "row-resize",
        }
    }
}

/// What `auto` shows on this node itself, when its kind has a look of its own; a disabled one
/// shows the arrow and hides its ancestors' cursor.
pub(crate) fn engine_default(node: &NodeSnapshot) -> Option<Cursor> {
    let own = if matches!(node.tag, "input" | "textarea") || node.selectable.is_some() {
        Cursor::Text
    } else if matches!(node.tag, "link" | "link-box") {
        Cursor::Pointer
    } else if node.reorder_handle {
        Cursor::Grab
    } else {
        return None;
    };
    Some(if node.disabled || node.aria_disabled || node.inert {
        Cursor::Default
    } else {
        own
    })
}

/// A node's cursor: its own value, else its kind's look, else its parent's.
pub(crate) fn resolve(own: Option<&str>, node: &NodeSnapshot, parent: Option<Cursor>) -> Cursor {
    if node.inert {
        return Cursor::Default;
    }
    match own {
        Some("auto") => engine_default(node).unwrap_or_default(),
        Some(name) => Cursor::parse(name)
            .or_else(|| engine_default(node))
            .unwrap_or_default(),
        None => engine_default(node).or(parent).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction::frame::PresentedFrame;
    use crate::interaction::policy_tests::node;
    use crate::session::lifecycle::CommitTicket;

    #[test]
    fn own_value_beats_kind_beats_parent() {
        let field = node("p/f", "input", [0.0; 4]);
        assert_eq!(resolve(None, &field, Some(Cursor::Grab)), Cursor::Text);
        assert_eq!(resolve(Some("crosshair"), &field, None), Cursor::Crosshair);
        let plain = node("p/v", "view", [0.0; 4]);
        assert_eq!(resolve(None, &plain, Some(Cursor::Grab)), Cursor::Grab);
        assert_eq!(
            resolve(Some("auto"), &plain, Some(Cursor::Grab)),
            Cursor::Default
        );
        let mut grip = node("p/g", "view", [0.0; 4]);
        grip.reorder_handle = true;
        assert_eq!(resolve(None, &grip, None), Cursor::Grab);
        grip.disabled = true;
        assert_eq!(resolve(None, &grip, Some(Cursor::Pointer)), Cursor::Default);
        assert_eq!(resolve(Some("row-resize"), &grip, None), Cursor::RowResize);
        let mut dead = node("p/d", "view", [0.0; 4]);
        dead.inert = true;
        assert_eq!(resolve(Some("pointer"), &dead, None), Cursor::Default);
    }

    #[test]
    fn a_pass_through_box_shows_what_lies_beneath() {
        let mut below = node("p/a", "view", [0.0, 0.0, 100.0, 100.0]);
        below.cursor = Cursor::Crosshair;
        let mut cover = node("p/b", "view", [0.0, 0.0, 100.0, 100.0]);
        cover.order = 1;
        cover.cursor = Cursor::Pointer;
        let frame = PresentedFrame::new(
            CommitTicket::new(1),
            1.0,
            vec![below.clone(), cover.clone()],
        );
        assert_eq!(frame.cursor_at([10.0, 10.0]), Some(Cursor::Pointer));
        cover.pointer_events_none = true;
        let frame = PresentedFrame::new(CommitTicket::new(1), 1.0, vec![below, cover]);
        assert_eq!(frame.cursor_at([10.0, 10.0]), Some(Cursor::Crosshair));
        assert_eq!(frame.cursor_at([200.0, 10.0]), Some(Cursor::Default));
    }

    #[test]
    fn every_wire_value_parses_back_to_its_name() {
        let names = crate::protocol::options("cursor").unwrap();
        for name in names.iter().filter(|name| **name != "auto") {
            assert_eq!(Cursor::parse(name).map(Cursor::name), Some(*name));
        }
        assert_eq!(Cursor::parse("auto"), None);
    }
}
