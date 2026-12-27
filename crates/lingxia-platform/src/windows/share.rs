//! The system's share window, asked for on the thread of the app's window.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lingxia_error::Error;
use tokio::sync::oneshot;
use windows::ApplicationModel::DataTransfer::{
    DataPackage, DataRequestedEventArgs, DataTransferManager,
};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Storage::{IStorageItem, StorageFile};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows::Win32::UI::WindowsAndMessaging::{
    GW_OWNER, GetForegroundWindow, GetWindow, GetWindowThreadProcessId,
};
use windows::core::{HSTRING, Interface, Ref};
use windows_collections::IIterable;

use super::file::normalize_file_uri;
use crate::traits::share::{ShareOutcome, ShareRequest};

/// How often the wait looks whether the person is back in the app.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// A choice is reported right after the share window closes; past this none will come.
const BACK_FOR: Duration = Duration::from_secs(2);
/// The first share window of a session can take seconds to come up.
const COMES_WITHIN: Duration = Duration::from_secs(15);

type Answer = Arc<Mutex<Option<oneshot::Sender<ShareOutcome>>>>;

pub(super) async fn share(request: ShareRequest) -> Result<ShareOutcome, Error> {
    let host = Front::look()
        .host()
        .ok_or_else(|| Error::invalid_state("no window of the app is in front".to_string()))?;
    let (tx, mut answered) = oneshot::channel();
    let answer: Answer = Arc::new(Mutex::new(Some(tx)));
    let package = crate::rt::blocking(move || {
        if !DataTransferManager::IsSupported().unwrap_or(false) {
            return Err(Error::invalid_state(
                "this session of the system has no share window".to_string(),
            ));
        }
        package(&request, &answer)
    })
    .await?;
    let shown = show(host, package).await?;

    let mut person = Person::new(Instant::now());
    loop {
        tokio::select! {
            outcome = &mut answered => return Ok(outcome.unwrap_or(ShareOutcome::Unknown)),
            _ = tokio::time::sleep(LOOK_EVERY) => {
                match person.look(Front::look(), Instant::now()) {
                    None => {}
                    Some(left) if left || shown.asked.load(Ordering::Acquire) => {
                        return Ok(ShareOutcome::Unknown);
                    }
                    Some(_) => {
                        return Err(Error::invalid_state("no share window came up".to_string()));
                    }
                }
            }
        }
    }
}

/// Whether the person came back to the app. The system reports a share and a cancel, but not
/// every end, and a call without an answer would keep every other picker closed.
struct Person {
    left: bool,
    in_front_since: Option<Instant>,
}

impl Person {
    fn new(now: Instant) -> Self {
        Self {
            left: false,
            in_front_since: Some(now),
        }
    }

    /// Once the wait is over: whether the person had left the app at all.
    fn look(&mut self, front: Front, now: Instant) -> Option<bool> {
        if !matches!(front, Front::App(_)) {
            // Between two windows the system has none in front.
            self.left |= matches!(front, Front::Other);
            self.in_front_since = None;
            return None;
        }
        let since = *self.in_front_since.get_or_insert(now);
        let enough = if self.left { BACK_FOR } else { COMES_WITHIN };
        (now.duration_since(since) >= enough).then_some(self.left)
    }
}

/// What the person has in front. A float the share began in may close meanwhile, so it is the
/// app that counts and not the window.
#[derive(Clone, Copy)]
enum Front {
    App(isize),
    Other,
    Nothing,
}

impl Front {
    fn look() -> Self {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return Self::Nothing;
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if process == unsafe { GetCurrentProcessId() } {
            Self::App(window.0 as isize)
        } else {
            Self::Other
        }
    }

    /// The host window the one in front belongs to: only that one runs callbacks.
    fn host(self) -> Option<isize> {
        let Self::App(window) = self else {
            return None;
        };
        let mut host = HWND(window as *mut _);
        while let Ok(owner) = unsafe { GetWindow(host, GW_OWNER) } {
            host = owner;
        }
        Some(host.0 as isize)
    }
}

fn package(request: &ShareRequest, answer: &Answer) -> Result<DataPackage, Error> {
    let files = request
        .files
        .iter()
        .map(|file| normalize_file_uri(file))
        .collect::<Result<Vec<_>, _>>()?;
    let fill = || -> windows::core::Result<DataPackage> {
        let package = DataPackage::new()?;
        let (title, text) = words(request, files.first().map(|file| file.as_path()));
        package.Properties()?.SetTitle(&HSTRING::from(title))?;
        if let Some(text) = text {
            package.SetText(&HSTRING::from(text))?;
        }
        if let Some(url) = &request.url {
            package.SetWebLink(&Uri::CreateUri(&HSTRING::from(url.as_str()))?)?;
        }
        if !files.is_empty() {
            let items = files
                .iter()
                .map(|file| {
                    StorageFile::GetFileFromPathAsync(&HSTRING::from(plain_path(file)))?
                        .join()?
                        .cast::<IStorageItem>()
                        .map(Some)
                })
                .collect::<windows::core::Result<Vec<_>>>()?;
            package.SetStorageItemsReadOnly(&IIterable::from(items))?;
        }
        let shared = Arc::clone(answer);
        package.ShareCompleted(&TypedEventHandler::new(move |_, _| {
            settle(&shared, ShareOutcome::Completed);
            Ok(())
        }))?;
        let canceled = Arc::clone(answer);
        package.ShareCanceled(&TypedEventHandler::new(move |_, _| {
            settle(&canceled, ShareOutcome::Dismissed);
            Ok(())
        }))?;
        Ok(package)
    };
    // The system's message may name the file.
    fill().map_err(|err| Error::internal(format!("could not prepare the share: {}", err.code())))
}

