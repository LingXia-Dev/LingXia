use super::watch::{MAX_QUEUED_EVENTS, WATCH_LEASE};
use super::*;
use bytes::Bytes;
use rong_rt::http::{NetworkBodyChunk, NetworkOwner, NetworkRequestEnd, NetworkRequestId};
use std::io::Write as _;

const APP: &str = "app";

fn rid(id: u64) -> NetworkRequestId {
    NetworkRequestId::from_u64(id)
}

fn start_event(id: u64, owner: Option<&str>, kind: &str, url: &str) -> NetworkEvent {
    let kind = match kind {
        "fetch" => NetworkRequestKind::Fetch,
        "sse" => NetworkRequestKind::Sse,
        "download" => NetworkRequestKind::Download,
        _ => NetworkRequestKind::Other,
    };
    let mut start =
        NetworkRequestStart::new(rid(id), kind, http::Method::GET, url.parse().unwrap());
    start.owner = owner.map(NetworkOwner::new);
    start.headers = headers(&[("accept", "*/*"), ("authorization", "Bearer sk-live")]);
    NetworkEvent::RequestStart(start)
}

fn headers(pairs: &[(&str, &str)]) -> http::HeaderMap {
    pairs
        .iter()
        .map(|(name, value)| {
            (
                http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                http::HeaderValue::from_str(value).unwrap(),
            )
        })
        .collect()
}

fn fetch(state: &mut State, id: u64, url: &str) {
    state.apply(start_event(id, Some(APP), "fetch", url), false, 0);
}

fn head(state: &mut State, id: u64, status: u16, pairs: &[(&str, &str)]) {
    state.apply(
        NetworkEvent::ResponseHead(NetworkResponseHead::new(
            rid(id),
            http::StatusCode::from_u16(status).unwrap(),
            http::Version::HTTP_11,
            headers(pairs),
            Duration::from_millis(12),
        )),
        false,
        0,
    );
}

fn request_chunk(state: &mut State, id: u64, bytes: Bytes) {
    state.apply(
        NetworkEvent::RequestBodyChunk(NetworkBodyChunk::new(rid(id), bytes, Instant::now())),
        false,
        0,
    );
}

fn chunk_at(state: &mut State, id: u64, bytes: &[u8], at: Instant) {
    state.apply(
        NetworkEvent::ResponseBodyChunk(NetworkBodyChunk::new(
            rid(id),
            Bytes::copy_from_slice(bytes),
            at,
        )),
        false,
        0,
    );
}

fn chunk(state: &mut State, id: u64, bytes: &[u8]) {
    chunk_at(state, id, bytes, Instant::now());
}

fn end_event(id: u64, outcome: NetworkOutcome) -> NetworkEvent {
    NetworkEvent::RequestEnd(NetworkRequestEnd::new(
        rid(id),
        outcome,
        0,
        Duration::from_millis(30),
    ))
}

