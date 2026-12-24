//! Terminal configuration as the runtime exposes it.
//!
//! Loading and live application stay in the shared configuration crate, so
//! every platform gets the same behaviour from the same code. This module
//! adds only what needs the runtime: where this app keeps its data.

use std::path::{Path, PathBuf};

use lingxia_terminal_config::TerminalConfig;

pub use lingxia_terminal_config::runtime::{
    apply_theme, current_json, generation, installed_fonts, load, set_installed_fonts,
    shortcut_keys, visual_generation,
};

/// Where this app keeps its data, as the configuration layer wants it.
///
/// Derived from the initialized runtime rather than rebuilt from each
/// platform's conventions: a host that guesses writes a file the app never
/// reads, and the two paths only differ when it matters.
pub fn app_data_dir() -> Option<PathBuf> {
    crate::app::state_dir()
        .ok()
        .and_then(|dir| dir.parent().map(Path::to_path_buf))
}

/// Load the framework terminal defaults and the running product's user overrides.
pub fn load_for_app(system_is_dark: bool) -> Option<TerminalConfig> {
    let data_dir = app_data_dir()?;
    Some(lingxia_terminal_config::runtime::load(
        data_dir,
        system_is_dark,
    ))
}

/// What this key does to the terminal itself, if anything.
pub fn shortcut(
    vk: u32,
    base: Option<char>,
    command: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> Option<lingxia_terminal_config::TerminalAction> {
    let press = lingxia_terminal_config::KeyPress {
        command,
        ctrl,
        alt,
        shift,
        ..lingxia_terminal_config::KeyPress::new(vk, base)?
    };
    lingxia_terminal_config::runtime::shortcut(&press)
}

/// Does what needs no window. Returns false if the window has to act.
pub fn perform(id: u64, action: lingxia_terminal_config::TerminalAction) -> bool {
    use lingxia_terminal_config::TerminalAction;
    use lingxia_terminal_config::runtime::zoom_font;

    match action {
        TerminalAction::PreviousCommand => {
            lingxia_terminal::terminal_scroll_to_command(id, false);
        }
        TerminalAction::NextCommand => {
            lingxia_terminal::terminal_scroll_to_command(id, true);
        }
        TerminalAction::ScrollPageUp => {
            lingxia_terminal::terminal_scroll_page(id, true);
        }
        TerminalAction::ScrollPageDown => {
            lingxia_terminal::terminal_scroll_page(id, false);
        }
        TerminalAction::ScrollToTop => {
            lingxia_terminal::terminal_scroll_to_end(id, true);
        }
        TerminalAction::ScrollToBottom => {
            lingxia_terminal::terminal_scroll_to_end(id, false);
        }
        TerminalAction::Clear => {
            lingxia_terminal::terminal_clear(id);
        }
        TerminalAction::Reset => {
            lingxia_terminal::terminal_reset(id);
        }
        TerminalAction::IncreaseFontSize => zoom_font(Some(1)),
        TerminalAction::DecreaseFontSize => zoom_font(Some(-1)),
        TerminalAction::ResetFontSize => zoom_font(None),
        _ => return false,
    }
    true
}

/// Re-resolve a system-following terminal theme for the running product.
pub fn refresh_appearance_for_app(system_is_dark: bool) {
    if let Some(data_dir) = app_data_dir() {
        lingxia_terminal_config::runtime::refresh_appearance(&data_dir, system_is_dark);
    }
}
