use super::*;
use crate::system_answer::{
    self, Armed, Booking, BoxFuture, CancelReason, EntryState, Owner, OwnerScope, Presentation,
    Presenter, SystemDialogAnswer,
};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The registry, gate and presenter are process-wide.
static LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

fn run<F: Future>(fut: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(fut)
}

fn booked(files: &[&str]) -> Booking {
    Booking::Booked(SystemDialogAnswer {
        files: files.iter().map(|f| f.to_string()).collect(),
        ..Default::default()
    })
}

fn owner(appid: &str, attempt: u64) -> Owner {
    Owner::attempt(appid, "run-scope", attempt)
}

fn end(appid: &str) {
    system_answer::clear(&owner(appid, 1));
    system_answer::clear(&owner(appid, 2));
    system_answer::drop_dev();
}

/// What the platform hook does: read the answer for `kind`, if any.
async fn hook(kind: &'static str) -> Result<Option<Vec<String>>, Error> {
    Ok(system_answer::take(kind).map(|answer| answer.files))
}

fn none<U>(_: &Result<U, Error>) -> DialogOutcome {
    DialogOutcome::Dismissed
}

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Arm(u64),
    Presented(u64),
    Cancel(u64, Option<String>, CancelReason),
    Complete(String, DialogOutcome),
    Abandon(u64),
}

/// A presenter whose `arm` waits until the test releases it.
#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<Call>>,
    release: tokio::sync::Notify,
    hold: std::sync::atomic::AtomicBool,
    refuse: std::sync::atomic::AtomicBool,
    deny: std::sync::atomic::AtomicBool,
    hold_abandon: std::sync::atomic::AtomicBool,
    reject: std::sync::atomic::AtomicBool,
    hold_complete: std::sync::atomic::AtomicBool,
    abandoned: tokio::sync::Notify,
}

impl Fake {
    fn install() -> Arc<Fake> {
        let fake = Arc::new(Fake::default());
        system_answer::set_presenter(Some(Arc::new(fake.clone())));
        fake
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn push(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
}

impl Presenter for Arc<Fake> {
    fn arm(&self, entry: u64, _: Presentation) -> BoxFuture<'static, Result<Armed, Error>> {
        let fake = self.clone();
        Box::pin(async move {
            fake.push(Call::Arm(entry));
            if fake.hold.load(std::sync::atomic::Ordering::SeqCst) {
                fake.release.notified().await;
            }
            if fake.refuse.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(Error::not_supported("refused"));
            }
            Ok(Armed {
                entry,
                request_id: format!("req-{entry}"),
            })
        })
    }

    fn authorize(&self, _: u64) -> bool {
        !self.deny.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn presented(&self, entry: u64) {
        self.push(Call::Presented(entry));
    }

    fn cancel(&self, entry: u64, armed: Option<&Armed>, why: CancelReason) {
        self.push(Call::Cancel(
            entry,
            armed.map(|armed| armed.request_id.clone()),
            why,
        ));
    }

    fn complete(
        &self,
        armed: Armed,
        outcome: DialogOutcome,
    ) -> BoxFuture<'static, Result<(), Error>> {
        let fake = self.clone();
        Box::pin(async move {
            fake.push(Call::Complete(armed.request_id, outcome));
            if fake.reject.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(Error::invalid_state("not the arranged document"));
            }
            if fake.hold_complete.load(std::sync::atomic::Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            Ok(())
        })
    }

    fn abandon(&self, entry: u64, _: CancelReason) -> BoxFuture<'static, ()> {
        let fake = self.clone();
        Box::pin(async move {
            fake.push(Call::Abandon(entry));
            if fake.hold_abandon.load(std::sync::atomic::Ordering::SeqCst) {
                fake.abandoned.notified().await;
            }
        })
    }
}