fn end(state: &mut State, id: u64, outcome: NetworkOutcome) {
    state.apply(end_event(id, outcome), false, 0);
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn recording(appid: Option<&str>) -> State {
    let mut state = State::new();
    state
        .start(DEV_SESSION_OWNER, appid.map(str::to_string), None)
        .unwrap();
    state
}

#[test]
fn a_record_follows_its_events_and_shows_a_gzip_body_decoded() {
    let mut state = recording(Some(APP));
    fetch(&mut state, 1, "https://api.test/me?token=abc");
    request_chunk(
        &mut state,
        1,
        Bytes::from_static(b"{\"password\":\"p\",\"q\":1}"),
    );
    // Events of an unknown request change nothing.
    chunk(&mut state, 99, b"stray");
    let body = br#"{"user":"ada","access_token":"secret"}"#;
    let wire = gzip(body);
    head(
        &mut state,
        1,
        200,
        &[
            ("content-type", "application/json"),
            ("content-encoding", "gzip"),
            ("set-cookie", "sid=1"),
        ],
    );
    chunk(&mut state, 1, &wire[..5]);
    chunk(&mut state, 1, &wire[5..]);
    end(&mut state, 1, NetworkOutcome::Completed);
    // A second end of the same request is ignored.
    end(&mut state, 1, NetworkOutcome::Failed("late".into()));

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests.len(), 1);
    let record = &stopped.requests[0];
    assert_eq!(record["owner"], APP);
    assert_eq!(record["url"], "https://api.test/me?token=***");
    assert_eq!(record["status"], 200);
    assert_eq!(record["httpVersion"], "HTTP/1.1");
    assert_eq!(record["ttfbMs"], 12.0);
    assert_eq!(record["outcome"], "completed");
    assert_eq!(record["chunks"], 2);
    // Wire bytes are counted; the body is shown decoded and redacted.
    assert_eq!(record["responseBytes"], wire.len() as u64);
    assert_eq!(record["responseDecoded"], "gzip");
    assert_eq!(record["responseDecodedBytes"], body.len());
    assert_eq!(record["responseBody"]["user"], "ada");
    assert_eq!(record["responseBody"]["access_token"], "***");
    assert_eq!(record["requestBody"]["password"], "***");
    let headers = record["requestHeaders"].to_string();
    assert!(!headers.contains("sk-live"), "{headers}");
    assert!(
        record["responseHeaders"]
            .to_string()
            .contains("\"set-cookie\",\"***\"")
    );

    let scenario = stopped.scenario.to_scenario("rec");
    assert_eq!(
        scenario["rules"][0]["http"],
        "GET https://api.test/me?token=*"
    );
    assert_eq!(scenario["rules"][0]["json"]["user"], "ada");
    assert_eq!(scenario["rules"][0]["json"]["access_token"], "***");
}

#[test]
fn bodies_are_kept_within_the_caps() {
    let mut state = recording(None);
    let text = vec![b'a'; capture::MAX_TEXT_BODY_BYTES + 10];
    fetch(&mut state, 1, "https://a.test/text");
    head(&mut state, 1, 200, &[("content-type", "text/plain")]);
    chunk(&mut state, 1, &text);
    end(&mut state, 1, NetworkOutcome::Completed);

    let binary = vec![7u8; capture::MAX_BINARY_BODY_BYTES * 2];
    fetch(&mut state, 2, "https://a.test/blob");
    head(&mut state, 2, 200, &[("content-type", "image/png")]);
    chunk(&mut state, 2, &binary);
    end(&mut state, 2, NetworkOutcome::Completed);

    let request = vec![b'r'; registry::MAX_REQUEST_BODY_BYTES + 1];
    fetch(&mut state, 3, "https://a.test/upload");
    request_chunk(&mut state, 3, Bytes::from(request));
    head(&mut state, 3, 204, &[]);
    end(&mut state, 3, NetworkOutcome::Completed);

    let stored: Vec<usize> = state
        .dev
        .as_ref()
        .unwrap()
        .records
        .iter()
        .map(|record| record.response_body.len())
        .collect();
    assert_eq!(
        stored,
        vec![
            capture::MAX_TEXT_BODY_BYTES,
            capture::MAX_BINARY_BODY_BYTES,
            0
        ]
    );
    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests[0]["responseBodyTruncated"], true);
    assert_eq!(stopped.requests[1]["responseBodyTruncated"], true);
    // Valid UTF-8 of a binary type is still shown as bytes.
    assert!(stopped.requests[1]["responseBody"]["base64"].is_string());
    assert_eq!(stopped.requests[2]["requestBodyTruncated"], true);
    // A cut body is never replayed as if it were whole.
    let scenario = stopped.scenario.to_scenario("rec");
    let notes: Vec<_> = scenario["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| rule["note"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(notes[0].starts_with("text body of"), "{notes:?}");
    assert!(notes[1].starts_with("binary body of"), "{notes:?}");
    assert!(scenario["rules"][0].get("body").is_none());
}

