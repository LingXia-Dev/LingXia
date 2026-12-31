//! ArkUI's mouse button names the changed button, so moves follow the press.
use lingxia_view::interaction::view::PointerPhase;

// ui_input_event.h: UI_MOUSE_EVENT_ACTION_* and UI_MOUSE_EVENT_BUTTON_*.
const PRESS: i32 = 1;
const RELEASE: i32 = 2;
const MOVE: i32 = 3;
const CANCEL: i32 = 13;
const LEFT: i32 = 1;
const MIDDLE: i32 = 3;

#[derive(Default)]
pub(crate) struct Mouse {
    pressed: Option<i32>,
    /// The pointer left the node during a middle drag, whose moves still come here.
    outside: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Route {
    Hover,
    Leave,
    Ignore,
    Middle(PointerPhase),
}

impl Mouse {
    pub(crate) fn middle(&self) -> bool {
        self.pressed == Some(MIDDLE)
    }

    /// The pointer came over the node or left it; whether hover ends now.
    pub(crate) fn over(&mut self, inside: bool) -> bool {
        self.outside = !inside && self.middle();
        !inside && !self.middle()
    }

    /// After a middle drag: whether it ended off the node, where nothing is hovered.
    pub(crate) fn ended_outside(&mut self) -> bool {
        !self.middle() && std::mem::take(&mut self.outside)
    }

    /// `held` are the buttons down at this press or move. A press missing there was let go where
    /// nobody here heard it; true when it was a middle one, whose drag then ends.
    pub(crate) fn lost(&mut self, action: i32, held: &[i32]) -> bool {
        if !matches!(action, PRESS | MOVE) || self.pressed.is_none_or(|own| held.contains(&own)) {
            return false;
        }
        self.pressed.take() == Some(MIDDLE)
    }

    /// The core did not take the middle press: nothing drags, and hover and the other button go on.
    pub(crate) fn refused(&mut self) {
        self.pressed = None;
    }

    pub(crate) fn route(&mut self, action: i32, button: i32) -> Route {
        if action == CANCEL {
            return if self.pressed.take() == Some(MIDDLE) {
                Route::Middle(PointerPhase::Cancel)
            } else {
                Route::Leave
            };
        }
        if self.middle() {
            return match action {
                MOVE => Route::Middle(PointerPhase::Move),
                RELEASE if button == MIDDLE => {
                    self.pressed = None;
                    Route::Middle(PointerPhase::Up)
                }
                _ => Route::Ignore,
            };
        }
        if button == MIDDLE && action == PRESS {
            if self.pressed.is_some() {
                return Route::Ignore;
            }
            self.pressed = Some(MIDDLE);
            return Route::Middle(PointerPhase::Down);
        }
        if button == LEFT {
            match action {
                PRESS => self.pressed = Some(LEFT),
                RELEASE => self.pressed = None,
                _ => {}
            }
        }
        Route::Hover
    }
}