#[test]
fn bookings_leave_in_order_and_only_for_their_app() {
    run(async {
        let _lock = LOCK.lock().await;
        system_answer::book("pick.file", owner("fifo.a", 1), booked(&["/a1"])).unwrap();
        system_answer::book("pick.file", owner("fifo.b", 1), booked(&["/b1"])).unwrap();
        system_answer::book("pick.file", owner("fifo.a", 1), booked(&["/a2"])).unwrap();
        let a = |files| async move {
            presented("fifo.a", "pick.file", Value::default, none, || {
                hook("pick.file")
            })
            .await
            .unwrap()
                == files
        };
        assert!(a(Some(vec!["/a1".to_string()])).await);
        assert!(a(Some(vec!["/a2".to_string()])).await);
        // The other app's booking stays for it; this app's dialog goes unanswered.
        assert!(a(None).await);
        let b = presented("fifo.b", "pick.file", Value::default, none, || {
            hook("pick.file")
        })
        .await;
        assert_eq!(b.unwrap(), Some(vec!["/b1".to_string()]));
        end("fifo.a");
        end("fifo.b");
    });
}

#[test]
fn a_scope_never_falls_back_to_another_queue_and_an_unscoped_read_takes_nothing() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        // Empty for this app: the other app's booking is not read.
        system_answer::book("pick.file", owner("fall.other", 1), booked(&["/other"])).unwrap();
        let empty = presented("fall.mine", "pick.file", Value::default, none, || {
            hook("pick.file")
        })
        .await;
        assert_eq!(empty.unwrap(), None);

        // Shown head, booked behind it: the platform reads nothing, the real dialog shows.
        let shown =
            system_answer::book("pick.saveFile", owner("fall.mine", 1), Booking::Shown).unwrap();
        system_answer::book("pick.saveFile", owner("fall.mine", 1), booked(&["/later"])).unwrap();
        let read = presented("fall.mine", "pick.saveFile", Value::default, none, || {
            hook("pick.saveFile")
        })
        .await;
        assert_eq!(read.unwrap(), None);
        assert!(fake.calls().contains(&Call::Presented(shown)));

        // Unscoped: no app is named, so no booking of any app is taken.
        let head =
            system_answer::book("pick.file", owner("fall.unscoped", 1), Booking::Shown).unwrap();
        assert!(system_answer::take("pick.file").is_none());
        assert_eq!(system_answer::state(head), Some(EntryState::Queued));
        let reclaimed = system_answer::reclaim(|o| o.appid == "fall.other");
        assert_eq!(
            reclaimed.unused.len(),
            1,
            "the other app's booking is still its own"
        );
        system_answer::reclaim(|o| o.appid == "fall.unscoped");
        end("fall.mine");
        end("fall.other");
        system_answer::set_presenter(None);
    });
}