#[test]
fn a_redirect_chain_is_linked_and_replays_as_one_answer() {
    let mut state = State::new();
    state
        .start(
            DEV_SESSION_OWNER,
            Some(APP.into()),
            Some(scenario::parse_url_string("**/start").unwrap()),
        )
        .unwrap();
    fetch(&mut state, 10, "https://a.test/start");
    head(&mut state, 10, 302, &[("location", "https://b.test/final")]);
    end(&mut state, 10, NetworkOutcome::Completed);
    // The hop's URL does not match the recording; it goes where its
    // predecessor went.
    let mut hop = start_event(11, Some(APP), "fetch", "https://b.test/final");
    if let NetworkEvent::RequestStart(start) = &mut hop {
        start.redirected_from = Some(rid(10));
    }
    state.apply(hop, false, 0);
    head(&mut state, 11, 200, &[("content-type", "text/plain")]);
    chunk(&mut state, 11, b"done");
    end(&mut state, 11, NetworkOutcome::Completed);

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests.len(), 2);
    assert_eq!(stopped.requests[0]["status"], 302);
    assert_eq!(stopped.requests[1]["redirectedFrom"], 10);
    let scenario = stopped.scenario.to_scenario("rec");
    let rules = scenario["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 1, "{scenario}");
    assert_eq!(rules[0]["http"], "GET https://a.test/start?");
    assert_eq!(rules[0]["status"], 200);
    assert_eq!(rules[0]["body"], "done");
}

#[test]
fn blocked_failed_aborted_and_unread_requests() {
    let mut state = recording(Some(APP));
    fetch(&mut state, 1, "https://evil.test/x");
    end(
        &mut state,
        1,
        NetworkOutcome::Blocked("domain 'evil.test' is not allowed".into()),
    );
    fetch(&mut state, 2, "https://a.test/aborted");
    end(&mut state, 2, NetworkOutcome::Aborted);
    fetch(&mut state, 3, "https://a.test/unread");
    head(&mut state, 3, 200, &[("content-type", "text/plain")]);
    chunk(&mut state, 3, b"par");
    end(&mut state, 3, NetworkOutcome::Dropped);

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests[0]["outcome"], "blocked");
    assert!(
        stopped.requests[0]["error"]
            .as_str()
            .unwrap()
            .contains("not allowed")
    );
    assert_eq!(stopped.requests[1]["outcome"], "aborted");
    assert_eq!(stopped.requests[2]["outcome"], "dropped");
    let scenario = stopped.scenario.to_scenario("rec");
    let rules = scenario["rules"].as_array().unwrap();
    // The app's own abort is not an answer.
    assert_eq!(rules.len(), 2, "{scenario}");
    assert_eq!(rules[0]["abort"], "failed");
    assert!(
        rules[1]["note"]
            .as_str()
            .unwrap()
            .contains("did not read the response body")
    );
}

#[test]
fn an_event_stream_keeps_its_frames_and_shows_in_flight() {
    // With the Inspector on, bodies outlive the recording.
    let _serial = crate::tests::interceptor::serial();
    let mut state = recording(Some(APP));
    let start = start_event(5, Some(APP), "sse", "https://a.test/events");
    let NetworkEvent::RequestStart(started) = &start else {
        unreachable!()
    };
    let t0 = started.started_at;
    state.apply(start, false, 0);
    head(&mut state, 5, 200, &[("content-type", "text/event-stream")]);
    // Chunk timings come from the event's own `at`, not from when it is applied.
    chunk_at(
        &mut state,
        5,
        b"event: tick\ndata: 1\n\n",
        t0 + Duration::from_millis(100),
    );
    chunk_at(
        &mut state,
        5,
        b"data: Bearer abc\r\nid: e2\r\n\r\n",
        t0 + Duration::from_millis(250),
    );

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    let record = &stopped.requests[0];
    assert_eq!(record["outcome"], "inFlight");
    assert_eq!(record["kind"], "sse");
    assert_eq!(record["chunkLog"], json!([[100, 21], [250, 28]]));
    assert_eq!(
        record["events"],
        // Each event says when its last byte arrived.
        json!([
            { "event": "tick", "data": "1", "t": 100 },
            { "data": "Bearer ***", "id": "e2", "t": 250 }
        ])
    );
    // Not finished, so not an exchange; still listed, so not dropped.
    assert_eq!(stopped.scenario.dropped, 1);
    assert_eq!(stopped.dropped, 0);
    assert!(stopped.scenario.exchanges.is_empty());
    // The builder forgets the stream's bodies once nothing records it.
    assert!(state.in_flight[&5].response_body.is_empty());
}

