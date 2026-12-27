//! The strip above a web document native code owns: it holds the close button, so that this lies
//! on nothing of the page. The float keeps its size and the document gets what is left.

use windows::Win32::Foundation::RECT;

/// Its height in CSS pixels.
pub(super) const HEIGHT: i32 = 48;

/// What of the float's `client` area is left to the document.
pub(super) fn document_rect(client: RECT, height: i32) -> RECT {
    RECT {
        top: (client.top + height).min(client.bottom),
        ..client
    }
}

/// The strip itself.
#[cfg(any(feature = "components", test))]
pub(super) fn strip_rect(client: RECT, height: i32) -> RECT {
    RECT {
        bottom: document_rect(client, height).top,
        ..client
    }
}

/// How far a button of `size` lies from the strip's top and from its end.
pub(super) fn button_margin(height: i32, size: i32) -> i32 {
    (height - size) / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: RECT = RECT {
        left: 0,
        top: 0,
        right: 720,
        bottom: 800,
    };

    #[test]
    fn the_document_starts_where_the_strip_ends_and_fills_the_rest() {
        let (strip, document) = (strip_rect(CLIENT, 96), document_rect(CLIENT, 96));
        assert_eq!([strip.top, strip.bottom], [0, 96]);
        assert_eq!([document.top, document.bottom], [96, 800]);
        assert_eq!([document.left, document.right], [0, 720]);
    }

    #[test]
    fn a_float_lower_than_the_strip_has_no_room_for_a_document() {
        let low = RECT {
            bottom: 60,
            ..CLIENT
        };
        assert_eq!(strip_rect(low, 96).bottom, 60);
        assert_eq!(document_rect(low, 96).top, 60);
    }

    #[cfg(feature = "shell-chrome")]
    #[test]
    fn the_document_is_round_only_below_where_the_card_ends() {
        let radii = crate::shell::workspace_corner_radii(document_rect(CLIENT, 96), CLIENT, 16);
        assert_eq!(radii, [0, 0, 16, 16]);
    }

    #[test]
    fn the_button_lies_in_the_middle_of_the_strip() {
        for scale in [1, 2] {
            let (height, size) = (HEIGHT * scale, 32 * scale);
            let margin = button_margin(height, size);
            assert_eq!(margin, 8 * scale);
            assert!(margin + size <= height, "none of it lies on the document");
        }
    }
}
