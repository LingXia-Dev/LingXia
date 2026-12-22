//! Listening and long jobs: [`Subscription`] and [`Job`]. Dropping either one
//! stops what it stands for.

use lingxia_error::Error;
use lingxia_messaging::CallbackResult;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// Values arrive in order; drop to unsubscribe.
#[must_use = "dropping a subscription unsubscribes"]
pub struct Subscription<T> {
    rx: mpsc::UnboundedReceiver<T>,
    _guard: DropGuard,
}

impl<T> Subscription<T> {
    /// A subscription fed through `tx`; `on_drop` runs once when it is dropped.
    pub fn channel(on_drop: impl FnOnce() + Send + 'static) -> (mpsc::UnboundedSender<T>, Self) {
        let (tx, rx) = mpsc::unbounded_channel();
        (
            tx,
            Self {
                rx,
                _guard: DropGuard(Some(Box::new(on_drop))),
            },
        )
    }

    /// The next value, or `None` once the source has ended.
    pub async fn next(&mut self) -> Option<T> {
        self.rx.recv().await
    }

    /// The next value if one is already waiting.
    pub fn try_next(&mut self) -> Option<T> {
        self.rx.try_recv().ok()
    }

    /// Wait for the next value on a thread that is not running async code.
    pub fn blocking_next(&mut self) -> Option<T> {
        self.rx.blocking_recv()
    }
}

impl<T: Send + 'static> Subscription<T> {
    /// Run `handler` for each value on the LingXia executor until the returned
    /// guard is dropped.
    pub fn for_each(mut self, handler: impl Fn(T) + Send + 'static) -> TaskGuard {
        let task = crate::rt::spawn(async move {
            while let Some(value) = self.next().await {
                handler(value);
            }
        });
        TaskGuard(task)
    }
}

/// Aborts its task when dropped.
#[must_use = "dropping the guard stops the task"]
pub struct TaskGuard(Option<tokio::task::JoinHandle<()>>);