#[test]
fn owners_decide_what_a_recording_keeps_and_replays() {
    let mut state = recording(Some(APP));
    state.apply(
        start_event(1, Some("other"), "fetch", "https://a.test/1"),
        false,
        0,
    );
    end(&mut state, 1, NetworkOutcome::Completed);
    fetch(&mut state, 2, "https://a.test/2");
    end(&mut state, 2, NetworkOutcome::Completed);
    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests.len(), 1);
    assert_eq!(stopped.requests[0]["id"], 2);

    // Every owner: all requests listed, only lxapp fetches replayable.
    let mut state = recording(None);
    for (id, owner, kind) in [
        (1, Some("host:update"), "download"),
        (2, None, "fetch"),
        (3, Some(APP), "download"),
        (4, Some(APP), "fetch"),
        (5, Some("host:registry"), "other"),
    ] {
        state.apply(start_event(id, owner, kind, "https://a.test/x"), false, 0);
        head(&mut state, id, 200, &[("content-type", "text/plain")]);
        end(&mut state, id, NetworkOutcome::Completed);
    }
    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests.len(), 5);
    assert_eq!(stopped.scenario.exchanges.len(), 1);
    // Status lists every finished request without bodies.
    assert_eq!(state.recent.len(), 5);
    assert!(state.recent.iter().all(|r| r.response_body.is_empty()));
}

#[test]
fn a_dev_recording_pauses_while_a_run_records_its_own() {
    let mut state = recording(None);
    state.apply(
        start_event(1, Some(APP), "fetch", "https://a.test/before"),
        false,
        0,
    );
    // A run is active: the dev recording sees nothing of it.
    state.apply(
        start_event(2, Some(APP), "fetch", "https://a.test/unrecorded"),
        true,
        0,
    );
    state.start("run", None, None).unwrap();
    state.apply(
        start_event(3, Some(APP), "fetch", "https://a.test/during"),
        true,
        0,
    );
    for id in 1..=3 {
        end(&mut state, id, NetworkOutcome::Completed);
    }
    let run = state.stop("run").unwrap();
    assert_eq!(run.requests.len(), 1);
    assert_eq!(run.requests[0]["url"], "https://a.test/during");
    assert!(state.start("run-2", None, None).is_ok());
    assert!(state.start("run-3", None, None).is_err());
    let dev = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(dev.requests.len(), 1);
    assert_eq!(dev.requests[0]["url"], "https://a.test/before");
}

#[test]
fn queue_overflow_marks_records_and_the_recent_list_is_bounded() {
    let mut state = State::new();
    state.apply(
        start_event(1, Some(APP), "fetch", "https://a.test/x"),
        false,
        3,
    );
    state.apply(end_event(1, NetworkOutcome::Completed), false, 4);
    assert_eq!(state.recent[0].summary_json()["incomplete"], true);
    for id in 2..(MAX_RECENT as u64 + 10) {
        fetch(&mut state, id, "https://a.test/y");
        end(&mut state, id, NetworkOutcome::Completed);
    }
    assert_eq!(state.recent.len(), MAX_RECENT);
}

#[test]
fn a_gzip_bomb_inflates_only_to_the_display_cap() {
    let mut state = recording(Some(APP));
    let wire = gzip(&vec![b'a'; capture::MAX_TEXT_BODY_BYTES * 8]);
    assert!(wire.len() < capture::MAX_TEXT_BODY_BYTES);
    fetch(&mut state, 1, "https://a.test/bomb");
    head(
        &mut state,
        1,
        200,
        &[("content-type", "text/plain"), ("content-encoding", "gzip")],
    );
    chunk(&mut state, 1, &wire);
    end(&mut state, 1, NetworkOutcome::Completed);

    let record = &state.dev.as_ref().unwrap().records[0];
    let (body, cut) = record.decoded_body(capture::MAX_TEXT_BODY_BYTES);
    assert_eq!(body.len(), capture::MAX_TEXT_BODY_BYTES);
    assert!(cut);
    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    assert_eq!(stopped.requests[0]["responseBodyTruncated"], true);
    let scenario = stopped.scenario.to_scenario("rec");
    assert!(scenario["rules"][0]["body"].is_null(), "{scenario}");
}

