//! A sign-in site and the server of its callback address, which counts what reaches it.
//!
//! ```text
//! cargo run -p lingxia-webview --example callback_site -- <address> <port> <site host> <callback host>
//! ```
//!
//! It needs nothing but the standard library, so `rustc callback_site.rs` makes it too. The site
//! answers on `port`, the callback on the port after it. A web view starts at `/`, where a finger
//! chooses the way to the callback, or at `/way/<name>`, which goes by itself. `/own/` and
//! `/own/way/<name>` lead to [`OWN`] in the callback's place. `/seen` on either port tells what
//! arrived.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// A callback with a scheme of an app's own.
pub const OWN: &str = "my-app://done";

/// A link, a form answered with a redirect, a script, a link answered with a redirect, a script and
/// a redirect in a frame from the callback's own site, a form sent straight to the callback, and a
/// script of the callback's own site, whose service worker fetches its pages, also ahead of time.
pub const WAYS: [&str; 9] = [
    "link",
    "form",
    "script",
    "hop",
    "frame",
    "frame-hop",
    "post",
    "worker",
    "worker-ahead",
];

const STYLE: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'>\
    <link rel=icon href=data:,><style>body{font:18px system-ui;margin:0}a,button{display:block;\
    box-sizing:border-box;width:100%;padding:20px;font:inherit;border:1px solid #888}form{margin:0}</style>";

pub struct Site {
    pub site: String,
    pub callback: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Site {
    /// Serves on `address`, where the web view calls the site `host` and the callback `callback_host`.
    /// Port 0 takes free ones.
    pub fn serve(
        address: &str,
        port: u16,
        host: &str,
        callback_host: &str,
    ) -> std::io::Result<Self> {
        let sites = TcpListener::bind((address, port))?;
        let callbacks = TcpListener::bind((address, if port == 0 { 0 } else { port + 1 }))?;
        let site = format!("http://{host}:{}", sites.local_addr()?.port());
        let callback = format!(
            "http://{callback_host}:{}/done",
            callbacks.local_addr()?.port()
        );
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut listeners = vec![sites, callbacks];
        if address == "127.0.0.1" {
            // `localhost` is tried under this address first.
            for ipv4 in 0..2 {
                let port = listeners[ipv4].local_addr()?.port();
                listeners.extend(TcpListener::bind(("::1", port)));
            }
        }
        for listener in listeners {
            let (site, callback, seen) = (site.clone(), callback.clone(), Arc::clone(&seen));
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let (site, callback, seen) =
                        (site.clone(), callback.clone(), Arc::clone(&seen));
                    std::thread::spawn(move || answer(stream, &site, &callback, &seen));
                }
            });
        }
        Ok(Self {
            site,
            callback,
            seen,
        })
    }

    /// Every request so far: method, path, and the body of a form.
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn answer(stream: TcpStream, site: &str, callback: &str, seen: &Mutex<Vec<String>>) {
    let mut lines = BufReader::new(&stream);
    let mut first = String::new();
    if lines.read_line(&mut first).is_err() {
        return;
    }
    let mut length = 0;
    loop {
        let mut line = String::new();
        if lines.read_line(&mut line).unwrap_or(0) < 3 {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    let _ = lines.read_exact(&mut body);
    let Some((request, _)) = first.rsplit_once(' ') else {
        return;
    };
    let path = request.split(' ').nth(1).unwrap_or_default();
    let (path, own) = match path.strip_prefix("/own/") {
        Some(rest) => (format!("/{rest}"), "/own"),
        None => (path.to_string(), ""),
    };
    let path = path.as_str();
    let done = if own.is_empty() { callback } else { OWN };
    let there = callback.replace("/done", own);
    let answer = if path == "/seen" {
        let seen = seen.lock().unwrap().join("\n");
        page(&format!("<pre>{seen}</pre>"))
    } else {
        let entry = format!("{request} {}", String::from_utf8_lossy(&body));
        println!("{}", entry.trim_end());
        seen.lock().unwrap().push(entry.trim_end().to_string());
        let moved = |by: &str| {
            format!(
                "HTTP/1.1 302 Found\r\nLocation: {done}?by={by}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
        };
        match path {
            "/" => page(&WAYS.map(|way| control(way, own, done, &there)).concat()),
            "/submit" => moved("form"),
            "/hop" => moved("hop"),
            "/frame-hop" => moved("frame-hop"),
            "/frame" => page(&format!(
                "<script>location.href = '{done}?by=frame'</script>"
            )),
            "/worker" | "/worker-ahead" => page(&format!(
                "<script>addEventListener('load', async () => {{\
                    const workers = navigator.serviceWorker;\
                    if (workers) {{\
                        await workers.register('{path}.js', {{scope: '/'}});\
                        while (!workers.controller?.scriptURL.endsWith('{path}.js'))\
                            await new Promise(then => workers.oncontrollerchange = then);\
                    }} else await fetch('/no-worker-here');\
                    location.href = '{done}?by={}';\
                }})</script>",
                &path[1..]
            )),
            "/worker.js" => script(
                "oninstall = () => skipWaiting();\
                onactivate = event => event.waitUntil(clients.claim());\
                onfetch = event => event.respondWith(fetch(event.request))",
            ),
            "/worker-ahead.js" => script(
                "oninstall = () => skipWaiting();\
                onactivate = event => event.waitUntil(\
                    registration.navigationPreload.enable().then(() => clients.claim()));\
                onfetch = event => event.respondWith(\
                    event.preloadResponse.then(ahead => ahead || fetch(event.request)))",
            ),
            _ if path.starts_with("/done") => page("The callback reached its server."),
            _ => match path.strip_prefix("/way/").filter(|way| WAYS.contains(way)) {
                Some(way) => page(&format!(
                    "{}<script>onload = () => setTimeout(() => document.querySelector('a, button').click(), 300)</script>",
                    control(way, own, done, &there)
                )),
                None => page(&format!("Start at {site}/")),
            },
        }
    };
    let _ = (&stream).write_all(answer.as_bytes());
}

/// What goes to `done` by `way` when it is pressed. `there` is the callback's own site.
fn control(way: &str, own: &str, done: &str, there: &str) -> String {
    let form = |action: &str| {
        format!(
            "<form method=post action='{action}'><input type=hidden name=name value=Ada><button>{way}</button></form>"
        )
    };
    match way {
        "link" => format!("<a href='{done}?by=link'>link</a>"),
        "hop" => format!("<a href={own}/hop>hop</a>"),
        "form" => form(&format!("{own}/submit")),
        "post" => form(&format!("{done}?by=post")),
        "script" => {
            format!("<button onclick=\"location.href = '{done}?by=script'\">script</button>")
        }
        "worker" | "worker-ahead" => format!("<a href='{there}/{way}'>{way}</a>"),
        _ => format!(
            "<button onclick=\"document.body.append(Object.assign(document.createElement('iframe'), {{src: '{there}/{way}'}}))\">{way}</button>"
        ),
    }
}

fn page(body: &str) -> String {
    reply("text/html", &format!("{STYLE}{body}"))
}

fn script(body: &str) -> String {
    reply("text/javascript", body)
}

fn reply(kind: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[allow(dead_code)]
fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [address, port, host, callback_host] = args.as_slice() else {
        eprintln!("callback_site <address> <port> <site host> <callback host>");
        std::process::exit(2);
    };
    let port = port.parse().map_err(std::io::Error::other)?;
    let site = Site::serve(address, port, host, callback_host)?;
    println!("site {}/, callback {}", site.site, site.callback);
    loop {
        std::thread::park();
    }
}
