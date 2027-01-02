//! One OS prompt per `(guest, launch, permission)`, and only while that guest is on screen.

use lxapp::LxApp;
use rong::{HostError, JSResult};
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// A guest's app id, its launch and the permission.
type Prompt = (String, u64, String);

#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    OffScreen,
    AskedBefore,
}

fn prompted() -> MutexGuard<'static, HashSet<Prompt>> {
    static PROMPTED: OnceLock<Mutex<HashSet<Prompt>>> = OnceLock::new();
    PROMPTED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

fn prompt(app: &LxApp, name: &str) -> Prompt {
    (app.appid.clone(), app.session_id(), name.to_string())
}

/// A refusal off screen leaves the guest its prompt: nobody was asked.
fn take(prompted: &mut HashSet<Prompt>, prompt: Prompt, on_screen: bool) -> Result<(), Refusal> {
    if !on_screen {
        return Err(Refusal::OffScreen);
    }
    if !prompted.insert(prompt) {
        return Err(Refusal::AskedBefore);
    }
    Ok(())
}

pub(crate) fn claim(app: &LxApp, route: &str, name: &str, on_screen: bool) -> JSResult<()> {
    take(&mut prompted(), prompt(app, name), on_screen).map_err(|refusal| {
        let why = match refusal {
            Refusal::OffScreen => {
                format!("a guest lxapp may ask for '{name}' permission only while it is on screen")
            }
            Refusal::AskedBefore => {
                format!("this lxapp already asked for '{name}' permission in this launch")
            }
        };
        HostError::new(rong::error::E_PERMISSION_DENIED, format!("{route}: {why}")).into()
    })
}

/// Hand the claim back when the platform answered without asking the OS.
pub(crate) fn release(app: &LxApp, name: &str) {
    prompted().remove(&prompt(app, name));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_asks_once_a_launch_and_keeps_its_prompt_when_off_screen() {
        let mut prompted = HashSet::new();
        let camera = |launch| ("guest".to_string(), launch, "camera".to_string());
        for _ in 0..2 {
            assert_eq!(
                take(&mut prompted, camera(1), false),
                Err(Refusal::OffScreen)
            );
        }
        assert_eq!(take(&mut prompted, camera(1), true), Ok(()));
        assert_eq!(
            take(&mut prompted, camera(1), true),
            Err(Refusal::AskedBefore)
        );
        assert_eq!(take(&mut prompted, camera(2), true), Ok(()));
    }
}