#[test]
fn ndjson_lines_survive_chunk_splits_and_crlf() {
    let mut state = recording(Some(APP));
    fetch(&mut state, 1, "https://a.test/stream");
    head(
        &mut state,
        1,
        200,
        &[("content-type", "application/x-ndjson")],
    );
    chunk(&mut state, 1, b"{\"n\":1}\r\n{\"n\"");
    chunk(&mut state, 1, b":2}\r\n\r\n{\"token\":\"Bearer abc\"}");
    end(&mut state, 1, NetworkOutcome::Completed);

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    let record = &stopped.requests[0];
    assert_eq!(
        record["lines"],
        json!([{ "n": 1 }, { "n": 2 }, { "token": REDACTED }])
    );
    assert_eq!(record["chunkLog"].as_array().unwrap().len(), 2);
    assert!(
        stopped.scenario.to_scenario("rec")["rules"][0]["note"]
            .as_str()
            .unwrap()
            .contains("streaming body")
    );
}

#[test]
fn credential_headers_and_redirect_targets_are_masked() {
    let mut state = recording(Some(APP));
    let mut start = start_event(1, Some(APP), "fetch", "https://u:p@a.test/x");
    if let NetworkEvent::RequestStart(start) = &mut start {
        start.headers = headers(&[
            ("proxy-authorization", "Basic dXNlcjpwYXNz"),
            ("x-api-key", "k-123"),
            ("cookie", "sid=1"),
        ]);
    }
    state.apply(start, false, 0);
    head(
        &mut state,
        1,
        302,
        &[("location", "https://b.test/cb?code=1&access_token=t-456")],
    );
    end(&mut state, 1, NetworkOutcome::Completed);

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    let record = stopped.requests[0].to_string();
    for secret in ["dXNlcjpwYXNz", "k-123", "sid=1", "t-456", "u:p@"] {
        assert!(!record.contains(secret), "{secret} leaked: {record}");
    }
    assert!(record.contains("code=1"), "{record}");
}

fn post(state: &mut State, id: u64, url: &str, content_type: &str, body: &[u8]) {
    let mut start = start_event(id, Some(APP), "fetch", url);
    if let NetworkEvent::RequestStart(start) = &mut start {
        start.method = http::Method::POST;
        start.headers = headers(&[("content-type", content_type)]);
    }
    state.apply(start, false, 0);
    request_chunk(state, id, Bytes::copy_from_slice(body));
}

#[test]
fn form_multipart_and_stream_frame_secrets_are_masked() {
    let mut state = recording(Some(APP));
    post(
        &mut state,
        1,
        "https://a.test/oauth/token",
        "application/x-www-form-urlencoded",
        b"grant_type=refresh_token&client_secret=cs-1&refresh_token=rt-2",
    );
    head(&mut state, 1, 200, &[("content-type", "application/json")]);
    end(&mut state, 1, NetworkOutcome::Completed);
    post(
        &mut state,
        2,
        "https://a.test/upload",
        "multipart/form-data; boundary=x",
        b"--x\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\npw-3\r\n--x--",
    );
    end(&mut state, 2, NetworkOutcome::Completed);
    fetch(&mut state, 3, "https://a.test/events");
    head(&mut state, 3, 200, &[("content-type", "text/event-stream")]);
    chunk(
        &mut state,
        3,
        b"data: {\"access_token\":\"at-4\",\"n\":1}\n\n",
    );
    end(&mut state, 3, NetworkOutcome::Completed);

    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    let all = json!(stopped.requests).to_string();
    for secret in ["cs-1", "rt-2", "pw-3", "at-4"] {
        assert!(!all.contains(secret), "{secret} leaked: {all}");
    }
    assert_eq!(
        stopped.requests[0]["requestBody"],
        json!(format!(
            "grant_type=refresh_token&client_secret={REDACTED}&refresh_token={REDACTED}"
        ))
    );
    assert!(stopped.requests[1]["requestBody"]["omitted"].is_string());
    assert_eq!(stopped.requests[2]["events"][0]["data"]["n"], 1);
}