#[test]
fn a_booked_answer_the_platform_never_read_and_a_second_read_are_reported_to_the_owner() {
    run(async {
        let _lock = LOCK.lock().await;
        system_answer::book("share", owner("loud", 1), booked(&[])).unwrap();
        presented("loud", "share", Value::default, none, || async {
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        system_answer::book("share", owner("loud", 1), booked(&[])).unwrap();
        presented("loud", "share", Value::default, none, || async {
            assert!(system_answer::take("share").is_some());
            assert!(system_answer::take("share").is_none());
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        let reclaimed =
            system_answer::reclaim(|o| o.of_attempt("run-scope", 1) && o.appid == "loud");
        assert_eq!(
            reclaimed.errors,
            vec![
                "a booked `share` answer was taken but the platform never read it",
                "a second `share` answer was read in one dialog scope",
            ]
        );
        end("loud");
    });
}

#[test]
fn concurrent_callers_never_share_a_booked_answer_and_a_shown_one_is_never_presented_unarmed() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        system_answer::book("pick.file", owner("race", 1), booked(&["/only"])).unwrap();
        let (a, b) = tokio::join!(
            presented("race", "pick.file", Value::default, none, || hook(
                "pick.file"
            )),
            presented("race", "pick.file", Value::default, none, || hook(
                "pick.file"
            )),
        );
        let answered: Vec<_> = [a.unwrap(), b.unwrap()].into_iter().flatten().collect();
        assert_eq!(answered, vec![vec!["/only".to_string()]]);

        let id = system_answer::book("pick.saveFile", owner("race", 1), Booking::Shown).unwrap();
        let ran = std::sync::atomic::AtomicBool::new(false);
        let ran_before_arm = std::sync::atomic::AtomicBool::new(false);
        let call = presented("race", "pick.saveFile", Value::default, none, || async {
            ran_before_arm.store(
                !fake.calls().contains(&Call::Arm(id)),
                std::sync::atomic::Ordering::SeqCst,
            );
            ran.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok::<_, Error>(())
        });
        let other = presented("race", "pick.saveFile", Value::default, none, || {
            hook("pick.saveFile")
        });
        let (first, second) = tokio::join!(call, other);
        first.unwrap();
        assert_eq!(
            second.unwrap(),
            None,
            "the second call found an empty queue"
        );
        assert!(ran.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!ran_before_arm.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(
            fake.calls(),
            vec![
                Call::Arm(id),
                Call::Presented(id),
                Call::Complete(format!("req-{id}"), DialogOutcome::Dismissed)
            ]
        );
        end("race");
        system_answer::set_presenter(None);
    });
}

#[test]
fn a_reclaim_during_arming_refuses_the_presentation_and_cancels_it() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        fake.hold.store(true, std::sync::atomic::Ordering::SeqCst);
        let id =
            system_answer::book("pick.saveFile", owner("arm.reclaim", 1), Booking::Shown).unwrap();
        let ran = std::sync::atomic::AtomicBool::new(false);
        let call = presented(
            "arm.reclaim",
            "pick.saveFile",
            Value::default,
            none,
            || async {
                ran.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok::<_, Error>(())
            },
        );
        let end_attempt = async {
            while !fake.calls().contains(&Call::Arm(id)) {
                tokio::task::yield_now().await;
            }
            let reclaimed = system_answer::reclaim(|o| o.of_attempt("run-scope", 1));
            assert_eq!(reclaimed.revoked, vec![id]);
            fake.release.notify_one();
        };
        let (result, ()) = tokio::join!(call, end_attempt);
        let error = result.unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::INVALID_STATE);
        assert!(
            !ran.load(std::sync::atomic::Ordering::SeqCst),
            "nothing was presented"
        );
        assert_eq!(
            fake.calls(),
            vec![
                Call::Arm(id),
                Call::Cancel(id, Some(format!("req-{id}")), CancelReason::Revoked),
                Call::Abandon(id),
            ]
        );
        assert_eq!(system_answer::state(id), None);
        end("arm.reclaim");
        system_answer::set_presenter(None);
    });
}

#[test]
fn a_refused_arm_and_a_failed_authority_check_present_nothing() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        fake.refuse.store(true, std::sync::atomic::Ordering::SeqCst);
        let refused =
            system_answer::book("pick.saveFile", owner("arm.fail", 1), Booking::Shown).unwrap();
        let result: Result<(), Error> = presented(
            "arm.fail",
            "pick.saveFile",
            Value::default,
            none,
            || async { panic!("presented after a refused arm") },
        )
        .await;
        assert_eq!(
            result.unwrap_err().code(),
            lingxia_error::code::NOT_SUPPORTED
        );
        fake.refuse
            .store(false, std::sync::atomic::Ordering::SeqCst);
        fake.deny.store(true, std::sync::atomic::Ordering::SeqCst);
        let denied =
            system_answer::book("pick.saveFile", owner("arm.fail", 1), Booking::Shown).unwrap();
        let result: Result<(), Error> = presented(
            "arm.fail",
            "pick.saveFile",
            Value::default,
            none,
            || async { panic!("presented after the attempt lost the operator") },
        )
        .await;
        assert_eq!(
            result.unwrap_err().code(),
            lingxia_error::code::INVALID_STATE
        );
        assert_eq!(
            fake.calls(),
            vec![
                Call::Arm(refused),
                Call::Cancel(refused, None, CancelReason::ArmFailed),
                Call::Abandon(refused),
                Call::Arm(denied),
                Call::Cancel(denied, Some(format!("req-{denied}")), CancelReason::Revoked),
                Call::Abandon(denied),
            ]
        );
        end("arm.fail");
        system_answer::set_presenter(None);
    });
}

