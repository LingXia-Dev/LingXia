use super::{THEME_PATH, missing, owner_of, shown_host};
use crate::commands::dev::{self, HostSource};
use crate::config::HOST_CONFIG_FILE;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use lingxia_control_protocol::methods;
use serde_json::{Value, json};
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const APP_ID: &str = "theme-preview";
const LOOKS: [(&str, &str, &str); 4] = [
    ("light", "light", "standard"),
    ("dark", "dark", "standard"),
    ("high-contrast-light", "light", "high"),
    ("high-contrast-dark", "dark", "high"),
];
const POLL: Duration = Duration::from_millis(100);

pub(crate) struct Preview {
    pub(crate) source: Option<HostSource>,
    message: String,
    shots: Option<PathBuf>,
}

fn select(root: &Path, file: Option<&Path>) -> Result<Option<HostSource>> {
    let own = root.join(THEME_PATH);
    let host = root.join(HOST_CONFIG_FILE).is_file();
    let app = root.join("lxapp.json").is_file();
    let path = match file {
        Some(path) => root.join(path),
        None if !host && own.is_file() => own,
        None if host || app => return HostSource::resolve(root),
        None => return Ok(None),
    };
    if !path.is_file() {
        bail!("{}", missing(&path));
    }
    let path = dunce::canonicalize(path)?;
    Ok(Some(match owner_of(&path) {
        super::Owner::Lxapp => HostSource::LxApp(path),
        super::Owner::Host => HostSource::File(path),
    }))
}

impl Preview {
    fn new(root: &Path, file: Option<&Path>, shots: Option<PathBuf>) -> Result<Self> {
        let source = select(root, file)?;
        let theme = source.as_ref().map(HostSource::load).transpose()?.flatten();
        let name = match theme {
            Some((path, _)) if path == root.join(THEME_PATH) => THEME_PATH.to_owned(),
            Some((path, _)) => shown_host(&path),
            None => "the default theme".to_owned(),
        };
        Ok(Self {
            source,
            message: format!("Previewing {name}."),
            shots,
        })
    }

    pub(crate) fn drive(
        self,
        mut running: impl FnMut() -> Result<bool>,
        connected: impl Fn() -> bool,
        mut request: impl FnMut(&str, Value) -> Result<Value>,
    ) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            ensure!(running()?, "Stopped before the sample appeared");
            if connected() {
                // The dev bridge can connect before the Runner has opened its first page.
                match visible("workspace", &mut request) {
                    Ok(()) => break,
                    Err(error)
                        if Instant::now() >= deadline
                            || format!("{error:#}").contains("E_PAGE_FAILED") =>
                    {
                        return Err(error);
                    }
                    Err(_) => {}
                }
            }
            ensure!(
                Instant::now() < deadline,
                "Runner did not present the sample"
            );
            std::thread::sleep(POLL);
        }
        println!("{}", self.message);
        if let Some(dir) = self.shots {
            for (index, (name, ..)) in LOOKS.iter().enumerate() {
                let path = dir.join(format!("{name}.png"));
                ensure!(running()?, "Stopped before writing {}", path.display());
                let capture = show(index, &mut request).and_then(|()| {
                    still(&mut request).with_context(|| format!("capturing {name}"))
                });
                ensure!(running()?, "Stopped before writing {}", path.display());
                save(&path, &capture?).with_context(|| format!("writing {}", path.display()))?;
            }
            return Ok(());
        }

        let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        if terminal {
            println!(
                "Space or Enter for the next look, 1-4 for light, dark, high-contrast light, high-contrast dark. Press q to quit."
            );
        } else {
            println!("Close the window to quit.");
        }
        key_loop(
            running,
            || {
                if terminal {
                    read_key()
                } else {
                    std::thread::sleep(POLL);
                    Ok(None)
                }
            },
            |index| show(index, &mut request),
        )
    }
}

fn key_loop(
    mut running: impl FnMut() -> Result<bool>,
    mut read: impl FnMut() -> Result<Option<char>>,
    mut show: impl FnMut(usize) -> Result<()>,
) -> Result<()> {
    let mut look = 0;
    let mut changed = true;
    while running()? {
        if changed {
            if let Err(error) = show(look) {
                return if running()? { Err(error) } else { Ok(()) };
            }
            changed = false;
        }
        look = match read()? {
            Some('\r' | '\n' | ' ') => (look + 1) % LOOKS.len(),
            Some(digit @ '1'..='4') => digit as usize - '1' as usize,
            Some('q' | '\x1b' | '\x03') => break,
            _ => continue,
        };
        changed = true;
    }
    Ok(())
}