#[test]
fn eviction_spares_recorded_streams_and_files_them_when_it_cannot() {
    let mut state = recording(Some(APP));
    fetch(&mut state, 1, "https://a.test/sse");
    for id in 2..=MAX_IN_FLIGHT as u64 {
        state.apply(
            start_event(id, Some("other"), "fetch", "https://b.test/x"),
            false,
            0,
        );
    }
    // Full: an unrecorded request makes room, not the recorded stream.
    state.apply(
        start_event(5_000, Some("other"), "fetch", "https://b.test/y"),
        false,
        0,
    );
    assert!(state.in_flight.contains_key(&1));
    assert!(!state.in_flight.contains_key(&2));

    let mut state = recording(Some(APP));
    for id in 1..=MAX_IN_FLIGHT as u64 {
        fetch(&mut state, id, "https://a.test/x");
    }
    fetch(&mut state, 5_000, "https://a.test/y");
    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    let evicted = stopped.requests.iter().find(|r| r["id"] == 1).unwrap();
    assert_eq!(evicted["incomplete"], true);
    assert!(evicted["bodyNote"].as_str().unwrap().contains("in flight"));
}

#[test]
fn a_chain_whose_last_hop_is_unknown_is_not_replayed_as_a_redirect() {
    let mut state = recording(Some(APP));
    fetch(&mut state, 10, "https://a.test/start");
    head(&mut state, 10, 302, &[("location", "https://b.test/final")]);
    end(&mut state, 10, NetworkOutcome::Completed);
    let mut hop = start_event(11, Some(APP), "fetch", "https://b.test/final");
    if let NetworkEvent::RequestStart(start) = &mut hop {
        start.redirected_from = Some(rid(10));
    }
    state.apply(hop, false, 0);

    // The final hop is still in flight when the recording stops.
    let stopped = state.stop(DEV_SESSION_OWNER).unwrap();
    let scenario = stopped.scenario.to_scenario("rec");
    assert_eq!(
        scenario["rules"].as_array().map_or(0, Vec::len),
        0,
        "{scenario}"
    );
}

