use super::*;
use crate::appservice::ServiceMessage;
use crate::lifecycle::AppServiceEventReason;
use std::sync::mpsc;

struct Fixture {
    manager: LxApps,
    old: Arc<LxApp>,
    workers: Arc<LxAppWorkers>,
    messages: mpsc::Receiver<ServiceMessage>,
    _root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self::with_ack_timeout(Duration::from_secs(3))
    }

    fn with_ack_timeout(ack_timeout: Duration) -> Self {
        Self::on(Platform::phone(), ack_timeout)
    }

    fn on(host: Platform, ack_timeout: Duration) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = Platform::new(
            root.path().join("data").display().to_string(),
            root.path().join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap()
        .with_capabilities(host.capabilities());
        let (workers, messages) = LxAppWorkers::manual_for_test(ack_timeout);
        let manager = LxApps::new(runtime, workers.clone(), 1);
        let appid = format!("app.lingxia.restart.{}", Uuid::new_v4());
        register_synthetic_lxapp(&appid);
        let old = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        old.config().logic = Some(LxAppLogicEntry::Enabled(true));
        workers.create_app_svc(old.clone()).unwrap();
        assert!(matches!(
            messages.try_recv().unwrap(),
            ServiceMessage::CreateAppSvc { .. }
        ));
        manager.lxapp_stack.lock().unwrap().push_back(appid);
        Self {
            manager,
            old,
            workers,
            messages,
            _root: root,
        }
    }

    fn take_ack(&self) -> oneshot::Sender<()> {
        let ServiceMessage::TerminateAppSvc { lxapp, ack_tx, .. } =
            self.messages.try_recv().unwrap()
        else {
            panic!("expected a worker termination request");
        };
        assert!(Arc::ptr_eq(&lxapp, &self.old));
        ack_tx
    }

    fn ensure_replacement(&self) -> Arc<LxApp> {
        let app = self
            .manager
            .ensure_lxapp(self.old.appid.clone(), Channel::Release)
            .unwrap();
        assert_ne!(app.session_id(), self.old.session_id());
        assert!(!app.session.is_retired());
        app.config().logic = Some(LxAppLogicEntry::Enabled(true));
        app
    }
}

fn assert_replaced(manager: &LxApps, old: &LxApp, replacement: &Arc<LxApp>) {
    assert!(old.session.is_retired());
    assert_ne!(replacement.session_id(), old.session_id());
    assert!(!replacement.session.is_retired());
    assert!(Arc::ptr_eq(
        manager.lxapps.get(&old.appid).unwrap().value(),
        replacement
    ));
    assert!(!manager.session_transition_locks.contains_key(&old.appid));
    replacement.config().logic = Some(LxAppLogicEntry::Enabled(true));
}

fn tracked(manager: &LxApps, app: &LxApp) -> bool {
    manager
        .instances
        .lock()
        .unwrap()
        .contains_key(&app.session_id())
}

#[tokio::test]
async fn cold_restart_replays_launch_then_show_only_for_a_shown_app() {
    for shown in [true, false] {
        let f = Fixture::new();
        f.old.set_status(LxAppSessionStatus::Opened);
        f.old.shown.store(shown, Ordering::SeqCst);
        f.old.app_launch_dispatched.store(true, Ordering::SeqCst);
        f.old.launch_settled.send_replace(true);

        f.old.cold_restart_app_service().unwrap();

        let _ack = f.take_ack();
        assert!(matches!(
            f.messages.try_recv().unwrap(),
            ServiceMessage::CreateAppSvc { .. }
        ));
        assert!(matches!(
            f.messages.try_recv().unwrap(),
            ServiceMessage::CallAppSvcEvent {
                event: AppServiceEvent::OnLaunch,
                ..
            }
        ));
        if shown {
            let ServiceMessage::CallAppSvcEvent { event, args, .. } =
                f.messages.try_recv().unwrap()
            else {
                panic!("fresh visible AppSvc must receive onShow after onLaunch");
            };
            assert_eq!(event, AppServiceEvent::OnShow);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&args.unwrap()).unwrap(),
                serde_json::json!({ "reason": "open" })
            );
        }
        assert!(f.messages.try_recv().is_err());
        assert_eq!(f.old.is_shown(), shown);
        assert!(!*f.old.launch_settled.borrow());
    }
}

