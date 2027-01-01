//! Hosts without a sensor backend report no source.
use super::*;

pub(super) fn available() -> ([bool; 4], bool) {
    ([false; 4], false)
}
pub(super) struct Device;
impl Device {
    pub(super) fn new() -> Self {
        Self
    }
    pub(super) fn set(&mut self, _: Input, _: Option<u16>) -> Result<(), &'static str> {
        Err("E_NOT_SUPPORTED")
    }
    pub(super) fn pump(&mut self, _: impl FnMut(Event)) {}
}
pub(super) fn permitted(_: Kind) -> bool {
    false
}
pub(super) fn display_turns() -> Option<u8> {
    None
}
