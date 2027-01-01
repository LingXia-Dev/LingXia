//! `lingxia theme preview`: the current lxapp in the Runner under its theme, one key per look.

use anyhow::{Context, Result, anyhow, bail};
use console::{Key, Term};
use lingxia_control_protocol::dev_session::broker;
use lingxia_control_protocol::dev_session::{
    DEV_SESSION_PROTOCOL_VERSION, DevSessionMessage, DevSessionRole, capabilities,
};
use lingxia_control_protocol::{ControlRequest, methods};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tungstenite::Error as WsError;
use tungstenite::protocol::Message;

use super::{THEME_PATH, load_lxapp, shown_host};
use crate::commands::dev::attach::{connect_host, send_message};

/// Each look as the Runner sets it: its name, the appearance and the contrast.
const LOOKS: [(&str, &str, &str); 4] = [
    ("light", "light", "standard"),
    ("dark", "dark", "standard"),
    ("high-contrast-light", "light", "high"),
    ("high-contrast-dark", "dark", "high"),
];

pub fn run() -> Result<()> {
    if !Path::new("lxapp.json").is_file() {
        bail!("run `lingxia theme preview` in an lxapp to preview its pages");
    }
    let message = preview_message(Path::new("."))?;
    let mut dev = Command::new(std::env::current_exe()?)
        .arg("dev")
        .stdin(Stdio::null())
        .spawn()
        .context("Failed to start `lingxia dev`")?;
    let result = drive(&mut dev, &message);
    let _ = dev.kill();
    let _ = dev.wait();
    result
}

fn preview_message(root: &Path) -> Result<String> {
    let own = root.join(THEME_PATH);
    let name = if own.is_file() {
        load_lxapp(Some(&own))?;
        THEME_PATH.to_owned()
    } else if let Some((path, _)) = crate::commands::dev::runner_theme(root)? {
        shown_host(&path)
    } else {
        "the default theme".to_owned()
    };
    Ok(format!("Previewing {name}."))
}

fn drive(dev: &mut Child, message: &str) -> Result<()> {
    let ws_url = session(dev)?;
    let mut look = 0;
    // The Runner registers before its window connects, so the first look waits for it.
    let first = Instant::now() + Duration::from_secs(120);
    while let Err(error) = set(&ws_url, look) {
        if Instant::now() >= first || dev.try_wait()?.is_some() {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!(
        "{message} Space or Enter for the next look, 1-4 for light, dark, high-contrast light, high-contrast dark. Press q to quit."
    );
    println!("  {}", LOOKS[look].0);
    let term = Term::stdout();
    loop {
        look = match term.read_key()? {
            Key::Enter | Key::Char(' ') => (look + 1) % LOOKS.len(),
            Key::Char(digit @ '1'..='4') => digit as usize - '1' as usize,
            Key::Char('q') | Key::Escape => return Ok(()),
            _ => continue,
        };
        set(&ws_url, look)?;
        println!("  {}", LOOKS[look].0);
    }
}

/// The dev websocket of the session `dev` registers.
fn session(dev: &mut Child) -> Result<String> {
    loop {
        if let Some(status) = dev.try_wait()? {
            bail!("`lingxia dev` exited ({status}) before its session was ready");
        }
        if let Some(session) = broker::list_sessions()?
            .into_iter()
            .find(|session| session.pid == dev.id())
        {
            return Ok(session.ws_url);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn set(ws_url: &str, look: usize) -> Result<()> {
    let (_, appearance, contrast) = LOOKS[look];
    let mut websocket = connect_host(ws_url)?;
    send_message(
        &mut websocket,
        &DevSessionMessage::Hello {
            version: DEV_SESSION_PROTOCOL_VERSION,
            role: DevSessionRole::Controller,
            capabilities: vec![capabilities::REQUESTS.to_string()],
            build: None,
        },
    )?;
    let id = uuid::Uuid::new_v4().to_string();
    send_message(
        &mut websocket,
        &DevSessionMessage::Request(ControlRequest {
            id: id.clone(),
            method: methods::runner::SET.to_string(),
            params: Some(serde_json::json!({ "appearance": appearance, "contrast": contrast })),
        }),
    )?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match websocket.read() {
            Ok(Message::Text(text)) => {
                let Ok(DevSessionMessage::Response(response)) = serde_json::from_str(&text) else {
                    continue;
                };
                if response.id == id {
                    let _ = websocket.close(None);
                    return response
                        .error
                        .map_or(Ok(()), |error| Err(anyhow!(error.message)));
                }
            }
            Ok(_) => {}
            // The socket reads with a short timeout; a quiet one is not a lost one.
            Err(WsError::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(error.into()),
        }
    }
    bail!("the Runner did not answer runner.set")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LingXiaConfig;
    use std::fs;

    #[test]
    fn preview_names_the_theme_on_the_pages() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let app = root.join("home");
        fs::create_dir(&app).unwrap();
        fs::write(app.join("lxapp.json"), r#"{"appId":"home"}"#).unwrap();
        assert_eq!(
            preview_message(&app).unwrap(),
            "Previewing the default theme."
        );
        LingXiaConfig::new_android("demo", "com.example.demo", "home")
            .save(&root)
            .unwrap();
        let theme = root.join("themes/ocean.json");
        fs::create_dir(root.join("themes")).unwrap();
        fs::write(&theme, "{}").unwrap();
        assert_eq!(
            preview_message(&app).unwrap(),
            format!("Previewing {}.", shown_host(&theme))
        );
        #[cfg(unix)]
        {
            use crate::commands::template_provider::test_support;

            let _home = test_support::use_home(&root);
            test_support::install(&root, &app, &[]);
            let template = root.join(".lingxia/templates/example");
            let file = template.join("ink.json");
            fs::write(&file, "{}").unwrap();
            fs::write(
                template.join("lingxia-template.json"),
                r#"{"name":"example","template":"template","host":{"theme":"ink.json"}}"#,
            )
            .unwrap();
            assert_eq!(
                preview_message(&app).unwrap(),
                format!("Previewing {}.", shown_host(&file))
            );
        }
        fs::write(app.join(THEME_PATH), "{}").unwrap();
        assert_eq!(preview_message(&app).unwrap(), "Previewing theme.json.");
    }
}