#[tokio::test]
async fn cold_restart_during_an_open_leaves_the_show_to_that_open() {
    let f = Fixture::new();
    f.old.set_status(LxAppSessionStatus::Opening);
    f.old.shown.store(true, Ordering::SeqCst);

    f.old.cold_restart_app_service().unwrap();

    let _ack = f.take_ack();
    assert!(matches!(
        f.messages.try_recv().unwrap(),
        ServiceMessage::CreateAppSvc { .. }
    ));
    assert!(matches!(
        f.messages.try_recv().unwrap(),
        ServiceMessage::CallAppSvcEvent {
            event: AppServiceEvent::OnLaunch,
            ..
        }
    ));
    assert!(f.messages.try_recv().is_err());
}

#[tokio::test]
async fn cold_restart_refuses_an_app_without_a_live_surface() {
    for status in [
        LxAppSessionStatus::Closed,
        LxAppSessionStatus::Closing,
        LxAppSessionStatus::Restarting,
    ] {
        let f = Fixture::new();
        f.old.set_status(status);
        f.old.shown.store(true, Ordering::SeqCst);

        assert!(f.old.cold_restart_app_service().is_err());
        assert!(f.messages.try_recv().is_err());
    }
}

#[tokio::test]
async fn channel_switch_waits_for_the_only_logic_worker_and_blocks_early_opens() {
    let _host = crate::headless_views();
    let f = Fixture::new();
    let switch = f
        .manager
        .prepare_channel_switch(&f.old.appid, Channel::Draft);
    tokio::pin!(switch);
    assert!(futures::poll!(switch.as_mut()).is_pending());
    let ack = f.take_ack();
    assert!(f.old.session.is_retired());
    assert_eq!(*f.manager.admission.active.borrow(), 0);
    assert!(
        !f.manager
            .session_transition_locks
            .contains_key(&f.old.appid)
    );
    assert!(matches!(
        f.manager.ensure_lxapp(f.old.appid.clone(), Channel::Draft),
        Err(error) if error.is(lingxia_error::code::QUOTA)
    ));
    ack.send(()).unwrap();
    time::timeout(Duration::from_secs(1), switch)
        .await
        .unwrap()
        .unwrap();
    let replacement = f
        .manager
        .ensure_lxapp(f.old.appid.clone(), Channel::Draft)
        .unwrap();
    replacement.config().logic = Some(LxAppLogicEntry::Enabled(true));
    f.workers.create_app_svc(replacement.clone()).unwrap();
    assert!(matches!(
        f.messages.try_recv().unwrap(),
        ServiceMessage::CreateAppSvc { .. }
    ));
    assert_eq!(replacement.release_type(), Channel::Draft);
    assert_ne!(replacement.session_id(), f.old.session_id());
    assert!(f.manager.channel_switches.is_empty());
}

#[tokio::test]
async fn failed_channel_worker_ack_does_not_poison_later_opens() {
    let _host = crate::headless_views();
    let f = Fixture::new();
    let switch = f
        .manager
        .prepare_channel_switch(&f.old.appid, Channel::Draft);
    tokio::pin!(switch);
    assert!(futures::poll!(switch.as_mut()).is_pending());
    drop(f.take_ack());
    time::timeout(Duration::from_secs(1), switch)
        .await
        .unwrap()
        .unwrap();
    assert!(f.manager.channel_switches.is_empty());
    f.manager
        .prepare_channel_switch(&f.old.appid, Channel::Draft)
        .await
        .unwrap();
    let replacement = f
        .manager
        .ensure_lxapp(f.old.appid.clone(), Channel::Draft)
        .unwrap();
    assert_eq!(replacement.release_type(), Channel::Draft);
}

