use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// What the fixture answers; `None` for a request the test wants left hanging.
type Respond = dyn Fn(&str, &HeaderMap) -> Option<Vec<u8>> + Send + Sync;

/// A local HTTP/1.1 origin that counts requests and closes each connection.
struct Origin {
    url: String,
    hits: Arc<AtomicUsize>,
    closed: Arc<tokio::sync::Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl Origin {
    async fn start(
        respond: impl Fn(&str, &HeaderMap) -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let closed = Arc::new(tokio::sync::Notify::new());
        let respond: Arc<Respond> = Arc::new(respond);
        let task = {
            let hits = hits.clone();
            let closed = closed.clone();
            tokio::spawn(async move {
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let hits = hits.clone();
                    let closed = closed.clone();
                    let respond = respond.clone();
                    tokio::spawn(async move {
                        let mut buffer = Vec::new();
                        let mut chunk = [0u8; 1024];
                        while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                            match socket.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                            }
                        }
                        hits.fetch_add(1, Ordering::SeqCst);
                        let text = String::from_utf8_lossy(&buffer).to_string();
                        let mut lines = text.split("\r\n");
                        let path = lines
                            .next()
                            .and_then(|line| line.split(' ').nth(1))
                            .unwrap_or("/")
                            .to_string();
                        let mut headers = HeaderMap::new();
                        for line in lines {
                            if let Some((name, value)) = line.split_once(':')
                                && let (Ok(name), Ok(value)) = (
                                    header::HeaderName::from_bytes(name.trim().as_bytes()),
                                    header::HeaderValue::from_str(value.trim()),
                                )
                            {
                                headers.insert(name, value);
                            }
                        }
                        match respond(&path, &headers) {
                            Some(response) => {
                                let _ = socket.write_all(&response).await;
                                let _ = socket.shutdown().await;
                            }
                            None => {
                                // Hold the request until the client gives up.
                                let _ = socket.read(&mut chunk).await;
                                closed.notify_one();
                            }
                        }
                    });
                }
            })
        };
        Self {
            url,
            hits,
            closed,
            task,
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn response(status: &str, headers: &[&str], body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for header in headers {
        out.push_str(header);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    let mut out = out.into_bytes();
    out.extend_from_slice(body);
    out
}

fn request(origin: &Origin, path: &str) -> FetchRequest {
    let mut request = FetchRequest::new(format!("{}{path}", origin.url), "app");
    request.allow_http = true;
    request.timeout = Duration::from_secs(5);
    request
}

fn store(budget: u64) -> (tempfile_dir::Dir, Arc<Store>) {
    let dir = tempfile_dir::Dir::new();
    let store = Store::open(dir.path(), budget).unwrap();
    (dir, store)
}

/// A unique directory under the system temp dir, removed on drop.
mod tempfile_dir {
    pub struct Dir(std::path::PathBuf);
    impl Dir {
        pub fn new() -> Self {
            let path = std::env::temp_dir().join(format!("lx-store-{}", super::unique()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        pub fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[tokio::test]
async fn a_fresh_entry_is_served_without_a_request() {
    let origin =
        Origin::start(|_, _| Some(response("200 OK", &["Cache-Control: max-age=60"], b"fresh")))
            .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "fresh"
    );
    let mut sink = Vec::new();
    let meta = store
        .fetch_into(request(&origin, "/a"), &mut sink)
        .await
        .unwrap();
    assert_eq!(
        (sink.as_slice(), meta.source),
        (&b"fresh"[..], Source::Fresh)
    );
    assert_eq!(origin.hits(), 1);
}

#[tokio::test]
async fn a_stale_entry_revalidates_and_a_304_serves_the_stored_body() {
    let origin = Origin::start(|_, headers| {
        Some(
            if headers
                .get(header::IF_NONE_MATCH)
                .is_some_and(|v| v == "\"v1\"")
            {
                response(
                    "304 Not Modified",
                    &["ETag: \"v1\"", "Cache-Control: max-age=0"],
                    b"",
                )
            } else {
                response(
                    "200 OK",
                    &["ETag: \"v1\"", "Cache-Control: max-age=0"],
                    b"body",
                )
            },
        )
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "body"
    );
    let mut sink = Vec::new();
    let meta = store
        .fetch_into(request(&origin, "/a"), &mut sink)
        .await
        .unwrap();
    assert_eq!(sink, b"body");
    assert_eq!(meta.source, Source::Revalidated);
    assert_eq!(origin.hits(), 2);
}

#[tokio::test]
async fn a_changed_resource_replaces_the_entry_on_revalidation() {
    let version = Arc::new(AtomicUsize::new(1));
    let served = version.clone();
    let origin = Origin::start(move |_, _| {
        let v = served.load(Ordering::SeqCst);
        Some(response(
            "200 OK",
            &[&format!("ETag: \"v{v}\""), "Cache-Control: max-age=60"],
            format!("v{v}").as_bytes(),
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "v1"
    );
    version.store(2, Ordering::SeqCst);
    let mut revalidate = request(&origin, "/a");
    revalidate.cache = CacheMode::Revalidate;
    assert_eq!(store.fetch_bytes(revalidate).await.unwrap(), "v2");
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "v2"
    );
    assert_eq!(origin.hits(), 2);
}

#[tokio::test]
async fn the_least_recently_used_entries_go_first_and_never_the_one_just_written() {
    let origin = Origin::start(|path, _| {
        let body = if path == "/big" {
            vec![b'x'; 40]
        } else {
            vec![b'x'; 10]
        };
        Some(response("200 OK", &["Cache-Control: max-age=60"], &body))
    })
    .await;
    let (_dir, store) = store(25);
    for path in ["/a", "/b"] {
        store.fetch_bytes(request(&origin, path)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }
    // Reading /a makes /b the oldest.
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    store.fetch_bytes(request(&origin, "/c")).await.unwrap();
    assert_eq!(store.size().unwrap(), 20);
    assert_eq!(origin.hits(), 3);
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    assert_eq!(origin.hits(), 3, "/a was kept");
    store.fetch_bytes(request(&origin, "/b")).await.unwrap();
    assert_eq!(origin.hits(), 4, "/b was evicted");
    // Larger than the whole budget: kept by its own write, everything older goes.
    store.fetch_bytes(request(&origin, "/big")).await.unwrap();
    assert_eq!(store.size().unwrap(), 40);
}

#[tokio::test]
async fn bodies_over_the_limit_fail_whether_declared_or_streamed() {
    let origin = Origin::start(|path, _| {
        Some(if path == "/declared" {
            response("200 OK", &[], &[0; 100])
        } else {
            // No Content-Length: the size is only known while streaming.
            let mut out = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
            out.extend_from_slice(&[0; 100]);
            out
        })
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    for path in ["/declared", "/streamed"] {
        let mut limited = request(&origin, path);
        limited.max_bytes = 50;
        let error = store.fetch_bytes(limited).await.unwrap_err();
        assert_eq!(error.kind, FetchErrorKind::TooLarge, "{path}");
    }
    assert_eq!(store.size().unwrap(), 0);
}

#[tokio::test]
async fn a_request_that_never_answers_times_out() {
    let origin = Origin::start(|_, _| None).await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut slow = request(&origin, "/slow");
    slow.timeout = Duration::from_millis(300);
    let started = std::time::Instant::now();
    let error = store.fetch_bytes(slow).await.unwrap_err();
    assert_eq!(error.kind, FetchErrorKind::Timeout);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn plain_http_needs_an_explicit_allow() {
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let error = store
        .fetch_bytes(FetchRequest::new("http://example.invalid/a", "app"))
        .await
        .unwrap_err();
    assert_eq!(error.kind, FetchErrorKind::InsecureScheme);
}

#[tokio::test]
async fn identical_requests_share_one_transfer() {
    let origin = Origin::start(|_, _| {
        std::thread::sleep(Duration::from_millis(200));
        Some(response(
            "200 OK",
            &["Cache-Control: max-age=60"],
            b"shared",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let fetches: Vec<_> = (0..5)
        .map(|_| {
            let store = store.clone();
            let request = request(&origin, "/a");
            tokio::spawn(async move { store.fetch_bytes(request).await })
        })
        .collect();
    for fetch in fetches {
        assert_eq!(fetch.await.unwrap().unwrap(), "shared");
    }
    assert_eq!(origin.hits(), 1);
}

#[tokio::test]
async fn dropping_the_last_waiter_stops_the_transfer() {
    let origin = Origin::start(|_, _| None).await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let fetch = {
        let store = store.clone();
        let request = request(&origin, "/hang");
        tokio::spawn(async move { store.fetch_bytes(request).await })
    };
    while origin.hits() == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    fetch.abort();
    tokio::time::timeout(Duration::from_secs(3), origin.closed.notified())
        .await
        .expect("the connection closes once nobody waits");
    assert_eq!(store.size().unwrap(), 0);
}

#[tokio::test]
async fn a_stale_entry_serves_when_the_origin_is_gone_only_if_asked() {
    let origin = Origin::start(|_, _| {
        Some(response(
            "200 OK",
            &["ETag: \"v1\"", "Cache-Control: max-age=0"],
            b"kept",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut stale = request(&origin, "/a");
    store.fetch_bytes(stale.clone()).await.unwrap();
    drop(origin);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        store.fetch_bytes(stale.clone()).await.unwrap_err().kind,
        FetchErrorKind::Network
    );
    stale.stale_on_error = true;
    let mut sink = Vec::new();
    let meta = store.fetch_into(stale, &mut sink).await.unwrap();
    assert_eq!(
        (sink.as_slice(), meta.source),
        (&b"kept"[..], Source::StaleOnError)
    );
}

#[tokio::test]
async fn a_body_the_os_removed_is_a_miss_and_the_index_survives_corruption() {
    let origin =
        Origin::start(|_, _| Some(response("200 OK", &["Cache-Control: max-age=60"], b"body")))
            .await;
    let dir = tempfile_dir::Dir::new();
    let store = Store::open(dir.path(), STORE_BUDGET_BYTES).unwrap();
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    std::fs::remove_dir_all(dir.path().join(LAYOUT)).unwrap();
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "body"
    );
    assert_eq!(origin.hits(), 2);
    drop(store);
    std::fs::write(dir.path().join("index.redb"), b"not a database").unwrap();
    let reopened = Store::open(dir.path(), STORE_BUDGET_BYTES).unwrap();
    assert_eq!(reopened.size().unwrap(), 0);
}

#[tokio::test]
async fn bypass_and_no_store_never_populate_the_store() {
    let origin = Origin::start(|path, _| {
        Some(if path == "/private" {
            response("200 OK", &["Cache-Control: no-store"], b"private")
        } else {
            response("200 OK", &["Cache-Control: max-age=60"], b"package")
        })
    })
    .await;
    let (dir, store) = store(STORE_BUDGET_BYTES);
    let target = dir.path().join("package.bin");
    let mut bypass = request(&origin, "/package");
    bypass.cache = CacheMode::Bypass;
    store.fetch_to_path(bypass, &target).await.unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"package");
    assert_eq!(
        store
            .fetch_bytes(request(&origin, "/private"))
            .await
            .unwrap(),
        "private"
    );
    assert_eq!(store.size().unwrap(), 0);
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn partitions_never_share_bytes() {
    let origin =
        Origin::start(|_, _| Some(response("200 OK", &["Cache-Control: max-age=60"], b"body")))
            .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    let mut other = request(&origin, "/a");
    other.partition = "other".into();
    store.fetch_bytes(other).await.unwrap();
    assert_eq!(origin.hits(), 2);
}

#[tokio::test]
async fn a_resumable_download_continues_with_a_range_and_reports_progress() {
    let full: Vec<u8> = (0..100u8).collect();
    let served = full.clone();
    let origin = Origin::start(move |_, headers| {
        Some(
            match headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                Some("bytes=40-") => response(
                    "206 Partial Content",
                    &["Content-Range: bytes 40-99/100"],
                    &served[40..],
                ),
                _ => response("200 OK", &[], &served),
            },
        )
    })
    .await;
    let dir = tempfile_dir::Dir::new();
    let path = dir.path().join("package.zip");
    std::fs::write(partial_path(&path), &full[..40]).unwrap();
    assert_eq!(partial_len(&path), 40);
    let reported = std::sync::Mutex::new(Vec::new());
    let progress = |bytes: u64, total: Option<u64>| reported.lock().unwrap().push((bytes, total));
    let meta = download_to_path(
        &request(&origin, "/package.zip"),
        &path,
        true,
        Some(&progress),
    )
    .await
    .unwrap();
    assert_eq!(meta.size, 100);
    assert_eq!(std::fs::read(&path).unwrap(), full);
    assert!(!partial_path(&path).exists());
    assert_eq!(reported.lock().unwrap().last(), Some(&(100, Some(100))));
}

#[tokio::test]
async fn a_server_that_ignores_the_range_starts_the_body_over() {
    let full: Vec<u8> = (0..50u8).collect();
    let served = full.clone();
    let origin = Origin::start(move |_, _| Some(response("200 OK", &[], &served))).await;
    let dir = tempfile_dir::Dir::new();
    let path = dir.path().join("package.zip");
    std::fs::write(partial_path(&path), b"stale bytes").unwrap();
    download_to_path(&request(&origin, "/package.zip"), &path, true, None)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), full);
}

#[tokio::test]
async fn a_failed_resumable_download_keeps_its_partial_body() {
    let origin = Origin::start(|_, _| {
        // Declares 100 bytes and closes after 10.
        let mut out =
            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n".to_vec();
        out.extend_from_slice(&[7; 10]);
        Some(out)
    })
    .await;
    let dir = tempfile_dir::Dir::new();
    let path = dir.path().join("package.zip");
    assert!(
        download_to_path(&request(&origin, "/p"), &path, true, None)
            .await
            .is_err()
    );
    assert!(!path.exists());
    assert_eq!(partial_len(&path), 10);
}

/// An origin that declares 100 bytes, sends 10 and then stalls until the client leaves.
async fn stalling_origin() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/p", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 1024];
        while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
            match socket.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            }
        }
        let mut out = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n".to_vec();
        out.extend_from_slice(&[7; 10]);
        let _ = socket.write_all(&out).await;
        let _ = socket.read(&mut chunk).await;
    });
    (url, task)
}

#[tokio::test]
async fn a_timed_out_resumable_download_keeps_its_partial_body() {
    let (url, origin) = stalling_origin().await;
    let mut request = FetchRequest::new(url, "app");
    request.allow_http = true;
    request.timeout = Duration::from_millis(500);
    let dir = tempfile_dir::Dir::new();
    let path = dir.path().join("package.zip");
    let error = download_to_path(&request, &path, true, None)
        .await
        .unwrap_err();
    assert_eq!(error.kind, FetchErrorKind::Timeout);
    assert!(!path.exists());
    assert_eq!(partial_len(&path), 10);
    origin.abort();
}

#[tokio::test]
async fn a_canceled_resumable_download_keeps_its_partial_body() {
    let (url, origin) = stalling_origin().await;
    let mut request = FetchRequest::new(url, "app");
    request.allow_http = true;
    request.timeout = Duration::from_secs(5);
    let dir = tempfile_dir::Dir::new();
    let path = dir.path().join("package.zip");
    let received = tokio::sync::Notify::new();
    let progress = |_: u64, _: Option<u64>| received.notify_one();
    tokio::select! {
        _ = download_to_path(&request, &path, true, Some(&progress)) => panic!("the origin never finishes"),
        _ = received.notified() => {}
    }
    assert_eq!(partial_len(&path), 10);
    origin.abort();
}

#[tokio::test]
async fn a_plain_thread_can_fetch_and_wait() {
    let origin = Origin::start(|_, _| {
        Some(response(
            "200 OK",
            &["Cache-Control: max-age=60"],
            b"native",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let request = request(&origin, "/a");
    let bytes = tokio::task::spawn_blocking(move || store.fetch_bytes_blocking(request))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bytes, "native");
}

fn part_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".part"))
        .collect()
}

/// An origin that declares 4 MiB, sends 1 MiB and stalls until the client hangs up.
async fn stalled_origin() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", 4 << 20);
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&vec![7u8; 1 << 20]).await;
                while matches!(socket.read(&mut chunk).await, Ok(n) if n > 0) {}
            });
        }
    });
    (url, task)
}

async fn wait_until(mut done: impl FnMut() -> bool, what: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

#[tokio::test]
async fn a_canceled_transfer_leaves_no_staging_file() {
    let (url, origin) = stalled_origin().await;
    let (dir, store) = store(STORE_BUDGET_BYTES);
    for cache in [CacheMode::Default, CacheMode::Bypass] {
        let mut request = FetchRequest::new(format!("{url}/big"), "app");
        request.allow_http = true;
        request.cache = cache;
        let fetch = {
            let store = store.clone();
            tokio::spawn(async move { store.fetch_bytes(request).await })
        };
        wait_until(|| !part_files(dir.path()).is_empty(), "staging").await;
        fetch.abort();
        wait_until(|| part_files(dir.path()).is_empty(), "cleanup").await;
    }
    origin.abort();
}

#[tokio::test]
async fn opening_a_store_reclaims_its_own_stray_staging_files() {
    let dir = tempfile_dir::Dir::new();
    let key = "a".repeat(64);
    let stray = ["bypass-1-2.part".to_string(), format!("{key}-1-3.part")];
    let foreign = ["notes.part", "package.bin.1-2.part", "x-1-2.part"];
    for name in stray.iter().map(String::as_str).chain(foreign) {
        std::fs::write(dir.path().join(name), b"partial").unwrap();
    }
    let _store = Store::open(dir.path(), STORE_BUDGET_BYTES).unwrap();
    let mut left = part_files(dir.path());
    left.sort();
    let mut expected: Vec<String> = foreign.iter().map(|name| name.to_string()).collect();
    expected.sort();
    assert_eq!(left, expected);
}

#[tokio::test]
async fn clearing_reclaims_stray_staging_files_but_not_live_ones() {
    let (dir, store) = store(STORE_BUDGET_BYTES);
    let pid = std::process::id();
    let live = dir.path().join(format!("bypass-{pid}-999.part"));
    let stray = dir
        .path()
        .join(format!("bypass-{}-0.part", pid.wrapping_add(1)));
    std::fs::write(&live, b"live").unwrap();
    std::fs::write(&stray, b"stray").unwrap();
    assert_eq!(store.clear().unwrap(), 5);
    assert!(live.exists(), "a transfer in flight keeps its staging file");
    assert!(!stray.exists());
}

#[tokio::test]
async fn a_second_store_on_a_live_directory_fails_without_touching_it() {
    let origin =
        Origin::start(|_, _| Some(response("200 OK", &["Cache-Control: max-age=60"], b"body")))
            .await;
    let (dir, store) = store(STORE_BUDGET_BYTES);
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    assert!(Store::open(dir.path(), STORE_BUDGET_BYTES).is_err());
    assert_eq!(store.size().unwrap(), 4);
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "body"
    );
    assert_eq!(origin.hits(), 1, "the live store's entry survived");
}

#[tokio::test]
async fn bypass_fetches_to_sibling_paths_stage_apart() {
    let (stalled, stall) = stalled_origin().await;
    let origin = Origin::start(|_, _| Some(response("200 OK", &[], b"wav"))).await;
    let (dir, store) = store(STORE_BUDGET_BYTES);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mp3 = out.join("a.mp3");
    let wav = out.join("a.wav");
    let first = {
        let store = store.clone();
        let mp3 = mp3.clone();
        let mut slow = FetchRequest::new(format!("{stalled}/a.mp3"), "app");
        slow.allow_http = true;
        slow.cache = CacheMode::Bypass;
        tokio::spawn(async move { store.fetch_to_path(slow, &mp3).await })
    };
    wait_until(|| !part_files(&out).is_empty(), "staging").await;
    let staged = part_files(&out);
    // A shared staging file would let this fetch truncate and rename the slow one's body.
    let mut fast = request(&origin, "/a.wav");
    fast.cache = CacheMode::Bypass;
    store.fetch_to_path(fast, &wav).await.unwrap();
    assert_eq!(std::fs::read(&wav).unwrap(), b"wav");
    assert_eq!(part_files(&out), staged);
    first.abort();
    wait_until(|| part_files(&out).is_empty(), "cleanup").await;
    assert!(!mp3.exists());
    stall.abort();
}

#[tokio::test]
async fn a_response_that_must_not_be_shared_is_never_stored() {
    let origin = Origin::start(|path, _| {
        let header = match path {
            "/cookie" => "Set-Cookie: id=1",
            "/vary" => "Vary: Origin",
            _ => "Cache-Control: private",
        };
        Some(response(
            "200 OK",
            &["Cache-Control: max-age=60", header],
            b"mine",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    for path in ["/cookie", "/vary"] {
        for _ in 0..2 {
            assert_eq!(
                store.fetch_bytes(request(&origin, path)).await.unwrap(),
                "mine"
            );
        }
    }
    assert_eq!(origin.hits(), 4);
    // `private` is kept in an app's own partition, never in a shared one.
    store
        .fetch_bytes(request(&origin, "/private"))
        .await
        .unwrap();
    store
        .fetch_bytes(request(&origin, "/private"))
        .await
        .unwrap();
    assert_eq!(origin.hits(), 5);
    let mut shared = request(&origin, "/private");
    shared.partition = "host:icons".into();
    store.fetch_bytes(shared.clone()).await.unwrap();
    store.fetch_bytes(shared).await.unwrap();
    assert_eq!(origin.hits(), 7);
    assert_eq!(store.size().unwrap(), 4);
}

#[tokio::test]
async fn a_request_with_bespoke_headers_always_asks_the_origin() {
    let origin =
        Origin::start(|_, _| Some(response("200 OK", &["Cache-Control: max-age=60"], b"x"))).await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut asked = request(&origin, "/a");
    asked.headers = vec![("X-Token".into(), "secret".into())];
    store.fetch_bytes(asked.clone()).await.unwrap();
    store.fetch_bytes(asked).await.unwrap();
    assert_eq!(origin.hits(), 2);
    assert_eq!(store.size().unwrap(), 0);
}

#[tokio::test]
async fn a_no_cache_entry_is_not_served_stale() {
    let origin = Origin::start(|_, _| {
        Some(response(
            "200 OK",
            &["ETag: \"v1\"", "Cache-Control: no-cache"],
            b"live",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut asked = request(&origin, "/a");
    asked.stale_on_error = true;
    store.fetch_bytes(asked.clone()).await.unwrap();
    drop(origin);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        store.fetch_bytes(asked).await.unwrap_err().kind,
        FetchErrorKind::Network
    );
}

#[tokio::test]
async fn a_stored_body_answers_only_within_the_askers_limit() {
    let origin =
        Origin::start(|_, _| Some(response("200 OK", &["Cache-Control: max-age=60"], &[7; 64])))
            .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    let mut small = request(&origin, "/a");
    small.max_bytes = 16;
    assert_eq!(
        store.fetch_bytes(small).await.unwrap_err().kind,
        FetchErrorKind::TooLarge
    );
    assert_eq!(origin.hits(), 1);
}

#[tokio::test]
async fn age_spent_on_the_way_counts_against_freshness() {
    let origin = Origin::start(|_, _| {
        Some(response(
            "200 OK",
            &["Cache-Control: max-age=60", "Age: 60"],
            b"old",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    assert_eq!(origin.hits(), 2);
}

#[tokio::test]
async fn a_reader_keeps_the_body_it_found_while_a_newer_one_replaces_it() {
    let version = Arc::new(AtomicUsize::new(1));
    let served = version.clone();
    let origin = Origin::start(move |_, _| {
        let body = format!("version-{}", served.load(Ordering::SeqCst));
        Some(response(
            "200 OK",
            &["Cache-Control: max-age=60"],
            body.as_bytes(),
        ))
    })
    .await;
    let (dir, store) = store(STORE_BUDGET_BYTES);
    store.fetch_bytes(request(&origin, "/a")).await.unwrap();
    let (held, _) = store.fetch_body(request(&origin, "/a")).await.unwrap();
    version.store(2, Ordering::SeqCst);
    let mut again = request(&origin, "/a");
    again.cache = CacheMode::Revalidate;
    assert_eq!(store.fetch_bytes(again).await.unwrap(), "version-2");
    let mut old = String::new();
    held.open()
        .await
        .unwrap()
        .read_to_string(&mut old)
        .await
        .unwrap();
    assert_eq!(old, "version-1");
    drop(held);
    // Reopening drops a body no row names (Windows keeps one a reader held).
    drop(store);
    let store = Store::open(dir.path(), STORE_BUDGET_BYTES).unwrap();
    let bodies = walk_bodies(&dir.path().join(LAYOUT));
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert_eq!(
        store.fetch_bytes(request(&origin, "/a")).await.unwrap(),
        "version-2"
    );
}

fn walk_bodies(root: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|shard| {
            std::fs::read_dir(shard.path())
                .into_iter()
                .flatten()
                .flatten()
        })
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "body"))
        .collect()
}

#[tokio::test]
async fn head_asks_for_the_headers_alone_and_leaves_the_store_alone() {
    let origin = Origin::start(|_, _| {
        Some(
            b"HTTP/1.1 200 OK\r\nContent-Type: model/gltf-binary\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n"
                .to_vec(),
        )
    })
    .await;
    let meta = head(&request(&origin, "/a.glb")).await.unwrap();
    assert_eq!(
        (meta.status, meta.content_type.as_deref(), meta.size),
        (200, Some("model/gltf-binary"), 4096)
    );
    #[cfg(feature = "network-observer")]
    assert!(
        meta.response_headers
            .iter()
            .any(|(k, v)| k == "content-type" && v == "model/gltf-binary")
    );
}

/// Headers may carry credentials: a shipped app neither reports them nor keeps them on disk.
#[tokio::test]
async fn only_a_development_host_keeps_the_answers_headers() {
    let origin = Origin::start(|_, _| {
        Some(response(
            "200 OK",
            &["Cache-Control: max-age=60", "X-Auth-Token: sesame"],
            b"ok",
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut asked = request(&origin, "/kept");
    asked.headers = vec![("accept-language".into(), "en".into())];
    for source in [Source::Network, Source::Fresh] {
        let mut sink = Vec::new();
        let meta = store.fetch_into(asked.clone(), &mut sink).await.unwrap();
        assert_eq!(meta.source, source);
        let observed = cfg!(feature = "network-observer");
        assert_eq!(!meta.request_headers.is_empty(), observed);
        assert_eq!(!meta.response_headers.is_empty(), observed);
    }
    let tx = store.db.begin_read().unwrap();
    let table = tx.open_table(ENTRIES).unwrap();
    for row in table.iter().unwrap() {
        let (_, value) = row.unwrap();
        let row = String::from_utf8_lossy(value.value()).into_owned();
        assert_eq!(
            row.contains("sesame"),
            cfg!(feature = "network-observer"),
            "{row}"
        );
    }
}

#[cfg(feature = "network-observer")]
#[tokio::test]
async fn fetch_meta_carries_headers_across_network_and_cache_hits() {
    let origin = Origin::start(|_, _| {
        Some(response(
            "200 OK",
            &[
                "Content-Type: application/json",
                "Cache-Control: max-age=60",
                "X-Custom-Edge: lax-01",
            ],
            br#"{"ok":true}"#,
        ))
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut first_body = Vec::new();
    let miss = store
        .fetch_into(request(&origin, "/meta.json"), &mut first_body)
        .await
        .unwrap();
    assert_eq!(miss.source, Source::Network);
    assert!(
        miss.request_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
    );
    assert!(
        miss.response_headers
            .iter()
            .any(|(k, v)| k == "x-custom-edge" && v == "lax-01")
    );
    assert!(
        miss.response_headers
            .iter()
            .any(|(k, v)| k == "x-lingxia-cache" && v == "MISS")
    );

    let mut second_body = Vec::new();
    let hit = store
        .fetch_into(request(&origin, "/meta.json"), &mut second_body)
        .await
        .unwrap();
    assert_eq!(hit.source, Source::Fresh);
    assert!(
        hit.response_headers
            .iter()
            .any(|(k, v)| k == "x-custom-edge" && v == "lax-01")
    );
    assert!(
        hit.response_headers
            .iter()
            .any(|(k, v)| k == "x-lingxia-cache" && v == "HIT (fresh)")
    );
}

#[cfg(feature = "network-observer")]
#[tokio::test]
async fn revalidated_304_refreshes_stored_headers_while_preserving_content_type() {
    let origin = Origin::start(|_, headers| {
        Some(
            if headers
                .get(header::IF_NONE_MATCH)
                .is_some_and(|v| v == "\"v1\"")
            {
                response(
                    "304 Not Modified",
                    &[
                        "ETag: \"v1\"",
                        "Cache-Control: max-age=120",
                        "X-Custom-Edge: sfo-02",
                        "Set-Cookie: sid=secret",
                    ],
                    b"",
                )
            } else {
                response(
                    "200 OK",
                    &[
                        "Content-Type: application/json",
                        "ETag: \"v1\"",
                        "Cache-Control: max-age=0",
                        "X-Custom-Edge: lax-01",
                    ],
                    br#"{"ok":true}"#,
                )
            },
        )
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let _ = store
        .fetch_bytes(request(&origin, "/reval.json"))
        .await
        .unwrap();

    let mut sink = Vec::new();
    let reval = store
        .fetch_into(request(&origin, "/reval.json"), &mut sink)
        .await
        .unwrap();
    assert_eq!(reval.source, Source::Revalidated);
    assert!(
        reval
            .response_headers
            .iter()
            .any(|(k, v)| k == "content-type" && v == "application/json")
    );
    assert!(
        reval
            .response_headers
            .iter()
            .any(|(k, v)| k == "x-custom-edge" && v == "sfo-02")
    );
    assert!(
        reval
            .response_headers
            .iter()
            .any(|(k, v)| k == "x-lingxia-cache" && v == "HIT (304 revalidated)")
    );
    assert!(
        !reval
            .response_headers
            .iter()
            .any(|(k, _)| k == "set-cookie")
    );
}

/// What the observer is told of a request names the owner its caller asked for.
#[cfg(feature = "network-observer")]
#[tokio::test]
async fn an_observed_request_carries_its_network_owner() {
    use rong_rt::http::{NetworkEvent, NetworkObserver, set_network_observer};

    #[derive(Default)]
    struct Owners(std::sync::Mutex<Vec<(String, Option<String>)>>);
    impl NetworkObserver for Owners {
        fn on_event(&self, event: NetworkEvent) {
            if let NetworkEvent::RequestStart(start) = event {
                self.0.lock().unwrap().push((
                    start.uri.to_string(),
                    start.owner.map(|owner| owner.as_str().to_string()),
                ));
            }
        }
    }

    let origin = Origin::start(|_, _| Some(response("200 OK", &[], b"ok"))).await;
    let (_dir, store) = store(1 << 20);
    let owners = Arc::new(Owners::default());
    set_network_observer(Some(owners.clone()));
    let mut asked = request(&origin, "/get");
    asked.network_owner = Some("host:view-fetch:app".into());
    store.fetch_bytes(asked).await.unwrap();
    let mut asked = request(&origin, "/head");
    asked.network_owner = Some("host:view-fetch:app".into());
    head(&asked).await.unwrap();
    store
        .fetch_bytes(request(&origin, "/default"))
        .await
        .unwrap();
    set_network_observer(None);

    let seen: Vec<_> = owners
        .0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(url, owner)| {
            let path = url.strip_prefix(&origin.url)?;
            Some((path.to_string(), owner.clone()))
        })
        .collect();
    let view = Some("host:view-fetch:app".to_string());
    assert_eq!(
        seen,
        [
            ("/get".to_string(), view.clone()),
            ("/head".to_string(), view),
            ("/default".to_string(), Some("app".to_string())),
        ]
    );
}

#[tokio::test]
async fn a_redirect_is_followed_without_the_secrets_of_the_first_origin() {
    let target = Origin::start(|path, headers| {
        let clean = path == "/real"
            && !headers.contains_key(header::AUTHORIZATION)
            && headers.contains_key("x-kind");
        Some(match clean {
            true => response("200 OK", &[], b"body"),
            false => response("400 Bad Request", &[], b""),
        })
    })
    .await;
    let location = format!("Location: {}/real", target.url);
    let origin = Origin::start(move |_, headers| {
        Some(match headers.contains_key(header::AUTHORIZATION) {
            true => response("302 Found", &[&location], b"moved"),
            false => response("401 Unauthorized", &[], b""),
        })
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let mut asked = request(&origin, "/image");
    asked.headers = vec![
        ("Authorization".into(), "Bearer 1".into()),
        ("X-Kind".into(), "test".into()),
    ];
    assert_eq!(store.fetch_bytes(asked.clone()).await.unwrap(), "body");
    assert_eq!(head(&asked).await.unwrap().status, 200);
}

#[tokio::test]
async fn an_answer_behind_a_redirect_neither_enters_nor_confirms_the_store() {
    let moved = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let origin = {
        let moved = moved.clone();
        Origin::start(move |path, headers| {
            Some(match (path, moved.load(Ordering::SeqCst)) {
                ("/image", true) => response("301 Moved Permanently", &["Location: /real"], b""),
                ("/image", false) => response(
                    "200 OK",
                    &["Cache-Control: no-cache", "ETag: \"1\""],
                    b"old",
                ),
                _ if headers.contains_key(header::IF_NONE_MATCH) => {
                    response("304 Not Modified", &[], b"")
                }
                _ => response("200 OK", &["Cache-Control: max-age=60"], b"new"),
            })
        })
        .await
    };
    let (_dir, store) = store(STORE_BUDGET_BYTES);
    let image = request(&origin, "/image");
    assert_eq!(store.fetch_bytes(image.clone()).await.unwrap(), "old");
    moved.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        assert_eq!(store.fetch_bytes(image.clone()).await.unwrap(), "new");
    }
    assert_eq!(origin.hits(), 1 + 2 * 2);
}

#[tokio::test]
async fn a_redirect_keeps_the_requests_rules() {
    struct OnlyPort(u16);
    impl NetworkAccessGuard for OnlyPort {
        fn check_access(&self, uri: &http::Uri) -> Result<(), host_http::HttpError> {
            match uri.port_u16() == Some(self.0) {
                true => Ok(()),
                false => Err(host_http::HttpError::access_denied("refused")),
            }
        }
    }
    let target = Origin::start(|_, _| Some(response("200 OK", &[], b"body"))).await;
    let location = format!("Location: {}/", target.url);
    let origin = Origin::start(move |path, _| {
        Some(match path {
            "/loop" => response("302 Found", &["Location: /loop"], b""),
            _ => response("302 Found", &[&location], b""),
        })
    })
    .await;
    let (_dir, store) = store(STORE_BUDGET_BYTES);

    let port = origin.url.rsplit(':').next().unwrap().parse().unwrap();
    for mut guarded in [request(&target, "/"), request(&origin, "/away")] {
        guarded.guard = Some(Arc::new(OnlyPort(port)));
        let error = store.fetch_bytes(guarded).await.unwrap_err();
        assert_eq!(error.kind, FetchErrorKind::Denied);
        assert_eq!(error.message, "refused");
    }
    assert_eq!(target.hits(), 0);

    let error = store
        .fetch_bytes(request(&origin, "/loop"))
        .await
        .unwrap_err();
    assert_eq!(error.kind, FetchErrorKind::Redirect);
    assert_eq!(origin.hits(), 1 + 1 + redirect::MAX_REDIRECTS);
}