fn settle(answer: &Answer, outcome: ShareOutcome) {
    let sender = answer.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(sender) = sender {
        let _ = sender.send(outcome);
    }
}

/// The title, which the share window does not open without, and the text.
fn words<'a>(request: &'a ShareRequest, file: Option<&'a Path>) -> (&'a str, Option<&'a str>) {
    let title = request.title.as_deref();
    let text = request.text.as_deref();
    let name = file
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    let shown = title
        .or(name)
        .or_else(|| text.and_then(|text| text.lines().next()))
        .or(request.url.as_deref())
        .unwrap_or_default();
    let only_title = file.is_none() && request.url.is_none();
    (shown, text.or(title.filter(|_| only_title)))
}

/// `StorageFile` takes no `\\?\` path, which canonicalizing a path gives.
fn plain_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(&path).to_string(),
    }
}

/// The app's answer to the system's question what to share, taken back when dropped.
struct Shown {
    host: isize,
    token: i64,
    /// Set once the system asked what to share, which it does for a window that comes up.
    asked: Arc<AtomicBool>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        let (host, token) = (self.host, self.token);
        let _ = lingxia_windows_contract::post_to_window_thread(
            host,
            Box::new(move || {
                let _ = manager(host).and_then(|(_, manager)| manager.RemoveDataRequested(token));
            }),
        );
    }
}

fn manager(
    host: isize,
) -> windows::core::Result<(IDataTransferManagerInterop, DataTransferManager)> {
    let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager = unsafe { interop.GetForWindow(HWND(host as *mut _)) }?;
    Ok((interop, manager))
}

async fn show(host: isize, package: DataPackage) -> Result<Shown, Error> {
    let (tx, rx) = oneshot::channel();
    let posted = lingxia_windows_contract::post_to_window_thread(
        host,
        Box::new(move || {
            let _ = tx.send(show_on_window_thread(host, package));
        }),
    );
    if !posted {
        return Err(Error::invalid_state(
            "the app's window takes no share window".to_string(),
        ));
    }
    // A window that is not the host's own takes the call and never runs it.
    tokio::time::timeout(COMES_WITHIN, rx)
        .await
        .map_err(|_| Error::invalid_state("the app's window did not answer".to_string()))?
        .map_err(|_| Error::internal("the app's window closed before the share".to_string()))?
        .map_err(|err| Error::internal(format!("the share window did not open: {err}")))
}

fn show_on_window_thread(host: isize, package: DataPackage) -> windows::core::Result<Shown> {
    let (interop, manager) = manager(host)?;
    let asked = Arc::new(AtomicBool::new(false));
    let is_asked = Arc::clone(&asked);
    let token = manager.DataRequested(&TypedEventHandler::new(
        move |_, args: Ref<DataRequestedEventArgs>| {
            is_asked.store(true, Ordering::Release);
            args.ok()?.Request()?.SetData(&package)
        },
    ))?;
    let shown = Shown { host, token, asked };
    unsafe { interop.ShowShareUIForWindow(HWND(host as *mut _)) }?;
    Ok(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(title: Option<&str>, text: Option<&str>, url: Option<&str>) -> ShareRequest {
        ShareRequest {
            title: title.map(str::to_string),
            text: text.map(str::to_string),
            url: url.map(str::to_string),
            files: Vec::new(),
        }
    }

    #[test]
    fn a_share_without_an_answer_ends_once_the_person_is_back_in_any_window_of_the_app() {
        let start = Instant::now();
        let mut person = Person::new(start);
        let mut look = |front, ms| person.look(front, start + Duration::from_millis(ms));
        let (float, window) = (Front::App(1), Front::App(2));
        assert_eq!(look(float, 3_000), None);
        assert_eq!(look(Front::Other, 4_000), None);
        assert_eq!(look(Front::Other, 60_000), None);
        assert_eq!(look(window, 61_000), None);
        assert_eq!(look(Front::Other, 62_000), None);
        assert_eq!(look(window, 63_000), None);
        assert_eq!(look(window, 64_900), None);
        assert_eq!(look(window, 65_000), Some(true));
    }

    #[test]
    fn a_share_window_gets_its_time_to_come_up() {
        let start = Instant::now();
        let mut person = Person::new(start);
        let mut look = |front, secs| person.look(front, start + Duration::from_secs(secs));
        assert_eq!(look(Front::Nothing, 1), None);
        assert_eq!(look(Front::App(1), 2), None);
        assert_eq!(look(Front::App(1), 16), None);
        assert_eq!(look(Front::App(1), 17), Some(false));
    }

    #[test]
    fn every_share_has_a_title_and_a_title_alone_is_the_text() {
        let file = Path::new(r"C:\data\report.pdf");
        assert_eq!(
            words(&request(None, None, None), Some(file)),
            ("report.pdf", None)
        );
        assert_eq!(
            words(&request(Some("Report"), None, None), Some(file)),
            ("Report", None)
        );
        assert_eq!(
            words(&request(Some("Hello"), None, None), None),
            ("Hello", Some("Hello"))
        );
        assert_eq!(
            words(&request(None, Some("One\nTwo"), None), None),
            ("One", Some("One\nTwo"))
        );
        let link = "https://example.com/open";
        assert_eq!(words(&request(None, None, Some(link)), None), (link, None));
    }

    #[test]
    fn a_canonical_path_loses_the_prefix_the_system_refuses() {
        for (path, plain) in [
            (r"\\?\C:\data\a.png", r"C:\data\a.png"),
            (r"\\?\UNC\server\share\a.png", r"\\server\share\a.png"),
            (r"C:\data\a.png", r"C:\data\a.png"),
        ] {
            assert_eq!(plain_path(Path::new(path)), plain);
        }
    }
}