#[tokio::test]
async fn recreate_waits_for_worker_release_and_joins_pending_termination() {
    let f = Fixture::new();
    let restart =
        f.manager
            .recreate_lxapp(f.old.appid.clone(), Channel::Release, f.old.session_id());
    tokio::pin!(restart);
    assert!(futures::poll!(restart.as_mut()).is_pending());
    let ack = f.take_ack();
    let joined = f.workers.terminate_app_svc(f.old.clone()).unwrap();
    assert!(
        f.messages.try_recv().is_err(),
        "repeated termination must join the same request"
    );

    // The context count can reach zero before the worker ACK is processed.
    f.old.logic_contexts.send_replace(0);
    assert!(futures::poll!(restart.as_mut()).is_pending());
    assert!(Arc::ptr_eq(
        f.manager.lxapps.get(&f.old.appid).unwrap().value(),
        &f.old
    ));
    assert!(
        !f.manager
            .session_transition_locks
            .contains_key(&f.old.appid)
    );
    assert!(f.old.presentation_open_lock.try_lock().is_ok());

    ack.send(()).unwrap();
    let replacement = time::timeout(Duration::from_secs(1), restart)
        .await
        .unwrap()
        .unwrap();
    joined.wait().await.unwrap();
    assert_ne!(replacement.session_id(), f.old.session_id());
    assert!(
        !f.manager
            .instances
            .lock()
            .unwrap()
            .contains_key(&f.old.session_id())
    );
    assert!(
        f.manager
            .instances
            .lock()
            .unwrap()
            .contains_key(&replacement.session_id())
    );
    replacement.config().logic = Some(LxAppLogicEntry::Enabled(true));
    f.workers.create_app_svc(replacement.clone()).unwrap();
    let ServiceMessage::CreateAppSvc { lxapp, .. } = f.messages.try_recv().unwrap() else {
        panic!("replacement must acquire the released worker");
    };
    assert!(Arc::ptr_eq(&lxapp, &replacement));
}

#[tokio::test]
async fn restart_still_replaces_the_session_when_ack_closes() {
    let f = Fixture::new();
    let restart =
        f.manager
            .recreate_lxapp(f.old.appid.clone(), Channel::Release, f.old.session_id());
    tokio::pin!(restart);
    assert!(futures::poll!(restart.as_mut()).is_pending());
    drop(f.take_ack());
    let replacement = time::timeout(Duration::from_secs(1), restart)
        .await
        .unwrap()
        .unwrap();
    assert_replaced(&f.manager, &f.old, &replacement);
    assert!(
        matches!(
            f.workers.create_app_svc(replacement),
            Err(error) if error.is(lingxia_error::code::QUOTA)
        ),
        "a missing ACK must keep the worker quarantined"
    );
}

#[tokio::test]
async fn restart_replaces_a_hung_session_and_prunes_it_after_a_late_ack() {
    let f = Fixture::with_ack_timeout(Duration::from_millis(50));
    let restart =
        f.manager
            .recreate_lxapp(f.old.appid.clone(), Channel::Release, f.old.session_id());
    tokio::pin!(restart);
    assert!(futures::poll!(restart.as_mut()).is_pending());
    let ack = f.take_ack();
    let replacement = time::timeout(Duration::from_secs(5), restart)
        .await
        .unwrap()
        .unwrap();
    assert_replaced(&f.manager, &f.old, &replacement);
    assert!(matches!(
        f.workers.create_app_svc(replacement.clone()),
        Err(error) if error.is(lingxia_error::code::QUOTA)
    ));
    // The hung Logic is still live, so a shutdown drain must keep seeing it.
    f.manager.track_instance(&replacement);
    assert!(tracked(&f.manager, &f.old));

    f.old.logic_contexts.send_replace(0);
    ack.send(()).unwrap();
    time::timeout(Duration::from_secs(1), async {
        loop {
            match f.workers.create_app_svc(replacement.clone()) {
                Ok(()) => break,
                Err(error) if error.is(lingxia_error::code::QUOTA) => {
                    tokio::task::yield_now().await
                }
                Err(error) => panic!("unexpected restart error: {error}"),
            }
        }
    })
    .await
    .expect("late ACK must make a later open possible");
    f.manager.track_instance(&replacement);
    assert!(
        !tracked(&f.manager, &f.old),
        "a replaced instance must not outlive its ACK"
    );
    assert!(tracked(&f.manager, &replacement));
}