#[test]
fn a_dropped_presentation_is_cancelled() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        let id = system_answer::book("pick.file.readwrite", owner("dropped", 1), Booking::Shown)
            .unwrap();
        {
            let call = presented(
                "dropped",
                "pick.file.readwrite",
                Value::default,
                none,
                std::future::pending::<Result<(), Error>>,
            );
            // Up to the platform's pending call, then dropped.
            let _ = tokio::time::timeout(Duration::from_millis(50), call).await;
        }
        assert_eq!(
            fake.calls(),
            vec![
                Call::Arm(id),
                Call::Presented(id),
                Call::Cancel(id, Some(format!("req-{id}")), CancelReason::Dropped)
            ]
        );
        assert_eq!(system_answer::state(id), None);
        end("dropped");
        system_answer::set_presenter(None);
    });
}

#[test]
fn real_dialogs_wait_for_a_shown_one_and_booked_answers_do_not() {
    run(async {
        let _lock = LOCK.lock().await;
        let _fake = Fake::install();
        system_answer::book("pick.saveFile", owner("gate.a", 1), Booking::Shown).unwrap();
        system_answer::book("share", owner("gate.b", 1), booked(&[])).unwrap();
        let order = Mutex::new(Vec::new());
        let (up_tx, up_rx) = tokio::sync::oneshot::channel::<()>();
        let (close_tx, close_rx) = tokio::sync::oneshot::channel::<()>();
        let shown = presented("gate.a", "pick.saveFile", Value::default, none, || async {
            let _ = up_tx.send(());
            let _ = close_rx.await;
            order.lock().unwrap().push("shown closed");
            Ok::<_, Error>(())
        });
        let others = async {
            let _ = up_rx.await;
            let booked = presented("gate.b", "share", Value::default, none, || async {
                system_answer::take("share");
                order.lock().unwrap().push("booked answered");
                Ok::<_, Error>(())
            });
            booked.await.unwrap();
            let real = presented("gate.c", "pick.file", Value::default, none, || async {
                order.lock().unwrap().push("real shown");
                Ok::<_, Error>(())
            });
            let close = async {
                tokio::time::sleep(Duration::from_millis(30)).await;
                let _ = close_tx.send(());
            };
            let (real, ()) = tokio::join!(real, close);
            real.unwrap();
        };
        let (shown, ()) = tokio::join!(shown, others);
        shown.unwrap();
        assert_eq!(
            *order.lock().unwrap(),
            ["booked answered", "shown closed", "real shown"]
        );
        end("gate.a");
        end("gate.b");
        system_answer::set_presenter(None);
    });
}