impl Drop for TaskGuard {
    fn drop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

struct DropGuard(Option<Box<dyn FnOnce() + Send>>);

impl Drop for DropGuard {
    fn drop(&mut self) {
        if let Some(on_drop) = self.0.take() {
            on_drop();
        }
    }
}

type Cancel = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

/// A long job: progress while it runs, then its result. Dropping it before it
/// finishes cancels the work.
#[must_use = "dropping a job cancels it"]
pub struct Job<P, T> {
    progress: Subscription<P>,
    done: oneshot::Receiver<Result<T, Error>>,
    cancel: Cancel,
}

/// Cancels a [`Job`] from elsewhere; a no-op once it has finished or been cancelled.
#[derive(Clone)]
pub struct JobCanceler(Cancel);

impl JobCanceler {
    pub fn cancel(&self) {
        run_cancel(&self.0);
    }
}

fn run_cancel(cancel: &Cancel) {
    let cancel = cancel.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(cancel) = cancel {
        cancel();
    }
}

fn disarm(cancel: &Cancel) {
    cancel.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// The platform's half of a [`Job`].
pub struct JobSender<P, T> {
    pub progress: mpsc::UnboundedSender<P>,
    pub done: oneshot::Sender<Result<T, Error>>,
}

impl<P, T> Job<P, T> {
    /// A job and the sender the platform reports through. `cancel` runs when
    /// the job is dropped before its result was taken.
    pub fn channel(cancel: impl FnOnce() + Send + 'static) -> (JobSender<P, T>, Self) {
        let (progress_tx, progress) = Subscription::channel(|| {});
        let (done_tx, done) = oneshot::channel();
        (
            JobSender {
                progress: progress_tx,
                done: done_tx,
            },
            Self {
                progress,
                done,
                cancel: Arc::new(Mutex::new(Some(Box::new(cancel)))),
            },
        )
    }

    pub fn progress(&mut self) -> &mut Subscription<P> {
        &mut self.progress
    }

    pub fn canceler(&self) -> JobCanceler {
        JobCanceler(self.cancel.clone())
    }

    /// The progress stream and the result, apart. Dropping the returned
    /// future before it resolves cancels the job.
    pub fn split(
        mut self,
    ) -> (
        Subscription<P>,
        impl std::future::Future<Output = Result<T, Error>>,
    ) {
        let progress = std::mem::replace(&mut self.progress, Subscription::channel(|| {}).1);
        (progress, self.finish())
    }

    /// The result. Progress still queued is dropped.
    pub async fn finish(mut self) -> Result<T, Error> {
        let result = (&mut self.done)
            .await
            .unwrap_or_else(|_| Err(Error::internal("the job ended without a result")));
        disarm(&self.cancel);
        result
    }
}

impl<P, T> Drop for Job<P, T> {
    fn drop(&mut self) {
        run_cancel(&self.cancel);
    }
}

/// One native listener shared by every subscriber: the first subscriber starts
/// it, the last one to leave stops it, and a late subscriber is handed the
/// latest value at once, as a native listener hands a new one the current state.
pub(crate) struct Broadcast<T> {
    state: Mutex<BroadcastState<T>>,
}

/// Stops the native source for the id it started under.
type StopNative = fn(u64) -> Result<(), Error>;

struct BroadcastState<T> {
    next: u64,
    subscribers: BTreeMap<u64, mpsc::UnboundedSender<T>>,
    native: Option<(u64, StopNative)>,
    latest: Option<T>,
}

impl<T: Clone + Send + 'static> Broadcast<T> {
    pub(crate) const fn new() -> Self {
        Self {
            state: Mutex::new(BroadcastState {
                next: 0,
                subscribers: BTreeMap::new(),
                native: None,
                latest: None,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BroadcastState<T>> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Subscribe. `start` registers the native listener under a callback id on
    /// first use; `stop` removes it after the last subscriber leaves; `parse`
    /// turns a native report into a value, `None` to skip it.
    pub(crate) fn subscribe(
        &'static self,
        parse: fn(CallbackResult) -> Option<T>,
        start: impl FnOnce(u64) -> Result<(), Error>,
        stop: StopNative,
    ) -> Result<Subscription<T>, Error> {
        let mut state = self.lock();
        if state.native.is_none() {
            let callback_id = lingxia_messaging::register_handler(move |result| {
                if let Some(value) = parse(result) {
                    self.deliver(value);
                }
            });
            // Registered before `start`, so a report the native side sends
            // while starting is not lost.
            state.native = Some((callback_id, stop));
            drop(state);
            if let Err(error) = start(callback_id) {
                lingxia_messaging::remove_callback(callback_id);
                self.lock().native = None;
                return Err(error);
            }
            state = self.lock();
        }
        let id = state.next;
        state.next += 1;
        let (tx, subscription) = Subscription::channel(move || self.leave(id));
        if let Some(latest) = &state.latest {
            let _ = tx.send(latest.clone());
        }
        state.subscribers.insert(id, tx);
        Ok(subscription)
    }

    fn deliver(&self, value: T) {
        let mut state = self.lock();
        state
            .subscribers
            .retain(|_, tx| tx.send(value.clone()).is_ok());
        state.latest = Some(value);
    }

    fn leave(&self, id: u64) {
        let native = {
            let mut state = self.lock();
            state.subscribers.remove(&id);
            if !state.subscribers.is_empty() {
                return;
            }
            state.latest = None;
            state.native.take()
        };
        if let Some((callback_id, stop)) = native {
            if let Err(error) = stop(callback_id) {
                log::warn!("removing a native listener failed: {error}");
            }
            lingxia_messaging::remove_callback(callback_id);
        }
    }
}

/// A [`Job`] backed by a native progress stream and a native completion
/// callback. `start` hands both callback ids to the platform; `cancel` runs
/// with the completion id when the job is cancelled. `parse_done` gets `None`
/// when the completion callback went away unanswered (a cancelled job).
pub(crate) fn native_job<P: Send + 'static, T: Send + 'static>(
    parse_progress: fn(String) -> Option<P>,
    parse_done: fn(Option<CallbackResult>) -> Result<T, Error>,
    start: impl FnOnce(u64, u64) -> Result<(), Error>,
    cancel: impl FnOnce(u64) + Send + 'static,
) -> Result<Job<P, T>, Error> {
    let (progress_id, mut progress_rx) = lingxia_messaging::get_stream_callback();
    let (done_id, done_rx) = lingxia_messaging::get_callback();
    if let Err(error) = start(progress_id, done_id) {
        lingxia_messaging::remove_callback(progress_id);
        lingxia_messaging::remove_callback(done_id);
        return Err(error);
    }
    let (sender, job) = Job::channel(move || {
        cancel(done_id);
        lingxia_messaging::remove_callback(progress_id);
        lingxia_messaging::remove_callback(done_id);
    });
    let JobSender { progress, done } = sender;
    crate::rt::spawn(async move {
        let mut done_rx = done_rx;
        let result = loop {
            tokio::select! {
                biased;
                Some(report) = progress_rx.recv() => {
                    if let CallbackResult::Success(json) = report
                        && let Some(value) = parse_progress(json)
                    {
                        let _ = progress.send(value);
                    }
                }
                result = &mut done_rx => break result,
            }
        };
        lingxia_messaging::remove_callback(progress_id);
        let _ = done.send(parse_done(result.ok()));
    });
    Ok(job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static STARTS: AtomicUsize = AtomicUsize::new(0);
    static STOPS: AtomicUsize = AtomicUsize::new(0);
    static LISTENER: Broadcast<String> = Broadcast::new();

    fn parse(result: CallbackResult) -> Option<String> {
        match result {
            CallbackResult::Success(json) => Some(json),
            CallbackResult::Error(_) => None,
        }
    }

    fn stop(_: u64) -> Result<(), Error> {
        STOPS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    #[test]
    fn one_native_listener_serves_every_subscriber() {
        let mut native = 0;
        let mut first = LISTENER
            .subscribe(
                parse,
                |id| {
                    STARTS.fetch_add(1, Ordering::SeqCst);
                    native = id;
                    Ok(())
                },
                stop,
            )
            .unwrap();
        assert!(lingxia_messaging::invoke_callback(native, Ok("a".into())));
        let mut second = LISTENER
            .subscribe(parse, |_| unreachable!("already started"), stop)
            .unwrap();
        assert_eq!(first.try_next().as_deref(), Some("a"));
        assert_eq!(
            second.try_next().as_deref(),
            Some("a"),
            "a late subscriber gets the latest"
        );
        lingxia_messaging::invoke_callback(native, Ok("b".into()));
        assert_eq!(first.try_next().as_deref(), Some("b"));
        drop(first);
        assert_eq!(STOPS.load(Ordering::SeqCst), 0);
        assert_eq!(second.try_next().as_deref(), Some("b"));
        drop(second);
        assert_eq!(STARTS.load(Ordering::SeqCst), 1);
        assert_eq!(STOPS.load(Ordering::SeqCst), 1);
        assert!(!lingxia_messaging::invoke_callback(native, Ok("c".into())));
    }
}