#[tokio::test]
async fn restart_still_replaces_the_session_when_dispatch_fails() {
    let Fixture {
        manager,
        old,
        messages,
        _root,
        ..
    } = Fixture::new();
    drop(messages);
    let replacement = manager
        .recreate_lxapp(old.appid.clone(), Channel::Release, old.session_id())
        .await
        .unwrap();
    assert_replaced(&manager, &old, &replacement);
}

#[tokio::test]
async fn open_during_the_handoff_gets_a_fresh_session_that_restart_adopts() {
    let f = Fixture::new();
    let restart =
        f.manager
            .recreate_lxapp(f.old.appid.clone(), Channel::Release, f.old.session_id());
    tokio::pin!(restart);
    assert!(futures::poll!(restart.as_mut()).is_pending());
    let ack = f.take_ack();
    let opened = f.ensure_replacement();
    assert!(futures::poll!(restart.as_mut()).is_pending());
    ack.send(()).unwrap();
    let replacement = time::timeout(Duration::from_secs(1), restart)
        .await
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&replacement, &opened));
    assert!(!opened.session.is_cancelled());
}

#[tokio::test]
async fn restart_does_not_hold_admission_while_waiting_for_the_worker() {
    let f = Fixture::new();
    let restart =
        f.manager
            .recreate_lxapp(f.old.appid.clone(), Channel::Release, f.old.session_id());
    tokio::pin!(restart);
    assert!(futures::poll!(restart.as_mut()).is_pending());
    let _ack = f.take_ack();
    assert_eq!(*f.manager.admission.active.borrow(), 0);
}

#[tokio::test]
async fn restart_survives_the_old_session_being_destroyed_during_the_wait() {
    let _host = crate::headless_views();
    for acknowledge in [true, false] {
        let f = Fixture::new();
        let restart =
            f.manager
                .recreate_lxapp(f.old.appid.clone(), Channel::Release, f.old.session_id());
        tokio::pin!(restart);
        assert!(futures::poll!(restart.as_mut()).is_pending());
        let ack = f.take_ack();
        // LRU eviction can pick the retired session while it is still published.
        f.manager
            .with_session_transition(&f.old.appid, || f.manager.destroy_lxapp(&f.old.appid));
        if acknowledge {
            ack.send(()).unwrap();
        } else {
            drop(ack);
        }
        let replacement = time::timeout(Duration::from_secs(1), restart)
            .await
            .unwrap()
            .unwrap();
        assert_replaced(&f.manager, &f.old, &replacement);
        assert!(!replacement.session.is_cancelled());
    }
}

/// The reasons of every `onShow` and `onHide` Logic was told, in order, and each `onOpen`.
fn told(f: &Fixture) -> Vec<String> {
    let mut told = Vec::new();
    while let Ok(message) = f.messages.try_recv() {
        let ServiceMessage::CallAppSvcEvent { event, args, .. } = message else {
            continue;
        };
        match event {
            AppServiceEvent::OnShow | AppServiceEvent::OnHide => {
                let args: serde_json::Value = serde_json::from_str(&args.unwrap()).unwrap();
                told.push(args["reason"].as_str().unwrap().to_owned());
            }
            AppServiceEvent::OnOpen => told.push(event.to_string()),
            _ => {}
        }
    }
    told
}