#[cfg(unix)]
fn read_key() -> Result<Option<char>> {
    use libc::STDIN_FILENO as FD;
    use std::io::Error;

    struct Restore(libc::termios);
    impl Drop for Restore {
        fn drop(&mut self) {
            unsafe { libc::tcsetattr(FD, libc::TCSANOW, &self.0) };
        }
    }

    // macOS ttys need select. Leave output processing and signal handling alone.
    unsafe {
        let mut mode = std::mem::zeroed();
        if libc::tcgetattr(FD, &mut mode) < 0 {
            return Err(Error::last_os_error().into());
        }
        let _restore = Restore(mode);
        mode.c_lflag &= !(libc::ICANON | libc::ECHO);
        mode.c_cc[libc::VMIN] = 0;
        mode.c_cc[libc::VTIME] = 0;
        if libc::tcsetattr(FD, libc::TCSANOW, &mode) < 0 {
            return Err(Error::last_os_error().into());
        }
        let mut input = std::mem::zeroed();
        libc::FD_SET(FD, &mut input);
        let mut timeout = libc::timeval {
            tv_sec: 0,
            tv_usec: POLL.as_micros() as _,
        };
        let mut bytes = [0u8; 16];
        let null = std::ptr::null_mut();
        match libc::select(FD + 1, &mut input, null, null, &mut timeout) {
            0 => return Ok(None),
            1 => match libc::read(FD, bytes.as_mut_ptr().cast(), bytes.len()) {
                -1 => {}
                0 => return Ok(None),
                // An arrow or function key: Escape with more behind it.
                2.. if bytes[0] == 0x1b => return Ok(None),
                _ => return Ok(Some(bytes[0] as char)),
            },
            _ => {}
        }
        let error = Error::last_os_error();
        if error.kind() == std::io::ErrorKind::Interrupted {
            Ok(None)
        } else {
            Err(error.into())
        }
    }
}

#[cfg(windows)]
fn read_key() -> Result<Option<char>> {
    use windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Console::{
        GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW, STD_INPUT_HANDLE,
    };
    use windows::Win32::System::Threading::WaitForSingleObject;

    // A mouse or resize event can also wake the console. Consume just the ready record.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE)?;
        match WaitForSingleObject(input, POLL.as_millis() as u32) {
            WAIT_TIMEOUT => return Ok(None),
            WAIT_OBJECT_0 => {}
            _ => return Err(std::io::Error::last_os_error().into()),
        }
        let mut events = [INPUT_RECORD::default()];
        let mut count = 0;
        ReadConsoleInputW(input, &mut events, &mut count)?;
        if count == 1 && u32::from(events[0].EventType) == KEY_EVENT {
            let key = events[0].Event.KeyEvent;
            if key.bKeyDown.as_bool() {
                return Ok(char::from_u32(key.uChar.UnicodeChar.into()));
            }
        }
        Ok(None)
    }
}

fn show(index: usize, request: &mut impl FnMut(&str, Value) -> Result<Value>) -> Result<()> {
    let (name, appearance, contrast) = LOOKS[index];
    request(
        methods::runner::SET,
        json!({ "appearance": appearance, "contrast": contrast }),
    )
    .with_context(|| format!("setting {name}"))?;
    // GPU queries read the presented frame, while runner.set only acknowledges the preference.
    let id = format!("sample-{name}");
    let deadline = Instant::now() + Duration::from_secs(15);
    while let Err(error) = visible(&id, request) {
        let why = error.root_cause().to_string();
        if !why.starts_with("timed out")
            || why.contains("E_PAGE_FAILED")
            || Instant::now() >= deadline
        {
            return Err(error);
        }
    }
    println!("  {name}");
    Ok(())
}

fn visible(id: &str, request: &mut impl FnMut(&str, Value) -> Result<Value>) -> Result<()> {
    request(
        methods::lxapp_page::WAIT,
        json!({
            "appid": APP_ID,
            "selector": format!(r#"[data-testid="{id}"]"#),
            "state": "visible", "timeout_ms": 750
        }),
    )
    .with_context(|| format!("waiting for {id}"))?;
    Ok(())
}

/// The page once two pictures in a row are the same: colors move to a new look over some frames.
fn still(request: &mut impl FnMut(&str, Value) -> Result<Value>) -> Result<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last = Vec::new();
    loop {
        let result = request(methods::lxapp_page::SCREENSHOT, json!({"appid": APP_ID}))?;
        let data = result["image"]["data"]
            .as_str()
            .context("missing screenshot")?;
        let bytes = STANDARD.decode(data)?;
        if bytes == last {
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?;
            return Ok(bytes);
        }
        ensure!(Instant::now() < deadline, "the sample keeps changing");
        last = bytes;
        std::thread::sleep(POLL);
    }
}

fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    // Replace the directory entry so a link cannot redirect a write to an unrelated file.
    let mut output = tempfile::Builder::new()
        .make_in(path.parent().unwrap(), |temp| fs::File::create_new(temp))?;
    output.write_all(bytes)?;
    output.persist(path)?;
    Ok(())
}

fn bundle(root: &Path) -> Result<()> {
    let manifest = json!({
        "appId": APP_ID, "appName": "Theme preview", "version": "1.0.0",
        "minRuntime": crate::versions::min_runtime_floor(),
        "languages": ["en-US", "zh-CN"], "renderer": "gpu", "logic": false,
        "pages": [{"name": "home", "path": "pages/home/index.js"}]
    });
    let page = root.join("pages/home");
    fs::create_dir_all(&page)?;
    fs::write(root.join("lxapp.json"), serde_json::to_vec(&manifest)?)?;
    fs::write(page.join("index.json"), r#"{"navigationBar":"none"}"#)?;
    fs::write(page.join("index.js"), include_bytes!("sample.js"))?;
    ensure!(
        crate::lxapp::is_built_bundle_dir(root),
        "invalid built sample"
    );
    Ok(())
}

pub fn run(file: Option<PathBuf>, shots: Option<PathBuf>) -> Result<()> {
    ensure!(
        cfg!(any(target_os = "macos", windows)),
        "The LingXia Runner needs macOS or Windows."
    );
    let preview = Preview::new(&std::env::current_dir()?, file.as_deref(), shots)?;
    if let Some(dir) = &preview.shots {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let dir = tempfile::Builder::new()
        .prefix("theme-preview-")
        .tempdir()?;
    let root = dunce::canonicalize(dir.path())?;
    bundle(&root)?;
    let result = dev::preview_theme(root, preview);
    result.and(dir.close().context("removing the preview project"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LingXiaConfig;
    use std::fs;

    #[test]
    fn preview_accepts_a_file_and_shots_independently() {
        use crate::cli::{Cli, Commands};
        use clap::Parser;

        for file in [None, Some("ink.json")] {
            for shots in [false, true] {
                let mut args = vec!["lingxia", "theme", "preview"];
                args.extend(file);
                if shots {
                    args.extend(["--shots", "out"]);
                }
                let Commands::Theme {
                    command:
                        crate::theme::ThemeCommand::Preview {
                            file: path,
                            shots: dir,
                        },
                } = Cli::try_parse_from(args).unwrap().command
                else {
                    panic!("expected theme preview");
                };
                assert_eq!(path.as_deref(), file.map(Path::new));
                assert_eq!(dir.as_deref(), shots.then_some(Path::new("out")));
            }
        }
    }

    #[test]
    fn preview_names_the_theme_on_the_pages() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let app = root.join("home");
        fs::create_dir(&app).unwrap();
        fs::write(app.join("lxapp.json"), r#"{"appId":"home"}"#).unwrap();
        assert_eq!(
            Preview::new(&app, None, None).unwrap().message,
            "Previewing the default theme."
        );
        LingXiaConfig::new_android("demo", "com.example.demo", "home")
            .save(&root)
            .unwrap();
        let theme = root.join("themes/ocean.json");
        fs::create_dir(root.join("themes")).unwrap();
        fs::write(&theme, "{}").unwrap();
        assert_eq!(
            Preview::new(&app, None, None).unwrap().message,
            format!("Previewing {}.", shown_host(&theme))
        );
        #[cfg(unix)]
        let _home = crate::commands::template_provider::test_support::use_home(&root);
        #[cfg(unix)]
        {
            use crate::commands::template_provider::test_support;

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
                Preview::new(&app, None, None).unwrap().message,
                format!("Previewing {}.", shown_host(&file))
            );
        }
        fs::write(app.join(THEME_PATH), "{}").unwrap();
        assert_eq!(
            Preview::new(&app, None, None).unwrap().message,
            "Previewing theme.json."
        );
    }

    #[test]
    fn local_theme_also_works_alone_and_in_a_plugin() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        fs::write(root.join(THEME_PATH), "{}").unwrap();
        assert!(
            matches!(select(&root, None).unwrap(), Some(HostSource::File(path)) if path == root.join(THEME_PATH))
        );
        fs::write(root.join("lxplugin.json"), "{}").unwrap();
        assert!(
            matches!(select(&root, None).unwrap(), Some(HostSource::LxApp(path)) if path == root.join(THEME_PATH))
        );
    }

    #[test]
    fn explicit_file_wins_over_the_selected_host_theme() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        fs::write(root.join(THEME_PATH), "unrelated").unwrap();
        let mut host = LingXiaConfig::new_android("demo", "com.example.demo", "home");
        host.theme = Some(serde_json::from_value(json!("second")).unwrap());
        host.save(&root).unwrap();
        fs::create_dir(root.join("themes")).unwrap();
        for id in ["first", "second"] {
            fs::write(root.join(format!("themes/{id}.json")), "{}").unwrap();
        }
        for (file, expected) in [(None, "second"), (Some("themes/first.json"), "first")] {
            let preview = Preview::new(&root, file.map(Path::new), None).unwrap();
            let (path, _) = preview.source.unwrap().load().unwrap().unwrap();
            assert_eq!(path, root.join(format!("themes/{expected}.json")));
        }
    }

    #[test]
    fn own_theme_inherits_the_host_font_and_its_file() {
        use crate::theme::test_font::TestFont;

        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        LingXiaConfig::new_android("demo", "com.example.demo", "home")
            .save(&root)
            .unwrap();
        let app = root.join("home");
        fs::create_dir(&app).unwrap();
        fs::write(app.join("lxapp.json"), r#"{"appId":"home"}"#).unwrap();
        fs::write(app.join(THEME_PATH), "{}").unwrap();
        fs::create_dir(root.join("themes")).unwrap();
        fs::write(
            root.join("themes/ink.json"),
            r#"{"font":{"sans":"./ink.ttf"}}"#,
        )
        .unwrap();
        let font = TestFont::new("Ink", "abc", 600).bytes();
        fs::write(root.join("themes/ink.ttf"), &font).unwrap();
        let source = select(&app, None).unwrap().unwrap();
        let (path, theme) = source.load().unwrap().unwrap();
        assert_eq!(path, app.join(THEME_PATH));
        assert_eq!(theme.font.files().next(), Some(&theme.fonts[0].name));
        assert_eq!(theme.fonts[0].read().unwrap(), font);
    }

    #[test]
    fn closing_during_a_poll_ignores_even_a_ready_key() {
        for key in [None, Some('2')] {
            let open = std::cell::Cell::new(true);
            let mut shown = Vec::new();
            key_loop(
                || Ok(open.get()),
                || {
                    open.set(false);
                    Ok(key)
                },
                |index| {
                    shown.push(index);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(shown, [0]);
        }
    }

    #[test]
    fn keys_pick_and_cycle_looks_and_quit_cleanly() {
        for quit in ['q', '\x1b', '\x03'] {
            let mut keys = ['2', '1', '3', '4', ' ', '\r', '\n', quit].into_iter();
            let mut shown = Vec::new();
            key_loop(
                || Ok(true),
                || Ok(Some(keys.next().unwrap())),
                |index| {
                    shown.push(index);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(shown, [0, 1, 0, 2, 3, 0, 1, 2]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn saving_replaces_a_link_with_a_regular_picture_under_the_umask() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("original");
        let path = dir.path().join("light.png");
        fs::write(&target, b"old").unwrap();
        symlink(&target, &path).unwrap();
        save(&path, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&path).unwrap(), b"new");
        let mode = |file| fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode(&path), mode(&target));
    }

    #[test]
    fn bad_input_names_the_file_before_launch() {
        let dir = tempfile::tempdir().unwrap();
        let file = Path::new("sample.json");
        for text in [
            None,
            Some("plain text"),
            Some(r#"{"appId":"home"}"#),
            Some(r#"{"accent":"invalid"}"#),
            Some(r#"{"extends":"missing.json"}"#),
        ] {
            if let Some(text) = text {
                fs::write(dir.path().join(file), text).unwrap();
            }
            let error = Preview::new(dir.path(), Some(file), None).err().unwrap();
            assert!(format!("{error:#}").contains("sample.json"), "{error:#}");
        }
    }

    #[test]
    fn bundle_is_ready_without_a_project_or_compiler() {
        let dir = tempfile::tempdir().unwrap();
        bundle(dir.path()).unwrap();
        assert!(crate::lxapp::is_built_bundle_dir(dir.path()));
        assert!(!dir.path().join(THEME_PATH).exists());
    }

    fn png(index: u8) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([index, 0, 0, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn shots_wait_for_each_presented_look_and_replace_only_the_four_files() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path();
        let names = ["light", "dark", "high-contrast-light", "high-contrast-dark"];
        for name in names.into_iter().chain(["other"]) {
            fs::write(out.join(format!("{name}.png")), b"old").unwrap();
        }
        let mut index = 0;
        let mut pending = None;
        let mut drawn = false;
        let mut taken = 0;
        let preview = Preview::new(out, None, Some(out.to_owned())).unwrap();
        preview
            .drive(
                || Ok(true),
                || true,
                |method, params| {
                    match method {
                        methods::runner::SET => {
                            assert!(pending.is_none());
                            let prefix = if params["contrast"] == "high" {
                                "high-contrast-"
                            } else {
                                ""
                            };
                            let name =
                                format!("{prefix}{}", params["appearance"].as_str().unwrap());
                            assert_eq!(name, names[index]);
                            pending = Some(name);
                        }
                        methods::lxapp_page::WAIT => {
                            assert_eq!(params["appid"], APP_ID);
                            assert_eq!(params["state"], "visible");
                            assert!(params["timeout_ms"].as_u64().unwrap() <= 1000);
                            if let Some(name) = &pending {
                                assert_eq!(
                                    params["selector"],
                                    format!(r#"[data-testid="sample-{name}"]"#)
                                );
                                drawn = true;
                            } else {
                                assert_eq!(params["selector"], r#"[data-testid="workspace"]"#);
                            }
                        }
                        methods::lxapp_page::SCREENSHOT => {
                            assert_eq!(params["appid"], APP_ID);
                            assert!(drawn && pending.is_some());
                            taken += 1;
                            // Two frames on the way to the look, then the look itself.
                            let shade = if taken < 3 { 100 + taken } else { index as u8 };
                            if taken == 4 {
                                (drawn, pending, taken) = (false, None, 0);
                                index += 1;
                            }
                            return Ok(json!({"image":{"data":STANDARD.encode(png(shade))}}));
                        }
                        _ => panic!("{method}"),
                    }
                    Ok(Value::Null)
                },
            )
            .unwrap();
        assert_eq!(index, 4);
        for (index, name) in names.iter().enumerate() {
            assert_eq!(
                fs::read(out.join(format!("{name}.png"))).unwrap(),
                png(index as u8)
            );
        }
        assert_eq!(fs::read(out.join("other.png")).unwrap(), b"old");
        assert_eq!(fs::read_dir(out).unwrap().count(), 5);
    }

    #[test]
    fn stopping_names_what_was_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let stopped = |mut live: bool| {
            Preview::new(dir.path(), None, Some(dir.path().to_owned()))
                .unwrap()
                .drive(
                    || Ok(std::mem::take(&mut live)),
                    || true,
                    |_, _| Ok(Value::Null),
                )
                .unwrap_err()
                .to_string()
        };
        assert_eq!(stopped(false), "Stopped before the sample appeared");
        assert_eq!(
            stopped(true),
            format!(
                "Stopped before writing {}",
                dir.path().join("light.png").display()
            )
        );
    }

    #[test]
    fn startup_asks_for_a_short_wait_and_does_not_retry_a_failed_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut asked = 0;
        let error = Preview::new(dir.path(), None, None)
            .unwrap()
            .drive(
                || Ok(true),
                || true,
                |_, params| {
                    assert!(params["timeout_ms"].as_u64().unwrap() <= 1000);
                    asked += 1;
                    bail!("timed out; last evaluation error: E_PAGE_FAILED: VIEW_COMPAT")
                },
            )
            .unwrap_err();
        assert_eq!(asked, 1);
        assert!(format!("{error:#}").contains("VIEW_COMPAT"));
    }

    #[test]
    fn stale_output_cannot_mask_a_missing_capture_or_failed_wait() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("light.png");
        fs::write(&old, b"old").unwrap();
        for fail_wait in [false, true] {
            let preview = Preview::new(dir.path(), None, Some(dir.path().to_owned())).unwrap();
            let result = preview.drive(
                || Ok(true),
                || true,
                |method, params| {
                    if fail_wait
                        && method == methods::lxapp_page::WAIT
                        && params["selector"] == r#"[data-testid="sample-light"]"#
                    {
                        bail!("never drawn");
                    }
                    if method == methods::lxapp_page::SCREENSHOT {
                        assert!(!fail_wait);
                    }
                    Ok(Value::Null)
                },
            );
            assert!(result.is_err());
            assert_eq!(fs::read(&old).unwrap(), b"old");
        }
    }
}