#[test]
fn recordings_and_fixture_files_belong_to_their_owner() {
    run(async {
        let _lock = LOCK.lock().await;
        system_answer::book(
            "pick.file",
            owner("rec", 1),
            Booking::Booked(SystemDialogAnswer {
                data: Some("empty".into()),
                ..Default::default()
            }),
        )
        .unwrap();
        system_answer::book("pick.file", owner("rec", 2), booked(&["/two"])).unwrap();
        let request = crate::traits::file::PickFiles {
            title: None,
            multiple: false,
            start_in: None,
            filters: vec![],
            owner: None,
        };
        let first = presented("rec", "pick.file", Value::default, none, || async {
            system_answer::try_pick_file(&request).unwrap()
        })
        .await
        .unwrap();
        let path = std::path::PathBuf::from(&first.chosen().unwrap()[0].path);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        presented("rec", "pick.file", Value::default, none, || async {
            system_answer::try_pick_file(&request).unwrap()
        })
        .await
        .unwrap();
        assert_eq!(
            system_answer::requests(Some(&owner("rec", 1)), None, false).len(),
            1
        );
        assert_eq!(
            system_answer::requests(Some(&owner("rec", 2)), Some("pick.file"), true).len(),
            1
        );
        assert!(system_answer::requests(Some(&owner("rec", 2)), None, false).is_empty());
        system_answer::clear(&owner("rec", 1));
        assert!(!path.exists(), "the owner's fixture file goes with it");
        assert!(system_answer::requests(Some(&owner("rec", 1)), None, false).is_empty());
        end("rec");
    });
}

#[test]
fn dev_bookings_expire_and_stand_aside_while_a_run_holds_the_operator() {
    run(async {
        let _lock = LOCK.lock().await;
        let expired = Owner {
            appid: "dev.app".into(),
            scope: OwnerScope::Dev {
                expires: Instant::now() - Duration::from_secs(1),
            },
        };
        system_answer::book("pick.file", expired, booked(&["/stale"])).unwrap();
        system_answer::book("pick.file", Owner::dev("dev.app"), booked(&["/dev"])).unwrap();
        // Its own run: an ended run's attempts book nothing more.
        let held = Owner::attempt("dev.app", "run-held", 1);
        system_answer::book("pick.file", held, booked(&["/test"])).unwrap();
        system_answer::hold_run("run-held");
        let read = |_| async {
            presented("dev.app", "pick.file", Value::default, none, || {
                hook("pick.file")
            })
            .await
            .unwrap()
        };
        assert_eq!(
            read(()).await,
            Some(vec!["/test".to_string()]),
            "the run's own answer, not the dev one"
        );
        assert_eq!(read(()).await, None, "the dev booking stands aside");
        system_answer::end_run("run-held");
        assert_eq!(
            read(()).await,
            Some(vec!["/dev".to_string()]),
            "the expired one never answers"
        );
        end("dev.app");
    });
}

#[test]
fn a_booked_save_creates_its_file_in_a_private_directory_and_replaces_nothing() {
    run(async {
        let _lock = LOCK.lock().await;
        let save = |name: &str| crate::traits::file_handle::SaveFileHandle {
            suggested_name: name.into(),
            filters: vec![],
            start_in: None,
            payload: crate::traits::file_handle::SavePayload::Bytes(b"new".to_vec()),
            owner: None,
        };
        system_answer::book("pick.saveFile", owner("save", 1), booked(&[])).unwrap();
        let saved = presented("save", "pick.saveFile", Value::default, none, || async {
            system_answer::try_save_file_handle(&save("notes.md")).unwrap()
        })
        .await
        .unwrap();
        let (opened, _) = saved.chosen().unwrap();
        let path = std::path::PathBuf::from(&opened.grant.0);
        let dir = path.parent().unwrap().to_path_buf();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(
            dir.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("lingxia-booked-save-")
        );

        // A name that is not one normal path component on every platform never reaches the disk.
        for name in [
            "../escape.md",
            "C:victim.md",
            "\\\\server\\share\\a.md",
            "dir\\a.md",
            "a.md:stream",
            "CON",
            "nul.txt",
            "trailing.",
            ".hidden",
        ] {
            system_answer::book("pick.saveFile", owner("save", 1), booked(&[])).unwrap();
            let refused = presented("save", "pick.saveFile", Value::default, none, || async {
                system_answer::try_save_file_handle(&save(name)).unwrap()
            })
            .await;
            assert_eq!(
                refused.unwrap_err().code(),
                lingxia_error::code::INVALID_ARG,
                "{name:?}"
            );
        }

        // A booked target that exists is refused and kept.
        let existing = dir.join("existing.md");
        std::fs::write(&existing, b"keep").unwrap();
        system_answer::book(
            "pick.saveFile",
            owner("save", 1),
            booked(&[existing.to_str().unwrap()]),
        )
        .unwrap();
        let refused = presented("save", "pick.saveFile", Value::default, none, || async {
            system_answer::try_save_file_handle(&save("notes.md")).unwrap()
        })
        .await;
        assert!(refused.is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
        std::fs::remove_file(&existing).unwrap();

        // Replaced behind the booking's back: its cleanup leaves the stranger alone and says so.
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, b"stranger").unwrap();
        let left = system_answer::forget(|other| other.appid == "save");
        assert_eq!(std::fs::read(&path).unwrap(), b"stranger");
        assert!(
            left.len() == 1 && left[0].contains("left in place"),
            "{left:?}"
        );
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        end("save");
    });
}