/// Several tell of one show or hide: the host, an open, a closing main.
#[tokio::test]
async fn a_show_and_a_hide_are_told_once_whoever_tells_and_in_whichever_order() {
    use AppServiceEventReason::*;
    let cases: [(&[AppServiceEventReason], &[&str]); 9] = [
        (&[Foreground, Open, Foreground, Open], &["open"]),
        (&[Open, SwitchBack, Foreground], &["open"]),
        (
            &[Open, Background, Foreground, SwitchBack],
            &["open", "background", "foreground"],
        ),
        (
            &[Open, Background, SwitchBack, Foreground],
            &["open", "background", "switchBack"],
        ),
        (
            &[Open, SwitchAway, Background, Close],
            &["open", "switchAway"],
        ),
        (&[Background, Close], &[]),
        (&[Foreground, Close, Open], &["open"]),
        // A link asks again for an lxapp whose host still opens it.
        (&[SwitchBack, Open], &["open"]),
        (
            &[SwitchBack, SwitchAway, Open],
            &["open", "switchAway", "switchBack"],
        ),
    ];
    for (reasons, expected) in cases {
        let f = Fixture::new();
        f.old.set_status(LxAppSessionStatus::Opened);
        for reason in reasons {
            let event = match reason {
                Open | SwitchBack | Foreground => AppServiceEvent::OnShow,
                Close | SwitchAway | Background => AppServiceEvent::OnHide,
            };
            f.old
                .appservice_notify(event, Some(reason.to_args()))
                .unwrap();
        }
        assert_eq!(told(&f), expected, "{reasons:?}");
    }
}

#[tokio::test]
async fn an_lxapp_is_on_screen_as_it_opens_and_until_it_leaves() {
    use AppServiceEventReason::*;
    let f = Fixture::new();
    f.old.set_status(LxAppSessionStatus::Opened);
    assert!(!f.old.is_on_screen(), "open nowhere");
    f.old.state.lock().unwrap().open_region = Some(LxAppOpenRegion::Main);
    assert!(f.old.is_on_screen(), "still opening");
    for (event, reason, seen) in [
        (AppServiceEvent::OnShow, Open, true),
        (AppServiceEvent::OnHide, Background, false),
        (AppServiceEvent::OnShow, Foreground, true),
        (AppServiceEvent::OnHide, SwitchAway, false),
    ] {
        f.old
            .appservice_notify(event, Some(reason.to_args()))
            .unwrap();
        assert_eq!(f.old.is_on_screen(), seen, "{reason:?}");
    }
    f.old.end_shows();
    assert!(f.old.is_on_screen(), "the next open starts over");
}

#[tokio::test]
async fn a_show_and_a_hide_told_by_two_threads_at_once_take_turns() {
    use AppServiceEventReason::*;
    const ROUNDS: usize = 5_000;
    let f = Fixture::new();
    f.old.set_status(LxAppSessionStatus::Opened);
    let start = Arc::new(std::sync::Barrier::new(2));
    let tells = [
        (AppServiceEvent::OnHide, Background),
        (AppServiceEvent::OnShow, SwitchBack),
    ]
    .map(|(event, reason)| {
        let (app, start) = (f.old.clone(), start.clone());
        std::thread::spawn(move || {
            for _ in 0..ROUNDS {
                start.wait();
                app.appservice_notify(event, Some(reason.to_args()))
                    .unwrap();
            }
        })
    });
    for tell in tells {
        tell.join().unwrap();
    }
    let told = told(&f);
    let twice = told.windows(2).position(|pair| pair[0] == pair[1]);
    assert_eq!(twice, None, "of {}", told.len());
    // One of the two changes the state in each round, whichever comes first.
    assert!(told.len() >= ROUNDS, "{}", told.len());
}

const LANDING: &str = "pages/home/index";
const ASKED: &str = "pages/detail/index";