#[test]
fn a_live_feed_streams_events_and_keeps_bodies_without_a_recording() {
    let mut state = State::new();
    // A request finished before the feed starts is its backlog, bodiless.
    fetch(&mut state, 1, "https://api.test/old");
    head(&mut state, 1, 200, &[("content-type", "text/plain")]);
    chunk(&mut state, 1, b"old");
    end(&mut state, 1, NetworkOutcome::Completed);

    let now = Instant::now();
    state.watch(true, now);
    assert!(state.reads_bodies());
    assert!(state.dev.is_none(), "watching never starts a recording");
    let backlog = state.watch.as_mut().unwrap().drain();
    assert_eq!(backlog[0]["type"], "end");
    assert_eq!(backlog[0]["past"], true);

    fetch(&mut state, 2, "https://api.test/me?token=abc");
    head(&mut state, 2, 200, &[("content-type", "application/json")]);
    chunk(&mut state, 2, br#"{"user":"#);
    chunk(&mut state, 2, br#""ada"}"#);
    end(&mut state, 2, NetworkOutcome::Completed);

    let events = state.watch.as_mut().unwrap().drain();
    let types: Vec<&str> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
    // Queued chunks of one request coalesce into one `data` event.
    assert_eq!(types, ["request", "response", "data", "end"]);
    assert_eq!(events[0]["url"], "https://api.test/me?token=***");
    assert_eq!(events[0]["requestHeaders"][1][1], "***");
    assert_eq!(events[2]["bytes"], 14);
    // Bodies stay out of the stream and are kept for DevTools to ask for.
    assert!(events[3].get("responseBody").is_none());
    let kept = state.watch.as_ref().unwrap().body(2).unwrap();
    assert_eq!(kept["responseBody"]["user"], "ada");
    assert!(state.watch.as_ref().unwrap().body(1).is_none());
    assert!(state.watch.as_mut().unwrap().drain().is_empty());
}

#[test]
fn an_event_stream_reaches_the_live_feed_frame_by_frame() {
    let mut state = State::new();
    state.watch(false, Instant::now());
    state.apply(
        start_event(1, Some(APP), "sse", "https://api.test/s"),
        false,
        0,
    );
    head(&mut state, 1, 200, &[("content-type", "text/event-stream")]);
    chunk(
        &mut state,
        1,
        b"event: delta\ndata: {\"t\":\"he\",\"api_key\":\"k\"}\n\nda",
    );
    let first = state.watch.as_mut().unwrap().drain();
    let frames: Vec<&Value> = first.iter().filter(|e| e["type"] == "sse").collect();
    assert_eq!(frames.len(), 1, "a half frame waits for the rest");
    assert_eq!(frames[0]["event"], "delta");
    assert_eq!(frames[0]["data"]["t"], "he");
    assert_eq!(frames[0]["data"]["api_key"], "***");
    assert_eq!(frames[0]["requestId"], 1);

    chunk(&mut state, 1, b"ta: done\r\n\r\n: keep-alive\n\n");
    end(&mut state, 1, NetworkOutcome::Completed);
    let rest = state.watch.as_mut().unwrap().drain();
    let frames: Vec<&Value> = rest.iter().filter(|e| e["type"] == "sse").collect();
    assert_eq!(frames.len(), 1, "a comment is no frame");
    assert_eq!(frames[0]["data"], "done");
    // Streamed frames are not repeated at the end; the kept body has all.
    let end = rest.iter().find(|e| e["type"] == "end").unwrap();
    assert!(end.get("events").is_none());
    let kept = state.watch.as_ref().unwrap().body(1).unwrap();
    assert_eq!(kept["events"].as_array().unwrap().len(), 2);
}

#[test]
fn a_live_feed_ends_when_nobody_renews_it() {
    let mut state = State::new();
    let now = Instant::now();
    state.watch(false, now);
    assert!(state.reads_bodies());
    state.expire_watch(now + WATCH_LEASE + Duration::from_millis(1));
    assert!(state.watch.is_none());
    assert!(!state.reads_bodies());
}

#[test]
fn a_full_live_queue_says_how_much_it_dropped() {
    let mut watch = Watch::new(Instant::now());
    for id in 0..(MAX_QUEUED_EVENTS as u64 + 10) {
        watch.push(json!({ "type": "request", "id": id }));
    }
    let events = watch.drain();
    assert_eq!(events[0], json!({ "type": "lost", "events": 10 }));
    assert_eq!(events[1]["id"], 10);
    assert!(watch.drain().is_empty());
}

#[test]
fn an_event_split_across_chunks_is_timed_by_its_last_byte() {
    let mut state = recording(Some(APP));
    let start = start_event(6, Some(APP), "sse", "https://a.test/e");
    let NetworkEvent::RequestStart(started) = &start else {
        unreachable!()
    };
    let t0 = started.started_at;
    state.apply(start, false, 0);
    head(&mut state, 6, 200, &[("content-type", "text/event-stream")]);
    chunk_at(
        &mut state,
        6,
        b"data: a\n\ndata: b",
        t0 + Duration::from_millis(10),
    );
    chunk_at(&mut state, 6, b"c\n\n", t0 + Duration::from_millis(70));
    end(&mut state, 6, NetworkOutcome::Completed);
    let record = &state.stop(DEV_SESSION_OWNER).unwrap().requests[0];
    assert_eq!(
        record["events"],
        json!([{ "data": "a", "t": 10 }, { "data": "bc", "t": 70 }])
    );

    // An encoded stream's wire bytes do not line up with its frames.
    let mut state = recording(Some(APP));
    state.apply(
        start_event(7, Some(APP), "sse", "https://a.test/z"),
        false,
        0,
    );
    head(
        &mut state,
        7,
        200,
        &[
            ("content-type", "text/event-stream"),
            ("content-encoding", "gzip"),
        ],
    );
    chunk(&mut state, 7, &gzip(b"data: z\n\n"));
    end(&mut state, 7, NetworkOutcome::Completed);
    let record = &state.stop(DEV_SESSION_OWNER).unwrap().requests[0];
    assert_eq!(record["events"], json!([{ "data": "z" }]));
}

#[test]
fn a_pages_fetch_is_recorded_as_its_lxapps_own() {
    let mut state = recording(Some(APP));
    let owner = format!("{}{APP}", lingxia_transfer::VIEW_FETCH_NETWORK_OWNER_PREFIX);
    state.apply(
        start_event(1, Some(&owner), "download", "https://api.example/page"),
        false,
        0,
    );
    let record = &state.in_flight[&1];
    assert_eq!(record.owner.as_deref(), Some(APP));
    assert!(record.view_fetch);
    assert!(record.recorder.is_some());
}

#[test]
fn a_recording_keeps_no_more_of_a_picture_than_its_cap() {
    let mut state = recording(None);
    fetch(&mut state, 1, "https://a.test/big.png");
    // As far as the Inspector follows one.
    state.in_flight.get_mut(&1).unwrap().body_limit = MAX_INSPECTOR_IMAGE_BYTES;
    let mut record = state.in_flight.remove(&1).unwrap();
    record.response_headers = vec![("content-type".into(), "image/png".into())];
    let picture = vec![7u8; capture::MAX_BINARY_BODY_BYTES * 4];
    record.response_chunk(&picture, Instant::now());
    assert_eq!(record.response_body.len(), picture.len());
    assert!(record.inspector_end()["responseBodyTruncated"].is_null());

    let recording = state.dev.as_mut().unwrap();
    recording.push(record);
    assert_eq!(recording.body_bytes, capture::MAX_BINARY_BODY_BYTES);
    let report = &state.stop(DEV_SESSION_OWNER).unwrap().requests[0];
    assert_eq!(report["responseBodyTruncated"], true);
}

#[test]
fn only_the_inspectors_event_carries_the_request_as_it_went_out() {
    let mut state = recording(Some(APP));
    let body = br#"{ "b": 1.0, "a": "hi" }"#;
    fetch(&mut state, 1, "https://api.test/me?token=abc");
    request_chunk(&mut state, 1, Bytes::from_static(body));
    let record = state.in_flight[&1].clone();
    let exact = record.inspector_end()["exact"].take();
    assert_eq!(exact["url"], "https://api.test/me?token=abc");
    let headers = exact["headers"].as_array().unwrap();
    assert!(headers.contains(&json!(["authorization", "Bearer sk-live"])));
    assert_eq!(exact["body"], BASE64.encode(body));
    assert_eq!(exact["bodyMasked"], false);
    let report = record.to_json().to_string();
    assert!(
        !report.contains("sk-live") && !report.contains("abc"),
        "{report}"
    );

    // A masked body says so; one cut short is not to be sent again.
    let mut secret = record.clone();
    secret.request_body = br#"{"password":"p"}"#.to_vec();
    secret.request_bytes = secret.request_body.len() as u64;
    assert_eq!(secret.inspector_end()["exact"]["bodyMasked"], true);
    let mut cut = record;
    cut.request_bytes += 1;
    assert!(cut.inspector_end()["exact"].is_null());
}

#[test]
fn json_that_looks_like_a_stand_in_is_marked_as_the_apps_own() {
    let mut out = json!({});
    put_body(
        &mut out,
        "requestBody",
        br#"{"base64":"aGk="}"#,
        Some("application/json"),
    );
    assert_eq!(out["requestBodyLiteral"], true);
    put_body(&mut out, "responseBody", &[0xff, 0xfe], None);
    assert!(out["responseBody"]["base64"].is_string());
    assert!(out["responseBodyLiteral"].is_null());
}

#[test]
fn the_registered_plugin_owner_is_in_no_recording_and_no_list() {
    let owner = crate::tests::registered_owner();
    let page = format!(
        "{}{owner}",
        lingxia_transfer::VIEW_FETCH_NETWORK_OWNER_PREFIX
    );
    let mut state = recording(None);
    state.watch(false, Instant::now());
    for (id, from) in [(1, owner), (2, page.as_str()), (3, APP)] {
        let url = "https://api.example.com/token";
        state.apply(start_event(id, Some(from), "fetch", url), false, 0);
        head(&mut state, id, 200, &[("content-type", "application/json")]);
        chunk(&mut state, id, b"{}");
        end(&mut state, id, NetworkOutcome::Completed);
    }
    assert_eq!(state.recent.len(), 1);
    assert_eq!(state.stop(DEV_SESSION_OWNER).unwrap().requests.len(), 1);
    let shown = state.watch.as_mut().unwrap().drain();
    assert!(
        !shown.is_empty() && shown.iter().all(|event| event["id"] == 3),
        "{shown:?}"
    );
}