#[test]
fn a_booked_save_is_removed_with_its_directory_when_its_owner_ends() {
    run(async {
        let _lock = LOCK.lock().await;
        let request = crate::traits::file_handle::SaveFileHandle {
            suggested_name: "gone.md".into(),
            filters: vec![],
            start_in: None,
            payload: crate::traits::file_handle::SavePayload::Bytes(Vec::new()),
            owner: None,
        };
        system_answer::book("pick.saveFile", owner("gone", 1), booked(&[])).unwrap();
        let saved = presented("gone", "pick.saveFile", Value::default, none, || async {
            system_answer::try_save_file_handle(&request).unwrap()
        })
        .await
        .unwrap();
        let path = std::path::PathBuf::from(&saved.chosen().unwrap().0.grant.0);
        system_answer::clear(&owner("gone", 1));
        assert!(!path.exists());
        assert!(
            !path.parent().unwrap().exists(),
            "its private directory goes too"
        );
        end("gone");
    });
}

#[test]
fn a_platform_that_reads_its_answer_when_called_reads_its_own_apps() {
    run(async {
        let _lock = LOCK.lock().await;
        // As Windows `share` does: the answer is read when the call is made, not when polled.
        let eager = || {
            let answer = system_answer::take("share");
            async move { Ok::<_, Error>(answer.map(|a| a.cancel)) }
        };
        system_answer::book(
            "share",
            owner("eager.a", 1),
            Booking::Booked(SystemDialogAnswer {
                cancel: true,
                ..Default::default()
            }),
        )
        .unwrap();
        let other = presented("eager.b", "share", Value::default, none, eager).await;
        assert_eq!(other.unwrap(), None, "another app's call never reads it");
        let mine = presented("eager.a", "share", Value::default, none, eager).await;
        assert_eq!(mine.unwrap(), Some(true));
        end("eager.a");
        end("eager.b");
    });
}

#[test]
fn a_failed_arm_is_abandoned_before_another_dialog_may_present() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        fake.refuse.store(true, std::sync::atomic::Ordering::SeqCst);
        fake.hold_abandon
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let lost =
            system_answer::book("pick.saveFile", owner("abandon.a", 1), Booking::Shown).unwrap();
        let failed = presented(
            "abandon.a",
            "pick.saveFile",
            Value::default,
            none,
            || async { Ok::<_, Error>(()) },
        );
        let next = async {
            // Waits for the gate the abandoning arm still holds.
            tokio::time::sleep(Duration::from_millis(20)).await;
            presented("abandon.b", "pick.file", Value::default, none, || {
                hook("pick.file")
            })
            .await
        };
        let release = async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            assert_eq!(
                fake.calls(),
                vec![
                    Call::Arm(lost),
                    Call::Cancel(lost, None, CancelReason::ArmFailed),
                    Call::Abandon(lost),
                ],
                "the next dialog waits while the abandoned drive is cleared"
            );
            fake.abandoned.notify_one();
        };
        let (failed, next, ()) = tokio::join!(failed, next, release);
        assert!(failed.is_err());
        assert_eq!(next.unwrap(), None);
        end("abandon.a");
        end("abandon.b");
        system_answer::set_presenter(None);
    });
}