/// A main in front of the desktop window, which nobody can see while it is `minimized`.
struct Main {
    f: Fixture,
    _window: host_class::Simulated,
}

impl Main {
    fn new(minimized: bool) -> Self {
        let window = host_class::simulate(host_class::HostClass::Desktop);
        let f = Fixture::on(Platform::desktop(), Duration::from_secs(3));
        f.old.config().pages = [("home", LANDING), ("detail", ASKED)]
            .map(|(name, path)| LxAppPageEntry {
                name: name.into(),
                path: path.into(),
            })
            .into();
        let page = PageInstance::new_headless(f.old.appid.clone(), LANDING.into(), &f.old);
        {
            let mut state = f.old.state.lock().unwrap();
            state.open_region = Some(LxAppOpenRegion::Main);
            let mut pages = state.pages_by_id.lock().unwrap();
            pages.insert(page.instance_id_string(), page.clone());
        }
        f.old.front_main_seen(!minimized);
        f.old.set_active_main();
        f.old.takes_front();
        Self { f, _window: window }
    }

    /// The host brings it up at `path`; `meanwhile` runs on another thread, from the moment the
    /// lxapp counts as open.
    fn opens(&self, path: &str, meanwhile: impl FnOnce(&LxApp) + Send + 'static) {
        use crate::delegate::LxAppDelegate;
        let app = self.f.old.clone();
        let other = std::thread::spawn(move || {
            while !app.is_opened() {
                std::hint::spin_loop();
            }
            meanwhile(&app);
        });
        let session = self.f.old.session_id();
        self.f.old.clone().on_lxapp_opened(path.into(), session);
        other.join().unwrap();
    }

    fn leaves_and_returns(&self) {
        let left = Some(AppServiceEventReason::SwitchAway.to_args());
        self.f
            .old
            .appservice_notify(AppServiceEvent::OnHide, left)
            .unwrap();
        self.f.old.enter_front();
    }
}

impl Drop for Main {
    fn drop(&mut self) {
        self.f.old.front_main_seen(true);
        self.f.old.close_main_surface(&self.f.old.appid, "test");
    }
}

/// A macOS host brings up a main it declares in front first and opens it then; the main's
/// entrance is told from another thread, at any moment of that open.
#[tokio::test]
async fn a_hosts_open_is_heard_before_its_show_whenever_the_entrance_comes() {
    let _host = crate::headless_views();
    for round in 0..200 {
        let main = Main::new(false);
        main.opens(&format!("{ASKED}?id=1"), LxApp::enter_front);
        assert_eq!(told(&main.f), ["onOpen", "open"], "round {round}");
    }
}

/// The window comes into sight at any moment of an open, on another thread.
#[tokio::test]
async fn a_hosts_open_is_heard_once_whenever_the_window_is_seen() {
    let _host = crate::headless_views();
    for round in 0..400 {
        let main = Main::new(true);
        main.opens(LANDING, move |app| {
            for _ in 0..round * 20 {
                std::hint::spin_loop();
            }
            app.front_main_seen(true);
            app.enter_front();
        });
        assert_eq!(told(&main.f), ["open"], "round {round}");
    }
}

#[tokio::test]
async fn a_hosts_open_nobody_sees_is_heard_with_the_window() {
    let _host = crate::headless_views();
    let main = Main::new(true);
    main.opens(&format!("{ASKED}?id=1"), |_| {});
    assert_eq!(told(&main.f), ["onOpen"]);
    main.f.old.front_main_seen(true);
    main.f.old.enter_front();
    main.leaves_and_returns();
    assert_eq!(told(&main.f), ["open", "switchAway", "switchBack"]);
}

/// However a host's open went, the lxapp hears the next switch away from it and back.
#[tokio::test]
async fn a_switch_after_a_hosts_open_is_heard() {
    let _host = crate::headless_views();
    let nowhere = "pages/nowhere/index";
    for (path, named_by, stale) in [
        (LANDING, PageNamedBy::HostCode, false),
        (LANDING, PageNamedBy::HostConfig, false),
        (LANDING, PageNamedBy::Runtime, false),
        (ASKED, PageNamedBy::Runtime, false),
        ("", PageNamedBy::HostCode, false),
        (nowhere, PageNamedBy::HostCode, false),
        (LANDING, PageNamedBy::HostCode, true),
    ] {
        let main = Main::new(false);
        let session = main.f.old.session_id();
        let open = |session| {
            let app = main.f.old.clone();
            app.opened_by_host(path.into(), session, named_by)
        };
        open(session);
        if stale {
            assert_eq!(open(session + 1), "");
        }
        main.leaves_and_returns();
        assert_eq!(
            told(&main.f),
            ["open", "switchAway", "switchBack"],
            "{path:?}, named by: {named_by:?}, stale: {stale}"
        );
    }
}

#[tokio::test]
async fn an_lxapp_a_closing_main_reveals_shows_once_when_its_host_reenters_it_too() {
    use AppServiceEventReason::*;
    for reveal_first in [true, false] {
        let f = Fixture::new();
        f.old.set_status(LxAppSessionStatus::Opened);
        let show = |reason: AppServiceEventReason, reveal| {
            let args = Some(reason.to_args());
            f.old
                .notify_app_service(AppServiceEvent::OnShow, args, reveal)
                .unwrap()
        };
        show(Open, false);
        let left = Some(SwitchAway.to_args());
        f.old
            .appservice_notify(AppServiceEvent::OnHide, left)
            .unwrap();
        show(SwitchBack, reveal_first);
        show(SwitchBack, !reveal_first);
        assert_eq!(told(&f), ["open", "switchAway", "switchBack"]);
    }
}

/// An lxapp that was opened and, if `behind`, left for another main.
fn opened(behind: bool) -> Fixture {
    let f = Fixture::new();
    f.old.set_status(LxAppSessionStatus::Opened);
    let open = Some(AppServiceEventReason::Open.to_args());
    f.old
        .appservice_notify(AppServiceEvent::OnShow, open)
        .unwrap();
    if behind {
        let left = Some(AppServiceEventReason::SwitchAway.to_args());
        f.old
            .appservice_notify(AppServiceEvent::OnHide, left)
            .unwrap();
    }
    f
}

/// Its main comes in front, told from another thread that found it open.
fn enters(app: &LxApp) {
    let args = Some(AppServiceEventReason::SwitchBack.to_args());
    app.notify_app_service(AppServiceEvent::OnShow, args, true)
        .unwrap();
}

#[tokio::test]
async fn an_lxapp_hears_nothing_after_its_close_when_its_main_comes_in_front() {
    let _host = crate::headless_views();
    for (behind, expected) in [(false, ["open", "close"]), (true, ["open", "switchAway"])] {
        let f = opened(behind);
        let session = f.old.session_id();
        assert!(f.old.begin_programmatic_close(session));
        enters(&f.old);
        f.old.shutdown().unwrap();
        enters(&f.old);
        f.old.complete_programmatic_close(session);
        enters(&f.old);
        assert_eq!(told(&f), expected, "behind: {behind}");
        assert!(!f.old.is_shown());
    }
}

/// Logic saves on every `onHide`, so a show the close overtakes is followed by one.
#[tokio::test]
async fn a_close_and_an_entrance_at_once_leave_no_show_without_a_hide() {
    for round in 0..200 {
        let f = opened(true);
        let start = Arc::new(std::sync::Barrier::new(2));
        let entrance = std::thread::spawn({
            let (app, start) = (f.old.clone(), start.clone());
            move || {
                start.wait();
                enters(&app);
            }
        });
        start.wait();
        assert!(f.old.begin_programmatic_close(f.old.session_id()));
        entrance.join().unwrap();
        let told = told(&f);
        assert_ne!(told.last().unwrap(), "switchBack", "round {round}");
    }
}