#[test]
fn a_presentation_dropped_while_arming_holds_the_gate_until_its_drive_is_gone() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        fake.hold.store(true, std::sync::atomic::Ordering::SeqCst);
        fake.hold_abandon
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let id =
            system_answer::book("pick.saveFile", owner("drop.arm", 1), Booking::Shown).unwrap();
        {
            let call = presented(
                "drop.arm",
                "pick.saveFile",
                Value::default,
                none,
                || async { Ok::<_, Error>(()) },
            );
            // Dropped while `arm` waits on the dev session.
            let _ = tokio::time::timeout(Duration::from_millis(30), call).await;
        }
        let next = presented("drop.next", "pick.file", Value::default, none, || {
            hook("pick.file")
        });
        let release = async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            assert_eq!(
                fake.calls(),
                vec![
                    Call::Arm(id),
                    Call::Cancel(id, None, CancelReason::Dropped),
                    Call::Abandon(id),
                ],
                "the next dialog waits for the dropped drive to be let go"
            );
            fake.abandoned.notify_one();
        };
        let (next, ()) = tokio::join!(next, release);
        assert_eq!(next.unwrap(), None);
        fake.hold.store(false, std::sync::atomic::Ordering::SeqCst);
        end("drop.arm");
        end("drop.next");
        system_answer::set_presenter(None);
    });
}

#[test]
fn a_refused_shown_result_never_reaches_the_caller_and_is_released() {
    run(async {
        let _lock = LOCK.lock().await;
        let fake = Fake::install();
        fake.reject.store(true, std::sync::atomic::Ordering::SeqCst);
        let released = Mutex::new(Vec::new());
        system_answer::book("pick.file.readwrite", owner("refuse", 1), Booking::Shown).unwrap();
        let result = crate::dialog_scope::presented_refusable(
            "refuse",
            "pick.file.readwrite",
            Value::default,
            none,
            || async { Ok::<_, Error>("content://other") },
            |grant| {
                released.lock().unwrap().push(grant);
                async {}
            },
        )
        .await;
        assert_eq!(result.unwrap_err().message(), "not the arranged document");
        assert_eq!(*released.lock().unwrap(), ["content://other"]);

        // A completion that never answers is no verification.
        fake.reject
            .store(false, std::sync::atomic::Ordering::SeqCst);
        fake.hold_complete
            .store(true, std::sync::atomic::Ordering::SeqCst);
        system_answer::book("pick.file.readwrite", owner("refuse", 1), Booking::Shown).unwrap();
        let lost = crate::dialog_scope::presented_refusable(
            "refuse",
            "pick.file.readwrite",
            Value::default,
            none,
            || async { Ok::<_, Error>("content://lost") },
            |grant| {
                released.lock().unwrap().push(grant);
                async {}
            },
        )
        .await;
        assert!(lost.is_err());
        assert_eq!(
            *released.lock().unwrap(),
            ["content://other", "content://lost"]
        );
        fake.hold_complete
            .store(false, std::sync::atomic::Ordering::SeqCst);
        fake.reject.store(true, std::sync::atomic::Ordering::SeqCst);

        // The plain wrap keeps the result: only a caller that can give it back may be refused.
        system_answer::book("pick.file.readwrite", owner("refuse", 1), Booking::Shown).unwrap();
        let kept = presented(
            "refuse",
            "pick.file.readwrite",
            Value::default,
            none,
            || async { Ok::<_, Error>("content://kept") },
        )
        .await;
        assert_eq!(kept.unwrap(), "content://kept");
        end("refuse");
        system_answer::set_presenter(None);
    });
}
